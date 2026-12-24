//! Tells clipsync that the next clipboard change is a paste, so it is not sent to other devices.
//!
//! clipsync is a separate program that syncs the clipboard between devices. It cannot tell a
//! paste from a copy, so Win11Clip runs `clipsync ignore-next` right before it puts something
//! on the clipboard in order to paste it. A copy made anywhere else is never touched.
//!
//! Nothing here may stop a paste: every failure is ignored, the whole step gets at most
//! [`BUDGET`], and the one log line it may write holds no clipboard content.
//!
//! The call is skipped when the clipboard already holds what is about to be written. clipsync
//! notices changes by content, so it would not see that write and would use the notice up on the
//! next real copy instead.

use crate::clipboard_manager::calculate_hash;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// The most a paste is held up: reading the clipboard plus running the command.
pub const BUDGET: Duration = Duration::from_millis(150);
/// The share of [`BUDGET`] the clipboard read may take.
const READ_BUDGET: Duration = Duration::from_millis(50);
const COMMAND_NAME: &str = "clipsync";

/// Hash of the last image item put on the clipboard for a paste (0: none).
#[derive(Default)]
pub struct LastImage(AtomicU64);

/// The app's own; tests make their own.
static LAST_IMAGE: LastImage = LastImage(AtomicU64::new(0));

/// What a paste is about to put on the clipboard.
#[derive(Debug, Clone)]
pub enum Item {
    /// Text, or the plain text of a rich item (clipsync reads the plain text).
    Text(String),
    /// A history image: base64 PNG, as the history stores it.
    Image(String),
}

/// What the clipboard holds now. A trait so tests never touch the real clipboard.
pub trait Probe: Send + 'static {
    fn text(&mut self) -> Option<String>;
    /// Width, height and RGBA bytes.
    fn image(&mut self) -> Option<(usize, usize, Vec<u8>)>;
}

/// The real clipboard.
pub struct SystemClipboard;

impl Probe for SystemClipboard {
    fn text(&mut self) -> Option<String> {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }

    fn image(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        let image = arboard::Clipboard::new().ok()?.get_image().ok()?;
        Some((image.width, image.height, image.bytes.into_owned()))
    }
}

/// What happened. Only the `Failed`, `TimedOut` and `NotStarted` cases are worth a log line.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// The setting is off.
    Off,
    /// No clipsync command: not configured and not found.
    NoCommand,
    /// The clipboard already holds this item, so clipsync would see no change.
    Unchanged,
    /// The command ran and succeeded.
    Told,
    /// The command ran and failed (2: the clipsync daemon is not running).
    Failed(Option<i32>),
    /// The command did not finish in time and was killed.
    TimedOut,
    /// The command could not be started.
    NotStarted,
}

fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The clipsync program: the configured path when there is one (nothing else is tried then),
/// otherwise `clipsync` on `PATH`, then `~/.local/bin/clipsync`.
pub fn find_command(
    configured: &str,
    path_var: Option<&OsStr>,
    home: Option<&Path>,
) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        let path = match (configured.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => PathBuf::from(configured),
        };
        return (path.is_absolute() && is_executable(&path)).then_some(path);
    }
    path_var
        .map(|value| std::env::split_paths(value).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .chain(home.map(|home| home.join(".local/bin")))
        // A relative entry would depend on the current directory.
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(COMMAND_NAME))
        .find(|candidate| is_executable(candidate))
}

fn run_ignore_next(command: &Path, timeout: Duration) -> Notice {
    let deadline = Instant::now() + timeout;
    let spawned = Command::new(command)
        .arg("ignore-next")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return Notice::NotStarted;
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Notice::Told,
            Ok(Some(status)) => return Notice::Failed(status.code()),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(2)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Notice::TimedOut;
            }
        }
    }
}

fn same_pixels(base64_png: &str, now: (usize, usize, Vec<u8>)) -> bool {
    let Ok(bytes) = BASE64.decode(base64_png) else {
        return false;
    };
    let Ok(image) = image::load_from_memory(&bytes) else {
        return false;
    };
    let rgba = image.to_rgba8();
    let (width, height) = (rgba.width() as usize, rgba.height() as usize);
    (width, height) == (now.0, now.1) && rgba.into_raw() == now.2
}

fn holds(item: &Item, wrote_this_image_last: bool, probe: &mut impl Probe) -> bool {
    match item {
        // A clipboard with an image is read by clipsync as that image, whatever its text says.
        Item::Text(text) => probe.text().as_deref() == Some(text) && probe.image().is_none(),
        // Equal pixels are not enough: another program's copy of the same picture has other
        // bytes, which clipsync sees as a change. Only our own earlier write is byte for byte.
        Item::Image(base64_png) => {
            wrote_this_image_last
                && probe
                    .image()
                    .is_some_and(|now| same_pixels(base64_png, now))
        }
    }
}

