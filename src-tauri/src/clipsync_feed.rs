//! What clipsync says about clips arriving from other devices, read from its local status feed.
//!
//! clipsync (a separate program) syncs the clipboard between devices. Its control socket,
//! `$CLIPSYNC_CONTROL_SOCKET` or `$XDG_RUNTIME_DIR/clipsync/control.sock`, streams one JSON
//! object per line after a `subscribe` request: a `snapshot` first, then `roster`, `flow`,
//! `hub`, `rules` and `lagged` events (clipsync-lab `docs/design/status-protocol.md`, part 5).
//! The feed never carries clip content.
//!
//! Win11Clip uses it for three things:
//!
//! * a placeholder for an image that clipsync has received but that has not reached
//!   Win11Clip's history yet, and a failure state when it never does ([`Feed::tick`]);
//! * the device a new history item came from ([`Feed::claim`]);
//! * sending an item to the other devices again ([`request`], `ignore-next` then `send`).
//!
//! Without clipsync (no socket, an old daemon without `subscribe`, a daemon that stops) none
//! of this shows and nothing else changes. The socket is retried with a growing pause.
//!
//! Matching is by kind and time only, because the feed has no content and no hash: a clip from
//! another device that lands while you copy something of the same kind on this computer can be
//! credited to the wrong one. Image placeholders only appear when the sender's content type is
//! known (a group can leave `mime` out; then nothing is shown).

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A text that arrives later than this after its `flow` event is not credited to the device.
pub const TEXT_WINDOW: Duration = Duration::from_secs(5);
/// How long an image may take before its placeholder turns into a failure: this base...
pub const IMAGE_TIMEOUT_BASE: Duration = Duration::from_secs(15);
/// ...plus this per MiB of the encrypted size clipsync reported...
pub const IMAGE_TIMEOUT_PER_MIB: Duration = Duration::from_secs(2);
/// ...but never more than this.
pub const IMAGE_TIMEOUT_MAX: Duration = Duration::from_secs(60);
/// A failure stays on screen this long, unless dismissed. An image that lands meanwhile still
/// replaces it.
pub const FAILED_KEEP: Duration = Duration::from_secs(60);
/// At most this many arrivals are tracked; the oldest go first.
pub const MAX_PENDING: usize = 8;

/// The device an item came from, as stored with the item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct ItemSource {
    pub device_id: String,
    pub name: String,
    /// `phone`, `tablet`, `laptop`, `relay` or `other`, as clipsync says.
    #[serde(default)]
    pub kind: String,
    /// clipsync's identity colour index (0 to 5), if it gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub color: Option<u8>,
    pub online: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
    /// The sender did not say (`mime` is null).
    Unknown,
}

