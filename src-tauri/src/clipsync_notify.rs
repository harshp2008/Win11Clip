//! Tells clipsync that the next clipboard change is a paste, so it is not sent to other devices.
//!
//! clipsync is a separate program that syncs the clipboard between devices. It cannot tell a
//! paste from a copy, so Win11Clip runs `clipsync ignore-next` right before it puts something
//! on the clipboard in order to paste it. A copy made anywhere else is never touched.
//!
//! Nothing here may stop a paste: every failure is ignored, the whole step has a time limit
//! ([`BUDGET`] for the command, [`SOCKET_BUDGET`] for the socket), and the one log line it may
//! write holds no clipboard content.
//!
//! How clipsync is told ([`Teller`]): straight over its control socket when the daemon's socket
//! is there, else by running the `clipsync` command. The socket answers "armed" only once the
//! daemon has armed, and the clipboard is written after that answer, so the daemon can never
//! read the paste before it is armed. The command (a Python program) needs about 70 ms just to
//! start on an idle laptop, and its 150 ms budget ran out on a busy one: the paste went on,
//! the daemon armed after the write, and its arm read the new clipboard first and sent it
//! (Win11Clip B44: picker pastes reached Harsh's other devices).
//!
//! The call is skipped when the clipboard already holds what is about to be written. clipsync
//! notices changes by content, so it would not see that write and would use the notice up on the
//! next real copy instead.

use crate::clipboard_formats;
use crate::clipboard_manager::calculate_hash;
use crate::image_store::Png;
use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// The most a paste is held up: reading the clipboard plus running the command.
pub const BUDGET: Duration = Duration::from_millis(150);
/// The most a paste waits for the socket's answer (it comes in a few ms; a daemon busy reading
/// the clipboard can take longer, and an answer that comes late may come after the write).
pub const SOCKET_BUDGET: Duration = Duration::from_millis(600);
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
    /// A history image's PNG (a file of the image store, as a rule).
    Image(Png),
}

/// What the clipboard holds now. A trait so tests never touch the real clipboard.
pub trait Probe: Send + 'static {
    fn text(&mut self) -> Option<String>;
    /// Width, height and RGBA bytes.
    fn image(&mut self) -> Option<(usize, usize, Vec<u8>)>;
    /// Whether this program itself offers `png` on the clipboard now: known without reading it,
    /// which takes too long for a large picture.
    fn offers(&mut self, _png: &Png) -> bool {
        false
    }
}

/// The real clipboard.
pub struct SystemClipboard;

impl Probe for SystemClipboard {
    // Only what is offered is asked for (clipboard_formats.rs, Win11Clip B60).
    fn text(&mut self) -> Option<String> {
        if !clipboard_formats::may_have(clipboard_formats::offered(), |f| f.text) {
            return None;
        }
        arboard::Clipboard::new().ok()?.get_text().ok()
    }

    fn image(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        if !clipboard_formats::may_have(clipboard_formats::offered(), |f| f.image) {
            return None;
        }
        let image = arboard::Clipboard::new().ok()?.get_image().ok()?;
        Some((image.width, image.height, image.bytes.into_owned()))
    }

