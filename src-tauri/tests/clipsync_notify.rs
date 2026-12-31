//! The "this is a paste" notice to clipsync, against a fake `clipsync` and a fake clipboard.
//! Nothing here runs the real clipsync or touches the real clipboard.

use std::ffi::OsString;
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use win11clip_lib::clipsync_notify::{
    choose_teller, find_command, notify, notify_with, paste_with_notice, send_again, Item,
    LastImage, Notice, Probe, Teller, BUDGET, SOCKET_BUDGET,
};
use win11clip_lib::image_store::Png;
use win11clip_lib::user_settings::UserSettings;

/// A new directory inside `target/`, holding a link named `clipsync` to the fake.
struct Fake {
    dir: PathBuf,
}

impl Fake {
    fn new(name: &str) -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "{name}-{}-{}",
            std::process::id(),
            stamp.as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-clipsync.sh");
        symlink(script, dir.join("clipsync")).unwrap();
        Self { dir }
    }

    fn command(&self) -> PathBuf {
        self.dir.join("clipsync")
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("calls"))
            .map(|text| text.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }
}

#[derive(Clone, Default)]
struct Board {
    text: Option<String>,
    image: Option<(usize, usize, Vec<u8>)>,
    delay: Option<Duration>,
}

impl Probe for Board {
    fn text(&mut self) -> Option<String> {
        if let Some(delay) = self.delay {
            thread::sleep(delay);
        }
        self.text.clone()
    }

    fn image(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        self.image.clone()
    }
}

fn holding(text: &str) -> Board {
    Board {
        text: Some(text.to_string()),
        ..Board::default()
    }
}

fn text(value: &str) -> Item {
    Item::Text(value.to_string())
}

/// Generous, so a loaded test machine does not turn a pass into a timeout.
const ROOMY: Duration = Duration::from_secs(5);

#[test]
fn it_is_called_exactly_once_and_before_the_clipboard_write() {
    let fake = Fake::new("order");
    let command = fake.command();
    // The write sees what had been recorded by the time it ran.
    let seen_by_the_write = paste_with_notice(
        &LastImage::default(),
        true,
        Some(&command),
        text("CLIPSYNC-TEST-1"),
        holding("something else"),
        || fake.calls(),
    );
    assert_eq!(seen_by_the_write, ["ignore-next"]);
    assert_eq!(fake.calls(), ["ignore-next"]);
}

#[test]
fn the_setting_off_means_no_call_and_the_paste_still_runs() {
    let fake = Fake::new("off");
    let command = fake.command();
    let item = text("a");
    assert_eq!(
        notify(
            &LastImage::default(),
            false,
            Some(&command),
            item.clone(),
            holding("b"),
            ROOMY
        ),
        Notice::Off
    );
    assert!(paste_with_notice(
        &LastImage::default(),
        false,
        Some(&command),
        item,
        holding("b"),
        || true
    ));
    assert!(fake.calls().is_empty());
}

#[test]
fn a_missing_command_does_not_stop_the_paste() {
    let gone = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-such-clipsync");
    assert_eq!(
        notify(
            &LastImage::default(),
            true,
            Some(&gone),
            text("a"),
            Board::default(),
            ROOMY
        ),
        Notice::NotStarted
    );
    assert_eq!(
        notify(
            &LastImage::default(),
            true,
            None,
            text("a"),
            Board::default(),
            ROOMY
        ),
        Notice::NoCommand
    );
    assert!(paste_with_notice(
        &LastImage::default(),
        true,
        Some(&gone),
        text("a"),
        Board::default(),
        || true
    ));
    assert!(paste_with_notice(
        &LastImage::default(),
        true,
        None,
        text("a"),
        Board::default(),
        || true
    ));
}

#[test]
fn a_nonzero_exit_does_not_stop_the_paste() {
    let fake = Fake::new("exit");
    fs::write(fake.dir.join("exit-code"), "2").unwrap();
    let command = fake.command();
    assert_eq!(
        notify(
            &LastImage::default(),
            true,
            Some(&command),
            text("a"),
            Board::default(),
            ROOMY
        ),
        Notice::Failed(Some(2))
    );
    assert!(paste_with_notice(
        &LastImage::default(),
        true,
        Some(&command),
        text("a"),
        Board::default(),
        || true
    ));
}