impl Kind {
    fn of(mime: Option<&str>) -> Self {
        match mime {
            Some(m) if m.starts_with("image/") => Kind::Image,
            Some(m) if m.starts_with("text/") => Kind::Text,
            _ => Kind::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Arriving,
    Failed,
}

/// A clip clipsync has received that Win11Clip has not seen yet.
#[derive(Debug, Clone, Serialize)]
pub struct Pending {
    pub id: u64,
    pub source: ItemSource,
    pub kind: Kind,
    pub mime: Option<String>,
    /// The encrypted size clipsync reported (not the image's own size).
    pub bytes: u64,
    pub state: State,
    #[serde(skip)]
    started: Instant,
    #[serde(skip)]
    failed_at: Option<Instant>,
}

impl Pending {
    fn deadline(&self) -> Duration {
        let mib = (self.bytes / (1024 * 1024)) as u32;
        (IMAGE_TIMEOUT_BASE + IMAGE_TIMEOUT_PER_MIB * mib).min(IMAGE_TIMEOUT_MAX)
    }
}

/// What the popup shows: whether clipsync is there, its devices, and the image placeholders.
#[derive(Debug, Clone, Default, Serialize)]
pub struct View {
    /// clipsync's feed is connected.
    pub available: bool,
    /// clipsync itself is connected to its hub.
    pub connected: bool,
    pub paused: bool,
    pub you: Option<String>,
    pub devices: Vec<Device>,
    /// Image placeholders only, oldest first.
    pub pending: Vec<Pending>,
}

/// The state built from the feed. Pure: no sockets and no clocks of its own.
#[derive(Debug, Default)]
pub struct Feed {
    available: bool,
    connected: bool,
    paused: bool,
    you: Option<String>,
    devices: HashMap<String, Device>,
    pending: Vec<Pending>,
    next_id: u64,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

impl Feed {
    pub fn view(&self) -> View {
        let mut devices: Vec<Device> = self.devices.values().cloned().collect();
        devices.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        View {
            available: self.available,
            connected: self.connected,
            paused: self.paused,
            you: self.you.clone(),
            devices,
            pending: self
                .pending
                .iter()
                .filter(|p| p.kind == Kind::Image)
                .cloned()
                .collect(),
        }
    }

    pub fn is_available(&self) -> bool {
        self.available
    }

    /// The feed connected (`true`) or went away (`false`). Going away forgets the devices;
    /// arrivals keep their deadlines.
    pub fn set_available(&mut self, available: bool) -> bool {
        if self.available == available {
            return false;
        }
        self.available = available;
        if !available {
            self.connected = false;
            self.devices.clear();
            self.you = None;
        }
        true
    }

    fn set_devices(&mut self, list: &Value) {
        let Some(list) = list.as_array() else {
            return;
        };
        self.devices = list
            .iter()
            .filter_map(|d| {
                let id = text(d, "id")?;
                Some((
                    id.clone(),
                    Device {
                        name: text(d, "name").unwrap_or_else(|| id.clone()),
                        kind: text(d, "kind").unwrap_or_else(|| "other".into()),
                        color: d
                            .get("color")
                            .and_then(Value::as_u64)
                            .map(|c| c.min(255) as u8),
                        online: d.get("online").and_then(Value::as_bool).unwrap_or(false),
                        id,
                    },
                ))
            })
            .collect();
    }

    fn source(&self, device_id: &str) -> ItemSource {
        match self.devices.get(device_id) {
            Some(d) => ItemSource {
                device_id: d.id.clone(),
                name: d.name.clone(),
                kind: d.kind.clone(),
                color: d.color,
            },
            None => ItemSource {
                device_id: device_id.to_owned(),
                name: device_id.to_owned(),
                kind: "other".into(),
                color: None,
            },
        }
    }

    /// Applies one line of the feed. Returns true when the view changed. Lines that are not
    /// JSON objects, events of another version and unknown events are ignored.
    pub fn apply(&mut self, line: &str, now: Instant) -> bool {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        if event
            .get("v")
            .and_then(Value::as_u64)
            .is_some_and(|v| v != 1)
        {
            return false;
        }
        match event.get("event").and_then(Value::as_str) {
            Some("snapshot") => {
                self.connected = event
                    .get("connected")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.paused = event
                    .get("paused")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.you = event.get("you").and_then(|y| text(y, "id"));
                self.set_devices(event.get("devices").unwrap_or(&Value::Null));
                true
            }
            Some("roster") => {
                self.set_devices(event.get("devices").unwrap_or(&Value::Null));
                true
            }
            Some("hub") => {
                self.connected = event
                    .get("connected")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                true
            }
            Some("rules") => {
                self.paused = event
                    .get("paused")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                true
            }
            Some("flow") if event.get("dir").and_then(Value::as_str) == Some("in") => {
                let Some(from) = text(&event, "from") else {
                    return false;
                };
                let mime = text(&event, "mime");
                let kind = Kind::of(mime.as_deref());
                self.next_id += 1;
                self.pending.push(Pending {
                    id: self.next_id,
                    source: self.source(&from),
                    kind,
                    mime,
                    bytes: event.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                    state: State::Arriving,
                    started: now,
                    failed_at: None,
                });
                if self.pending.len() > MAX_PENDING {
                    self.pending.remove(0);
                }
                kind == Kind::Image
            }
            _ => false,
        }
    }

    /// A new history item of `kind` appeared: the oldest arrival it can be, if any, is taken
    /// off the list and its device returned. Text only matches within [`TEXT_WINDOW`]; an
    /// image matches until its failure is dropped.
    pub fn claim(&mut self, kind: Kind, now: Instant) -> Option<ItemSource> {
        let index = self.pending.iter().position(|p| {
            let fits = p.kind == kind || p.kind == Kind::Unknown;
            let fresh = match kind {
                Kind::Image => true,
                _ => now.duration_since(p.started) <= TEXT_WINDOW,
            };
            fits && fresh
        })?;
        Some(self.pending.remove(index).source)
    }

    /// Ages the arrivals: an image past its deadline fails, a failure past [`FAILED_KEEP`] and
    /// any text or unknown arrival past [`TEXT_WINDOW`] (or the image deadline) is dropped.
    /// Returns true when the view changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        for p in &mut self.pending {
            if p.kind == Kind::Image
                && p.state == State::Arriving
                && now.duration_since(p.started) >= p.deadline()
            {
                p.state = State::Failed;
                p.failed_at = Some(now);
                changed = true;
            }
        }
        let before = self.pending.len();
        self.pending.retain(|p| match (p.kind, p.failed_at) {
            (Kind::Image, Some(at)) => now.duration_since(at) < FAILED_KEEP,
            (Kind::Image, None) => true,
            (Kind::Text, _) => now.duration_since(p.started) <= TEXT_WINDOW,
            (Kind::Unknown, _) => now.duration_since(p.started) <= IMAGE_TIMEOUT_MAX,
        });
        let dropped_image = self.pending.len() != before;
        changed || dropped_image
    }

    /// The user closed a failure (or a placeholder).
    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.pending.len();
        self.pending.retain(|p| p.id != id);
        self.pending.len() != before
    }
}