    fn offers(&mut self, png: &Png) -> bool {
        crate::x11_image::offered().as_ref() == Some(png)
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

/// How clipsync is told about a paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Teller {
    /// The daemon's control socket: one `ignore-next` request, answered once armed.
    Socket(PathBuf),
    /// The `clipsync` command (`clipsync ignore-next`).
    Command(PathBuf),
}

impl Teller {
    /// How long the whole notice may take with this teller.
    pub fn budget(&self) -> Duration {
        match self {
            Teller::Socket(_) => SOCKET_BUDGET,
            Teller::Command(_) => BUDGET,
        }
    }
}

fn is_socket(path: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    path.metadata().is_ok_and(|m| m.file_type().is_socket())
}

/// Which way to tell clipsync: a configured command always wins (the user chose it); else the
/// daemon's socket when it exists; else nobody.
///
/// Without a socket the `clipsync` command found on `PATH` is not run (it was, up to
/// 2026-12-31): it reaches the daemon through the same socket, so with clipsync installed but
/// stopped it only cost every paste a Python start (about 70 ms) and a log line.
pub fn choose_teller(
    configured: &str,
    socket: Option<&Path>,
    path_var: Option<&OsStr>,
    home: Option<&Path>,
) -> Option<Teller> {
    if configured.trim().is_empty() {
        return socket
            .filter(|s| is_socket(s))
            .map(|s| Teller::Socket(s.to_path_buf()));
    }
    find_command(configured, path_var, home).map(Teller::Command)
}

fn ask_socket(socket: &Path, timeout: Duration) -> Notice {
    if timeout.is_zero() {
        return Notice::TimedOut;
    }
    match crate::clipsync_feed::request(socket, "ignore-next", timeout) {
        Ok((0, _)) => Notice::Told,
        Ok((code, _)) => Notice::Failed(Some(code)),
        // Nobody listening on the socket: no daemon, so nothing can be sent.
        Err(error) if error.starts_with("clipsync is not running") => Notice::NotStarted,
        Err(_) => Notice::TimedOut,
    }
}

fn tell(teller: &Teller, timeout: Duration) -> Notice {
    match teller {
        Teller::Socket(socket) => ask_socket(socket, timeout),
        Teller::Command(command) => run_ignore_next(command, timeout),
    }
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

fn same_pixels(png: &Png, now: (usize, usize, Vec<u8>)) -> bool {
    let Ok(bytes) = png.bytes() else {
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
        Item::Image(png) => {
            wrote_this_image_last
                && (probe.offers(png) || probe.image().is_some_and(|now| same_pixels(png, now)))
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

/// Tell clipsync that `item` is about to be written for a paste (by running `command`).
pub fn notify(
    last: &LastImage,
    enabled: bool,
    command: Option<&Path>,
    item: Item,
    probe: impl Probe,
    budget: Duration,
) -> Notice {
    let teller = command.map(|c| Teller::Command(c.to_path_buf()));
    notify_with(last, enabled, teller.as_ref(), item, probe, budget)
}

/// [`notify`] with any [`Teller`].
pub fn notify_with(
    last: &LastImage,
    enabled: bool,
    teller: Option<&Teller>,
    item: Item,
    probe: impl Probe,
    budget: Duration,
) -> Notice {
    let wrote_this_image_last = match &item {
        Item::Image(png) => {
            // A store file is named after its item and never rewritten: its name will do.
            let hash = calculate_hash(png);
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
    let Some(teller) = teller else {
        return Notice::NoCommand;
    };
    let started = Instant::now();
    if already_on_clipboard(item, wrote_this_image_last, probe, READ_BUDGET.min(budget)) {
        return Notice::Unchanged;
    }
    let left = budget.saturating_sub(started.elapsed());
    tell(teller, left)
}

/// clipsync was not running at the last paste (logged once, not at every paste).
static NOT_RUNNING_LOGGED: AtomicBool = AtomicBool::new(false);

fn log_unconfirmed(notice: &Notice) {
    match notice {
        // A socket file left behind by a stopped clipsync: say so once.
        Notice::NotStarted => {
            if !NOT_RUNNING_LOGGED.swap(true, Ordering::SeqCst) {
                eprintln!("[clipsync] not running; pastes go on without telling it");
            }
        }
        Notice::Failed(_) | Notice::TimedOut => {
            NOT_RUNNING_LOGGED.store(false, Ordering::SeqCst);
            eprintln!("[clipsync] ignore-next not confirmed ({notice:?}); pasting anyway");
        }
        _ => NOT_RUNNING_LOGGED.store(false, Ordering::SeqCst),
    }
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
    log_unconfirmed(&notice);
    write()
}

/// The teller from the user's settings, or None when the setting is off.
fn settings_teller() -> (bool, Option<Teller>) {
    let settings = crate::user_settings::UserSettingsManager::new().load();
    let enabled = settings.tells_clipsync_about_pastes();
    let teller = if enabled {
        choose_teller(
            &settings.clipsync_command,
            crate::clipsync_feed::socket_path().as_deref(),
            std::env::var_os("PATH").as_deref(),
            dirs::home_dir().as_deref(),
        )
    } else {
        None
    };
    (enabled, teller)
}

/// [`paste_with_notice`] with the user's settings, the socket when there is one, and the real
/// clipboard.
pub fn paste<T>(item: Item, write: impl FnOnce() -> T) -> T {
    let (enabled, teller) = settings_teller();
    let budget = teller.as_ref().map_or(BUDGET, Teller::budget);
    let notice = notify_with(
        &LAST_IMAGE,
        enabled,
        teller.as_ref(),
        item,
        SystemClipboard,
        budget,
    );
    log_unconfirmed(&notice);
    write()
}

/// Tell clipsync about a write that is known to change the clipboard (putting back what it held
/// before a picker paste: the clipboard holds the pick, so there is nothing to compare), then
/// run `write`.
pub fn restore<T>(write: impl FnOnce() -> T) -> T {
    let (enabled, teller) = settings_teller();
    LAST_IMAGE.0.store(0, Ordering::SeqCst);
    if enabled {
        if let Some(teller) = teller {
            log_unconfirmed(&tell(&teller, teller.budget()));
        }
    }
    write()
}

/// How long one request on clipsync's control socket may take.
pub const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);

/// "Send to devices": puts `item` on the clipboard (when it is not already there) and asks
/// clipsync to send it, once. Returns clipsync's answer (`sent`, `not connected; ...`).
///
/// No `ignore-next` first (Win11Clip B45). clipsync's `send` reads the clipboard itself and
/// marks it as seen, so its poll never sees the write as a change and never uses up the notice:
/// it stayed armed for 3 s and the user's next copy in that time was not synced. Without it,
/// the poll can, rarely, send the write as a copy just before `send` sends it again; a device
/// that already holds a clip does not write it again, so that costs one extra frame. A `status`
/// request comes first, so nothing is written when clipsync does not answer.
pub fn send_again(
    last: &LastImage,
    socket: &Path,
    item: Item,
    probe: impl Probe,
    write: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    let hash = match &item {
        Item::Image(png) => calculate_hash(png),
        Item::Text(_) => 0,
    };
    let wrote_this_image_last = hash != 0 && last.0.load(Ordering::SeqCst) == hash;
    let (code, message) = crate::clipsync_feed::request(socket, "status", SOCKET_TIMEOUT)?;
    if code != 0 {
        return Err(format!("clipsync: {message}"));
    }
    if !already_on_clipboard(item, wrote_this_image_last, probe, READ_BUDGET) {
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