#[test]
fn a_hanging_command_is_killed_and_the_paste_goes_on_within_the_budget() {
    let fake = Fake::new("hang");
    fs::write(fake.dir.join("hang"), "").unwrap();
    let command = fake.command();
    let started = Instant::now();
    let written = paste_with_notice(
        &LastImage::default(),
        true,
        Some(&command),
        text("a"),
        Board::default(),
        || true,
    );
    let took = started.elapsed();
    assert!(written);
    // The fake sleeps 5 s. The slack over the budget is for a loaded machine.
    assert!(took < Duration::from_secs(2), "paste held up for {took:?}");
    assert_eq!(
        notify(
            &LastImage::default(),
            true,
            Some(&command),
            text("a"),
            Board::default(),
            BUDGET
        ),
        Notice::TimedOut
    );
}

#[test]
fn a_clipboard_that_does_not_answer_does_not_hold_up_the_paste() {
    let fake = Fake::new("slow-board");
    let board = Board {
        delay: Some(Duration::from_secs(5)),
        ..holding("a")
    };
    let started = Instant::now();
    let notice = notify(
        &LastImage::default(),
        true,
        Some(&fake.command()),
        text("a"),
        board,
        ROOMY,
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(notice, Notice::Told);
}

#[test]
fn text_already_on_the_clipboard_is_not_announced() {
    let fake = Fake::new("same-text");
    let command = fake.command();
    assert_eq!(
        notify(
            &LastImage::default(),
            true,
            Some(&command),
            text("a"),
            holding("a"),
            ROOMY
        ),
        Notice::Unchanged
    );
    assert!(fake.calls().is_empty());
    // The same text next to an image: clipsync reads the image, so the paste changes it.
    let with_image = Board {
        image: Some((1, 1, vec![0, 0, 0, 255])),
        ..holding("a")
    };
    assert_eq!(
        notify(
            &LastImage::default(),
            true,
            Some(&command),
            text("a"),
            with_image,
            ROOMY
        ),
        Notice::Told
    );
    assert_eq!(fake.calls(), ["ignore-next"]);
}

#[test]
fn an_image_is_skipped_only_when_this_app_put_it_there_last() {
    let pixels = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
    let mut png = Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let item = Item::Image(Png::Bytes(png.into_inner().into()));
    let board = Board {
        image: Some((2, 2, pixels.into_raw())),
        ..Board::default()
    };
    let fake = Fake::new("image");
    let last = LastImage::default();
    let command = fake.command();
    // Same pixels, but another program put them there: its bytes may differ.
    assert_eq!(
        notify(
            &last,
            true,
            Some(&command),
            item.clone(),
            board.clone(),
            ROOMY
        ),
        Notice::Told
    );
    assert_eq!(
        notify(&last, true, Some(&command), item.clone(), board, ROOMY),
        Notice::Unchanged
    );
    // Pasted last, but something else is on the clipboard now.
    assert_eq!(
        notify(&last, true, Some(&command), item, holding("a"), ROOMY),
        Notice::Told
    );
    assert_eq!(fake.calls(), ["ignore-next", "ignore-next"]);
}

#[test]
fn the_command_is_the_configured_one_or_found_on_path_or_in_local_bin() {
    let on_path = Fake::new("find-path");
    let home = Fake::new("find-home");
    let local_bin = home.dir.join(".local/bin");
    fs::create_dir_all(&local_bin).unwrap();
    symlink(on_path.command(), local_bin.join("clipsync")).unwrap();
    let path: OsString = std::env::join_paths(["relative".into(), on_path.dir.clone()]).unwrap();

    let find = |configured: &str, path: Option<&OsString>| {
        find_command(configured, path.map(|p| p.as_os_str()), Some(&home.dir))
    };
    assert_eq!(find("", Some(&path)), Some(on_path.command()));
    assert_eq!(find("  ", None), Some(local_bin.join("clipsync")));
    assert_eq!(
        find("~/.local/bin/clipsync", Some(&path)),
        Some(local_bin.join("clipsync"))
    );
    // An explicit path that does not work is not replaced by another program.
    assert_eq!(find("/no/such/clipsync", Some(&path)), None);
    assert_eq!(find("relative/clipsync", Some(&path)), None);
    let plain = home.dir.join("not-executable");
    fs::write(&plain, "").unwrap();
    fs::set_permissions(&plain, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(find(plain.to_str().unwrap(), Some(&path)), None);
    assert_eq!(find_command("", None, None), None);
}

#[test]
fn the_setting_is_on_by_default_and_in_older_settings_files() {
    assert!(UserSettings::default().tell_clipsync_about_pastes);
    assert_eq!(UserSettings::default().clipsync_command, "");
    let older =
        r#"{"theme_mode":"system","dark_background_opacity":0.7,"light_background_opacity":0.7}"#;
    let settings: UserSettings = serde_json::from_str(older).unwrap();
    assert!(settings.tell_clipsync_about_pastes);
    assert_eq!(settings.clipsync_command, "");
}

// -- "Send to devices" over the control socket -------------------------------------------------

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

/// A fake control socket answering each request line from `replies`, in order. Returns the
/// lines it was sent once `replies` is used up.
fn fake_socket(replies: &[&str]) -> (PathBuf, thread::JoinHandle<Vec<String>>) {
    use std::io::{BufRead, BufReader, Write};
    // A socket path must stay short (108 bytes), so not under target/.
    let path = std::env::temp_dir().join(format!("w11c-{}-{}.sock", std::process::id(), nanos()));
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let replies: Vec<String> = replies.iter().map(|r| r.to_string()).collect();
    let socket = path.clone();
    let server = thread::spawn(move || {
        let mut seen = Vec::new();
        for reply in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            seen.push(line.trim_end().to_string());
            stream.write_all(format!("{reply}\n").as_bytes()).unwrap();
        }
        let _ = fs::remove_file(&socket);
        seen
    });
    (path, server)
}

#[test]
fn send_again_writes_the_item_then_sends_and_arms_nothing() {
    // No ignore-next (Win11Clip B45): `send` reads the clipboard itself, so the notice was never
    // used up and swallowed the user's next copy.
    let (socket, server) = fake_socket(&["0 {}", "0 sent"]);
    let mut wrote = false;
    let answer = send_again(
        &LastImage::default(),
        &socket,
        text("hello"),
        holding("something else"),
        || {
            wrote = true;
            Ok(())
        },
    );
    assert_eq!(answer, Ok("sent".into()));
    assert!(wrote);
    assert_eq!(server.join().unwrap(), ["status", "send"]);
}

#[test]
fn send_again_skips_the_write_when_the_clipboard_already_holds_it() {
    let (socket, server) = fake_socket(&["0 {}", "0 sent"]);
    let answer = send_again(
        &LastImage::default(),
        &socket,
        text("hello"),
        holding("hello"),
        || panic!("nothing to write"),
    );
    assert_eq!(answer, Ok("sent".into()));
    assert_eq!(server.join().unwrap(), ["status", "send"]);
}

#[test]
fn send_again_reports_clipsync_refusals_and_writes_nothing_when_it_does_not_answer() {
    let (socket, server) = fake_socket(&["4 something broke"]);
    let answer = send_again(
        &LastImage::default(),
        &socket,
        text("hello"),
        Board::default(),
        || panic!("must not write when clipsync refuses"),
    );
    assert_eq!(answer, Err("clipsync: something broke".into()));
    assert_eq!(server.join().unwrap(), ["status"]);

    let (socket, server) = fake_socket(&["0 {}", "4 paused: nothing is sent"]);
    let answer = send_again(
        &LastImage::default(),
        &socket,
        text("x"),
        Board::default(),
        || Ok(()),
    );
    assert_eq!(answer, Err("paused: nothing is sent".into()));
    server.join().unwrap();
}

#[test]
fn send_again_without_clipsync_is_an_error_not_a_hang() {
    let fake = Fake::new("send-again-none");
    let started = Instant::now();
    let answer = send_again(
        &LastImage::default(),
        &fake.dir.join("missing.sock"),
        text("x"),
        Board::default(),
        || panic!("nothing to write"),
    );
    assert!(answer.unwrap_err().contains("not running"));
    assert!(started.elapsed() < Duration::from_secs(2));
}

// -- ignore-next over the control socket (Win11Clip B44) --------------------------------------

/// A control socket that waits `delay` before it answers "0 armed", and records when it armed.
fn slow_socket(delay: Duration) -> (PathBuf, thread::JoinHandle<(String, Instant)>) {
    use std::io::{BufRead, BufReader, Write};
    let path =
        std::env::temp_dir().join(format!("w11c-slow-{}-{}.sock", std::process::id(), nanos()));
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let socket = path.clone();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        thread::sleep(delay);
        let armed = Instant::now();
        let _ = stream.write_all(b"0 armed\n");
        let _ = fs::remove_file(&socket);
        (line.trim_end().to_string(), armed)
    });
    (path, server)
}

