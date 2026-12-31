//! clipsync is optional (2026-12-31): what Settings finds (running, installed but stopped, not
//! installed) and the link setting, which only Win11Clip writes and which old settings files
//! keep as it was.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use win11clip_lib::clipsync_link::{detect, Found, SERVICE};
use win11clip_lib::user_settings::UserSettings;

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

fn temp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "link-{name}-{}-{}",
        std::process::id(),
        nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A control socket that answers one request with `reply`.
fn socket_answering(reply: &'static str) -> (PathBuf, thread::JoinHandle<String>) {
    let path =
        std::env::temp_dir().join(format!("w11c-link-{}-{}.sock", std::process::id(), nanos()));
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let socket = path.clone();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        stream.write_all(format!("{reply}\n").as_bytes()).unwrap();
        let _ = fs::remove_file(&socket);
        line.trim_end().to_owned()
    });
    (path, server)
}

#[test]
fn a_running_clipsync_is_found_by_its_status() {
    let (socket, server) = socket_answering(
        r#"0 {"event":"snapshot","v":1,"you":{"id":"l","name":"Laptop"},"features":{"incoming":1},"devices":[{"id":"p","online":true},{"id":"l","self":true,"online":true}]}"#,
    );
    let home = temp("running");
    assert_eq!(
        detect(Some(&socket), None, Some(&home)),
        Found::Running {
            name: Some("Laptop".into()),
            devices: 1,
            online: 1,
            tiles: true
        }
    );
    assert_eq!(server.join().unwrap(), "status");
}

#[test]
fn installed_but_stopped_is_told_apart_from_absent() {
    let home = temp("stopped");
    let no_socket = home.join("run/clipsync/control.sock");
    // Nothing: absent.
    assert_eq!(detect(Some(&no_socket), None, Some(&home)), Found::Absent);
    // The command alone: stopped, nothing Win11Clip can start.
    let bin = home.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let command = bin.join("clipsync");
    fs::write(&command, "#!/bin/sh\nexit 2\n").unwrap();
    fs::set_permissions(&command, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        detect(Some(&no_socket), Some(bin.as_os_str()), Some(&home)),
        Found::Stopped { service: false }
    );
    // The user service: stopped, and Win11Clip can start it.
    let units = home.join(".config/systemd/user");
    fs::create_dir_all(&units).unwrap();
    fs::write(units.join(SERVICE), "[Service]\nExecStart=/bin/true\n").unwrap();
    assert_eq!(
        detect(Some(&no_socket), None, Some(&home)),
        Found::Stopped { service: true }
    );
    // A socket file left behind, nobody listening: still stopped, found at once.
    let stale = std::env::temp_dir().join(format!(
        "w11c-stale-{}-{}.sock",
        std::process::id(),
        nanos()
    ));
    drop(std::os::unix::net::UnixListener::bind(&stale).unwrap());
    let started = std::time::Instant::now();
    assert_eq!(
        detect(Some(&stale), None, Some(&home)),
        Found::Stopped { service: true }
    );
    assert!(started.elapsed().as_millis() < 500);
    let _ = fs::remove_file(stale);
}

#[test]
fn a_new_settings_file_is_not_linked_and_an_old_one_keeps_its_setup() {
    // New: not linked, so nothing of clipsync runs until Connect.
    let new = UserSettings::default();
    assert_eq!(new.clipsync_linked, Some(false));
    assert!(!new.is_clipsync_linked() && !new.follows_clipsync_feed());
    assert!(!new.tells_clipsync_about_pastes());
    // A file from before the link: linked when the activity was on (the old default).
    let mut file = serde_json::to_value(UserSettings::default()).unwrap();
    file.as_object_mut().unwrap().remove("clipsync_linked");
    let old: UserSettings = serde_json::from_value(file.clone()).unwrap();
    assert_eq!(old.clipsync_linked, None);
    assert!(old.is_clipsync_linked() && old.follows_clipsync_feed());
    assert!(old.tells_clipsync_about_pastes());
    // ...and not linked when both clipsync switches were off.
    file["show_clipsync_activity"] = false.into();
    file["tell_clipsync_about_pastes"] = false.into();
    let off: UserSettings = serde_json::from_value(file).unwrap();
    assert!(!off.is_clipsync_linked());
}

#[test]
fn the_switches_only_count_while_linked() {
    let linked = UserSettings {
        clipsync_linked: Some(true),
        show_clipsync_activity: false,
        ..Default::default()
    };
    assert!(!linked.follows_clipsync_feed() && linked.tells_clipsync_about_pastes());
    let unlinked = UserSettings {
        clipsync_linked: Some(false),
        ..Default::default()
    };
    assert!(unlinked.show_clipsync_activity && !unlinked.follows_clipsync_feed());
    assert!(!unlinked.tells_clipsync_about_pastes());
}