/// [`holds`] with a deadline: a clipboard owner that does not answer must not delay the paste.
fn already_on_clipboard(
    item: Item,
    wrote_this_image_last: bool,
    mut probe: impl Probe,
    timeout: Duration,
) -> bool {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(holds(&item, wrote_this_image_last, &mut probe));
    });
    // Not known in time counts as "will change": telling clipsync is the safer side.
    receiver.recv_timeout(timeout).unwrap_or(false)
}

/// Tell clipsync that `item` is about to be written for a paste.
pub fn notify(
    last: &LastImage,
    enabled: bool,
    command: Option<&Path>,
    item: Item,
    probe: impl Probe,
    budget: Duration,
) -> Notice {
    let wrote_this_image_last = match &item {
        Item::Image(data) => {
            let hash = calculate_hash(data);
            last.0.swap(hash, Ordering::SeqCst) == hash
        }
        Item::Text(_) => {
            last.0.store(0, Ordering::SeqCst);
            false
        }
    };
    if !enabled {
        return Notice::Off;
    }
    let Some(command) = command else {
        return Notice::NoCommand;
    };
    let started = Instant::now();
    if already_on_clipboard(item, wrote_this_image_last, probe, READ_BUDGET.min(budget)) {
        return Notice::Unchanged;
    }
    let left = budget.saturating_sub(started.elapsed());
    run_ignore_next(command, left)
}

/// Run `write`, the clipboard write of a paste, right after telling clipsync about it.
pub fn paste_with_notice<T>(
    last: &LastImage,
    enabled: bool,
    command: Option<&Path>,
    item: Item,
    probe: impl Probe,
    write: impl FnOnce() -> T,
) -> T {
    let notice = notify(last, enabled, command, item, probe, BUDGET);
    if matches!(
        notice,
        Notice::Failed(_) | Notice::TimedOut | Notice::NotStarted
    ) {
        eprintln!("[clipsync] ignore-next not confirmed ({notice:?}); pasting anyway");
    }
    write()
}

/// [`paste_with_notice`] with the user's settings and the real clipboard.
pub fn paste<T>(item: Item, write: impl FnOnce() -> T) -> T {
    let settings = crate::user_settings::UserSettingsManager::new().load();
    let command = if settings.tell_clipsync_about_pastes {
        find_command(
            &settings.clipsync_command,
            std::env::var_os("PATH").as_deref(),
            dirs::home_dir().as_deref(),
        )
    } else {
        None
    };
    paste_with_notice(
        &LAST_IMAGE,
        settings.tell_clipsync_about_pastes,
        command.as_deref(),
        item,
        SystemClipboard,
        write,
    )
}

/// How long one request on clipsync's control socket may take.
pub const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);

/// "Send to devices": puts `item` on the clipboard (when it is not already there) and asks
/// clipsync to send it, once. Returns clipsync's answer (`sent`, `not connected; ...`).
///
/// `ignore-next` comes first, so the clipboard change is not also synced as a copy; it is
/// skipped when the clipboard already holds the item (clipsync would see no change and the
/// notice would hit the next real copy, clipsync B23). Nothing is written when clipsync does
/// not answer.
pub fn send_again(
    last: &LastImage,
    socket: &Path,
    item: Item,
    probe: impl Probe,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    let hash = match &item {
        Item::Image(data) => calculate_hash(data),
        Item::Text(_) => 0,
    };
    let wrote_this_image_last = hash != 0 && last.0.load(Ordering::SeqCst) == hash;
    if !already_on_clipboard(item, wrote_this_image_last, probe, READ_BUDGET) {
        let (code, message) = crate::clipsync_feed::request(socket, "ignore-next", SOCKET_TIMEOUT)?;
        if code != 0 {
            return Err(format!("clipsync: {message}"));
        }
        write()?;
        last.0.store(hash, Ordering::SeqCst);
    }
    match crate::clipsync_feed::request(socket, "send", SOCKET_TIMEOUT)? {
        (0, message) => Ok(message),
        (_, message) => Err(message),
    }
}

/// [`send_again`] with the app's own image record and the real clipboard.
pub fn send_again_now(
    socket: &Path,
    item: Item,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    // On X11 arboard stops offering what it wrote once its last handle is gone, unless a
    // clipboard manager takes it over (GNOME's does; a bare X server has none). This handle
    // keeps the item on offer until clipsync has read it (Win11Clip B31).
    let _keep_offering = arboard::Clipboard::new().ok();
    send_again(&LAST_IMAGE, socket, item, SystemClipboard, write)
}