#[test]
fn over_the_socket_the_write_comes_only_after_the_daemon_armed() {
    // A daemon slower than the command's 150 ms budget, as on a busy laptop: the write must
    // still wait for "armed" (before B44 the paste went on and the daemon armed too late).
    let (socket, server) = slow_socket(Duration::from_millis(250));
    let teller = Teller::Socket(socket);
    let notice = notify_with(
        &LastImage::default(),
        true,
        Some(&teller),
        text("😀"),
        holding("my copy"),
        teller.budget(),
    );
    let written = Instant::now();
    let (line, armed) = server.join().unwrap();
    assert_eq!(notice, Notice::Told);
    assert_eq!(line, "ignore-next");
    assert!(
        armed <= written,
        "the clipboard was written before the daemon armed"
    );
}

#[test]
fn a_socket_that_never_answers_gives_up_within_its_budget() {
    let (socket, _server) = slow_socket(Duration::from_secs(3));
    let teller = Teller::Socket(socket);
    let started = Instant::now();
    let notice = notify_with(
        &LastImage::default(),
        true,
        Some(&teller),
        text("x"),
        holding("y"),
        teller.budget(),
    );
    assert_eq!(notice, Notice::TimedOut);
    assert!(started.elapsed() < SOCKET_BUDGET + Duration::from_millis(300));
}