// -- the socket ------------------------------------------------------------------------------

/// clipsync's control socket, as clipsync itself finds it.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CLIPSYNC_CONTROL_SOCKET").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|p| !p.is_empty())?;
    Some(PathBuf::from(runtime).join("clipsync/control.sock"))
}

/// One request on the control socket: `line` goes out, `(code, message)` comes back.
pub fn request(socket: &Path, line: &str, timeout: Duration) -> Result<(i32, String), String> {
    let mut stream =
        UnixStream::connect(socket).map_err(|e| format!("clipsync is not running ({e})"))?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|_| stream.set_write_timeout(Some(timeout)))
        .map_err(|e| e.to_string())?;
    stream
        .write_all(format!("{line}\n").as_bytes())
        .map_err(|e| format!("clipsync did not take the request ({e})"))?;
    let mut reply = String::new();
    BufReader::new(stream.take(64 * 1024))
        .read_line(&mut reply)
        .map_err(|e| format!("clipsync did not answer ({e})"))?;
    let reply = reply.trim_end();
    let (code, message) = reply.split_once(' ').unwrap_or((reply, ""));
    let code = code
        .parse::<i32>()
        .map_err(|_| format!("unexpected answer from clipsync: {reply:.80}"))?;
    Ok((code, message.to_owned()))
}

/// How long to wait before trying the socket again after `failures` failures in a row.
pub fn backoff(failures: u32) -> Duration {
    Duration::from_secs(match failures {
        0 => 0,
        1 => 2,
        2 => 5,
        3 => 10,
        _ => 30,
    })
}

/// Follows the feed until `stop()` (checked about once a second) says so. `update` is called
/// with the new view whenever it changes, from this thread. `enabled()` off disconnects.
pub fn follow(
    socket: impl Fn() -> Option<PathBuf>,
    enabled: impl Fn() -> bool,
    feed: &parking_lot::Mutex<Feed>,
    update: impl Fn(View),
    stop: impl Fn() -> bool,
) {
    let mut failures = 0u32;
    let enabled = || enabled() && !stop();
    while !stop() {
        let path = if enabled() { socket() } else { None };
        let stream = path.as_deref().and_then(|p| UnixStream::connect(p).ok());
        let Some(stream) = stream else {
            if feed.lock().set_available(false) {
                update(feed.lock().view());
            }
            failures = failures.saturating_add(1);
            idle(
                feed,
                &update,
                &stop,
                backoff(failures).max(Duration::from_secs(1)),
            );
            continue;
        };
        let read_ok = read_stream(stream, &enabled, feed, &update);
        if read_ok {
            eprintln!("[clipsync] feed closed; trying again");
        }
        if feed.lock().set_available(false) {
            update(feed.lock().view());
        }
        // A stream that ended at once (an old daemon without `subscribe`, too many
        // subscribers) counts as a failure; one that ran for a while starts over quickly.
        failures = if read_ok {
            1
        } else {
            failures.saturating_add(1)
        };
        idle(feed, &update, &stop, backoff(failures));
    }
}

/// Waits `duration`, still ageing the placeholders once a second.
fn idle(
    feed: &parking_lot::Mutex<Feed>,
    update: &impl Fn(View),
    stop: &impl Fn() -> bool,
    duration: Duration,
) {
    let end = Instant::now() + duration;
    loop {
        let now = Instant::now();
        if now >= end || stop() {
            return;
        }
        std::thread::sleep((end - now).min(Duration::from_secs(1)));
        let mut f = feed.lock();
        if f.tick(Instant::now()) {
            update(f.view());
        }
    }
}

