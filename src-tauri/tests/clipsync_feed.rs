//! The clipsync feed reader against a fake control socket that speaks clipsync's protocol.

use parking_lot::Mutex;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};
use win11clip_lib::clipsync_feed::{follow, request, Feed, Kind, State, View};

const SNAPSHOT: &str = r#"{"event":"snapshot","v":1,"time":1,"you":{"id":"laptop-1","name":"Laptop","kind":"laptop"},"connected":true,"paused":false,"hub":{"id":"tvbox","name":"TV box","role":"relay","self":false},"devices":[{"id":"phone-1","name":"Pixel","kind":"phone","color":3,"online":true,"last_seen":1,"self":false,"send":true,"receive":true}],"rules":{"paused":false,"send_to":{},"receive_from":{}}}"#;
const IMAGE_IN: &str = r#"{"event":"flow","v":1,"dir":"in","from":"phone-1","mime":"image/png","bytes":48213,"time":2}"#;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("w11c-feed-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Serves one connection: checks the request line, then writes `lines` with small gaps and
/// keeps the connection open until `hold` ends.
fn serve_once(listener: &UnixListener, expect: &str, lines: &[&str], hold: Duration) {
    let (stream, _) = listener.accept().unwrap();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request = String::new();
    reader.read_line(&mut request).unwrap();
    assert_eq!(request, format!("{expect}\n"));
    let mut stream = stream;
    for line in lines {
        stream.write_all(format!("{line}\n").as_bytes()).unwrap();
        thread::sleep(Duration::from_millis(30));
    }
    thread::sleep(hold);
}

fn wait_for(views: &mpsc::Receiver<View>, check: impl Fn(&View) -> bool) -> View {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let view = views.recv_timeout(left).expect("no matching view in time");
        if check(&view) {
            return view;
        }
    }
}

fn start(socket: &Path) -> (Arc<Mutex<Feed>>, mpsc::Receiver<View>, Arc<AtomicBool>) {
    let feed = Arc::new(Mutex::new(Feed::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (feed2, stop2, socket) = (feed.clone(), stop.clone(), socket.to_path_buf());
    thread::spawn(move || {
        follow(
            || Some(socket.clone()),
            || true,
            &feed2,
            |view| {
                let _ = tx.send(view);
            },
            || stop2.load(Ordering::SeqCst),
        )
    });
    (feed, rx, stop)
}

#[test]
fn subscribes_shows_the_placeholder_and_credits_the_image() {
    let dir = TempDir::new();
    let socket = dir.0.join("control.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        serve_once(
            &listener,
            "subscribe",
            &[SNAPSHOT, IMAGE_IN],
            Duration::from_secs(2),
        )
    });
    let (feed, views, stop) = start(&socket);

    let view = wait_for(&views, |v| !v.pending.is_empty());
    assert!(view.available && view.connected);
    assert_eq!(view.pending[0].state, State::Arriving);
    assert_eq!(view.pending[0].source.name, "Pixel");
    assert_eq!(view.pending[0].bytes, 48213);

    let source = feed.lock().claim(Kind::Image, Instant::now()).unwrap();
    assert_eq!(
        (source.device_id.as_str(), source.color),
        ("phone-1", Some(3))
    );
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
}

#[test]
fn a_daemon_that_goes_away_turns_the_feature_off_and_is_found_again() {
    let dir = TempDir::new();
    let socket = dir.0.join("control.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        // First daemon: snapshot, then it quits.
        serve_once(
            &listener,
            "subscribe",
            &[SNAPSHOT],
            Duration::from_millis(200),
        );
        // Back again (the reader retries after a short pause).
        serve_once(&listener, "subscribe", &[SNAPSHOT], Duration::from_secs(1));
    });
    let (_feed, views, stop) = start(&socket);
    wait_for(&views, |v| v.available);
    let gone = wait_for(&views, |v| !v.available);
    assert!(gone.devices.is_empty());
    wait_for(&views, |v| v.available);
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
}

#[test]
fn an_old_daemon_that_refuses_subscribe_is_not_an_error() {
    let dir = TempDir::new();
    let socket = dir.0.join("control.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        serve_once(
            &listener,
            "subscribe",
            &["4 unknown command"],
            Duration::from_millis(100),
        )
    });
    let (feed, _views, stop) = start(&socket);
    thread::sleep(Duration::from_millis(600));
    assert!(!feed.lock().is_available());
    stop.store(true, Ordering::SeqCst);
    server.join().unwrap();
}

#[test]
fn no_socket_means_no_feed_and_no_panic() {
    let dir = TempDir::new();
    let (feed, _views, stop) = start(&dir.0.join("missing.sock"));
    thread::sleep(Duration::from_millis(300));
    assert!(!feed.lock().is_available());
    stop.store(true, Ordering::SeqCst);
}

#[test]
fn request_sends_one_line_and_reads_the_code() {
    let dir = TempDir::new();
    let socket = dir.0.join("control.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = thread::spawn(move || {
        serve_once(&listener, "ignore-next", &["0 armed"], Duration::ZERO);
        serve_once(
            &listener,
            "send",
            &["4 paused: nothing is sent (clipsync pause off)"],
            Duration::ZERO,
        );
    });
    let timeout = Duration::from_secs(2);
    assert_eq!(
        request(&socket, "ignore-next", timeout),
        Ok((0, "armed".into()))
    );
    let (code, message) = request(&socket, "send", timeout).unwrap();
    assert_eq!(code, 4);
    assert!(message.starts_with("paused"));
    server.join().unwrap();
    let missing = request(&dir.0.join("missing.sock"), "send", timeout).unwrap_err();
    assert!(missing.contains("not running"), "{missing}");
}