#[test]
fn a_socket_file_with_no_daemon_does_not_stop_the_paste() {
    let path =
        std::env::temp_dir().join(format!("w11c-dead-{}-{}.sock", std::process::id(), nanos()));
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    let teller = Teller::Socket(path.clone());
    let started = Instant::now();
    let notice = notify_with(
        &LastImage::default(),
        true,
        Some(&teller),
        text("x"),
        holding("y"),
        teller.budget(),
    );
    let _ = fs::remove_file(&path);
    assert_eq!(notice, Notice::NotStarted);
    assert!(started.elapsed() < Duration::from_millis(300));
}

#[test]
fn the_socket_is_used_when_there_and_a_configured_command_always_wins() {
    let fake = Fake::new("teller");
    let (socket, server) = fake_socket(&["0 armed"]);
    let path_var = OsString::from(fake.dir.as_os_str());
    // No command configured, socket there: the socket.
    assert_eq!(
        choose_teller("", Some(&socket), Some(&path_var), None),
        Some(Teller::Socket(socket.clone()))
    );
    // A configured command wins over the socket.
    let configured = fake.command();
    assert_eq!(
        choose_teller(configured.to_str().unwrap(), Some(&socket), None, None),
        Some(Teller::Command(configured.clone()))
    );
    // No socket (or a plain file in its place): nobody, even with the command on PATH (it
    // would reach clipsync through the same socket; installed but stopped, it only cost every
    // paste a Python start).
    let not_a_socket = fake.dir.join("calls-file");
    fs::write(&not_a_socket, "").unwrap();
    assert_eq!(
        choose_teller("", Some(&not_a_socket), Some(&path_var), None),
        None
    );
    assert_eq!(choose_teller("", None, Some(&path_var), None), None);
    // A configured command is still used without a socket.
    assert_eq!(
        choose_teller(configured.to_str().unwrap(), None, None, None),
        Some(Teller::Command(configured.clone()))
    );
    assert_eq!(choose_teller("", None, None, None), None);
    // Let the fake server finish.
    let _ = win11clip_lib::clipsync_feed::request(&socket, "ignore-next", Duration::from_secs(1));
    server.join().unwrap();
}