/// Reads one subscription until it ends. True when it delivered a snapshot.
fn read_stream(
    mut stream: UnixStream,
    enabled: &impl Fn() -> bool,
    feed: &parking_lot::Mutex<Feed>,
    update: &impl Fn(View),
) -> bool {
    if stream.write_all(b"subscribe\n").is_err()
        || stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .is_err()
    {
        return false;
    }
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    let mut got_snapshot = false;
    loop {
        if !enabled() {
            return got_snapshot;
        }
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => return got_snapshot,
            Ok(_) if line.ends_with(b"\n") => {
                let text = String::from_utf8_lossy(&line);
                let mut f = feed.lock();
                if !got_snapshot {
                    // The first line is the snapshot, or `<code> <message>` when refused.
                    if !text.trim_start().starts_with('{') {
                        eprintln!("[clipsync] feed refused: {:.80}", text.trim());
                        return false;
                    }
                    got_snapshot = true;
                    f.set_available(true);
                    eprintln!("[clipsync] feed connected");
                }
                let changed = f.apply(&text, Instant::now());
                let ticked = f.tick(Instant::now());
                if changed || ticked {
                    update(f.view());
                }
                line.clear();
            }
            Ok(_) => {
                // A partial line (read timed out mid-line); a runaway one must not grow forever.
                if line.len() > 1024 * 1024 {
                    return got_snapshot;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                let mut f = feed.lock();
                if f.tick(Instant::now()) {
                    update(f.view());
                }
            }
            Err(_) => return got_snapshot,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAPSHOT: &str = r#"{"event":"snapshot","v":1,"time":1,"you":{"id":"laptop-1","name":"Laptop","kind":"laptop"},"connected":true,"paused":false,"hub":null,"devices":[{"id":"phone-1","name":"Pixel","kind":"phone","color":2,"online":true,"last_seen":1,"self":false,"send":true,"receive":true},{"id":"laptop-1","name":"Laptop","kind":"laptop","color":0,"online":true,"last_seen":1,"self":true}],"rules":{"paused":false,"send_to":{},"receive_from":{}}}"#;

    fn flow(mime: &str, bytes: u64) -> String {
        format!(
            r#"{{"event":"flow","v":1,"dir":"in","from":"phone-1","mime":{mime},"bytes":{bytes},"time":2}}"#
        )
    }

    fn fed() -> (Feed, Instant) {
        let mut feed = Feed::default();
        let now = Instant::now();
        feed.set_available(true);
        assert!(feed.apply(SNAPSHOT, now));
        (feed, now)
    }

    #[test]
    fn snapshot_gives_devices_and_state() {
        let (feed, _) = fed();
        let view = feed.view();
        assert!(view.available && view.connected && !view.paused);
        assert_eq!(view.you.as_deref(), Some("laptop-1"));
        assert_eq!(view.devices.len(), 2);
        let pixel = view.devices.iter().find(|d| d.id == "phone-1").unwrap();
        assert_eq!((pixel.name.as_str(), pixel.color), ("Pixel", Some(2)));
    }

    #[test]
    fn an_incoming_image_shows_a_placeholder_until_the_image_lands() {
        let (mut feed, now) = fed();
        assert!(feed.apply(&flow(r#""image/png""#, 48213), now));
        let view = feed.view();
        assert_eq!(view.pending.len(), 1);
        assert_eq!(view.pending[0].state, State::Arriving);
        assert_eq!(view.pending[0].source.name, "Pixel");
        let source = feed
            .claim(Kind::Image, now + Duration::from_secs(2))
            .unwrap();
        assert_eq!(source.device_id, "phone-1");
        assert_eq!(source.color, Some(2));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn an_image_that_never_lands_fails_then_goes() {
        let (mut feed, now) = fed();
        feed.apply(&flow(r#""image/jpeg""#, 3 * 1024 * 1024), now);
        let deadline = IMAGE_TIMEOUT_BASE + IMAGE_TIMEOUT_PER_MIB * 3;
        assert!(!feed.tick(now + deadline - Duration::from_millis(1)));
        assert!(feed.tick(now + deadline));
        assert_eq!(feed.view().pending[0].state, State::Failed);
        // Still claimable if it lands late: the failure is replaced by the item.
        let mut late = Feed::default();
        late.apply(SNAPSHOT, now);
        late.apply(&flow(r#""image/jpeg""#, 10), now);
        late.tick(now + IMAGE_TIMEOUT_MAX);
        assert!(late.claim(Kind::Image, now + IMAGE_TIMEOUT_MAX).is_some());
        // Dropped after FAILED_KEEP.
        assert!(feed.tick(now + deadline + FAILED_KEEP));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn deadline_grows_with_size_but_has_a_cap() {
        let (mut feed, now) = fed();
        feed.apply(&flow(r#""image/png""#, 500 * 1024 * 1024), now);
        assert!(!feed.tick(now + IMAGE_TIMEOUT_MAX - Duration::from_millis(1)));
        assert!(feed.tick(now + IMAGE_TIMEOUT_MAX));
    }

    #[test]
    fn text_is_credited_but_never_shown_as_a_placeholder() {
        let (mut feed, now) = fed();
        assert!(
            !feed.apply(&flow(r#""text/plain""#, 212), now),
            "no visible change"
        );
        assert!(feed.view().pending.is_empty());
        assert_eq!(
            feed.claim(Kind::Text, now + Duration::from_secs(1))
                .map(|s| s.name),
            Some("Pixel".into())
        );
    }

    #[test]
    fn a_late_text_is_not_credited() {
        let (mut feed, now) = fed();
        feed.apply(&flow(r#""text/plain""#, 212), now);
        assert!(feed
            .claim(Kind::Text, now + TEXT_WINDOW + Duration::from_millis(1))
            .is_none());
    }

    #[test]
    fn kinds_do_not_cross_and_the_oldest_arrival_goes_first() {
        let (mut feed, now) = fed();
        feed.apply(&flow(r#""image/png""#, 1), now);
        feed.apply(&flow(r#""text/plain""#, 1), now);
        feed.apply(
            r#"{"event":"flow","v":1,"dir":"in","from":"tablet-9","mime":"image/png","bytes":1,"time":3}"#,
            now,
        );
        let text = feed.claim(Kind::Text, now).unwrap();
        assert_eq!(text.device_id, "phone-1");
        assert_eq!(feed.claim(Kind::Image, now).unwrap().device_id, "phone-1");
        let unknown = feed.claim(Kind::Image, now).unwrap();
        assert_eq!(
            (unknown.device_id.as_str(), unknown.name.as_str()),
            ("tablet-9", "tablet-9"),
            "a device not in the roster is named by its id"
        );
        assert!(feed.claim(Kind::Image, now).is_none());
    }

    #[test]
    fn unknown_type_is_credited_to_either_kind_and_not_shown() {
        let (mut feed, now) = fed();
        assert!(!feed.apply(&flow("null", 99), now));
        assert!(feed.view().pending.is_empty());
        assert!(feed.claim(Kind::Image, now).is_some());
    }

    #[test]
    fn outgoing_flows_other_versions_and_junk_are_ignored() {
        let (mut feed, now) = fed();
        assert!(!feed.apply(
            r#"{"event":"flow","v":1,"dir":"out","to":["phone-1"],"mime":"image/png","bytes":1,"time":1}"#,
            now
        ));
        assert!(!feed.apply(
            r#"{"event":"flow","v":2,"dir":"in","from":"phone-1","mime":"image/png","bytes":1,"time":1}"#,
            now
        ));
        assert!(!feed.apply("not json", now));
        assert!(!feed.apply(r#"{"event":"lagged","v":1,"dropped":4}"#, now));
        assert!(!feed.apply(
            r#"{"event":"flow","v":1,"dir":"in","mime":"image/png"}"#,
            now
        ));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn at_most_max_pending_are_kept() {
        let (mut feed, now) = fed();
        for _ in 0..MAX_PENDING + 3 {
            feed.apply(&flow(r#""image/png""#, 1), now);
        }
        assert_eq!(feed.view().pending.len(), MAX_PENDING);
    }

    #[test]
    fn hub_and_rules_events_update_the_state() {
        let (mut feed, now) = fed();
        assert!(feed.apply(
            r#"{"event":"hub","v":1,"time":1,"connected":false,"hub":null}"#,
            now
        ));
        assert!(!feed.view().connected);
        assert!(feed.apply(
            r#"{"event":"rules","v":1,"paused":true,"send_to":{},"receive_from":{}}"#,
            now
        ));
        assert!(feed.view().paused);
    }

    #[test]
    fn losing_the_feed_forgets_devices_but_keeps_placeholders() {
        let (mut feed, now) = fed();
        feed.apply(&flow(r#""image/png""#, 1), now);
        assert!(feed.set_available(false));
        let view = feed.view();
        assert!(!view.available && view.devices.is_empty());
        assert_eq!(view.pending.len(), 1);
        assert!(!feed.set_available(false), "no change the second time");
    }

    #[test]
    fn dismiss_removes_a_placeholder() {
        let (mut feed, now) = fed();
        feed.apply(&flow(r#""image/png""#, 1), now);
        let id = feed.view().pending[0].id;
        assert!(feed.dismiss(id));
        assert!(!feed.dismiss(id));
    }

    #[test]
    fn backoff_grows_and_stops_growing() {
        assert!(backoff(1) < backoff(2) && backoff(2) < backoff(3));
        assert_eq!(backoff(4), backoff(40));
    }
}
