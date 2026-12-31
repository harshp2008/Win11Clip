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
//!
//! When the feed speaks matters (found in the live check, 2026-12-24): to a device that confirms
//! delivery (every current clipsync daemon), the hub sends `flow` `dir: "in"` only after the
//! device applied the clip, so the event can come after the item is already in the history.
//! Such an event carries `clip`; it never opens a placeholder, and it credits a history item of
//! its kind added in the last [`LATE_WINDOW`] instead ([`Feed::note_item`], [`View::credits`]).
//! A placeholder before arrival needs an earlier signal: `flow in` without `clip` (a device that
//! does not confirm), or clipsync's `incoming` event (clipsync-lab
//! `docs/design/incoming-status-feed.md`, feature `incoming` 1 in the snapshot): one entry per
//! clip on its way, keyed by its `id`, moving `sending`, `forwarding`, `writing`, `arrived` (or
//! `failed`, `timed_out`). Such a tile follows clipsync's states and its timers, not ours; when the
//! entry has `arrived`, the next clipboard item of its kind takes the tile's place ([`Feed::claim`]),
//! and an `arrived` with `written: false` (the clipboard already held it) just removes the tile.
//! The older proposed shape (`from` as a plain id, `bytes`) is still read.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::tile_order::{self, TileKey};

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
/// A clipboard item this soon after clipsync's `arrived` for a tile takes that tile's place.
pub const ARRIVED_WINDOW: Duration = Duration::from_secs(3);
/// Tiles that clipsync drives are kept this long while its feed is gone (it may be restarting).
pub const RECONNECT_GRACE: Duration = Duration::from_secs(5);
/// A history item added this long before a late `flow in` can still be credited to it.
pub const LATE_WINDOW: Duration = Duration::from_secs(5);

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

/// A device in the clipsync group, as the popup shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub color: Option<u8>,
    pub online: bool,
    /// clipsync's send rules let this computer send to it (`send` in the snapshot; true when
    /// clipsync does not say).
    pub send: bool,
}

/// What an incoming clip is, from its MIME type.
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

/// Where an incoming clip is: still arriving, or failed.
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
    /// A placeholder on screen (an early signal), not only something to credit.
    #[serde(skip)]
    shown: bool,
    /// Opened by an `incoming` announce; the `flow in` for it is still to come.
    #[serde(skip)]
    announced: bool,
    /// clipsync's id for this clip, when its `incoming` entries drive the tile.
    #[serde(skip)]
    cs_id: Option<String>,
    /// clipsync's state for it (`sending`, `forwarding`, `writing`, `arrived`, `failed`,
    /// `timed_out`), when it drives the tile: the popup shows the phase (the feed has no byte
    /// progress in version 1).
    #[serde(rename = "phase")]
    cs_state: Option<String>,
    /// Why it failed: clipsync's `reason`, or `clipsync_restarted`, `clipsync_gone` (the feed
    /// went away for good) or `timeout` (Win11Clip's own timer, for tiles clipsync does not
    /// drive).
    pub reason: Option<String>,
    /// Where the tile sits in the list (tile_order.rs): when it opened here and the sender's
    /// order.
    pub key: TileKey,
    /// When clipsync said it is on the clipboard (the item is about to be seen here).
    #[serde(skip)]
    arrived_at: Option<Instant>,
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
    /// History items (by id) that a late event credited to a device; the app stores them.
    #[serde(skip)]
    pub credits: Vec<(String, ItemSource)>,
}

/// A history item added lately, kept for [`LATE_WINDOW`] for a late `flow in`.
#[derive(Debug)]
struct Recent {
    item_id: String,
    kind: Kind,
    at: Instant,
    /// The device it was credited to, if any.
    credited: Option<String>,
    /// Credited from an `incoming` announce: the device's confirmed `flow in` is still to come.
    awaits_flow: bool,
    /// Copied on this computer: clipsync sent it out (`flow out`), so it came from nowhere.
    local: bool,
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
    recent: Vec<Recent>,
    credits: Vec<(String, ItemSource)>,
    /// Whether the last [`Feed::claim`] took an announced arrival (see `Recent::awaits_flow`).
    last_claim_announced: bool,
    /// `flow out` events not yet matched to a local history item.
    outs: Vec<(Kind, Instant)>,
    /// clipsync's `session` from the last snapshot: a new one means it restarted.
    session: Option<String>,
    /// When the feed went away, for [`RECONNECT_GRACE`].
    lost_at: Option<Instant>,
    /// The last tile's `opened_ms`: each new one is later, so tiles without a sender's order
    /// still sort the way they opened.
    last_opened_ms: i64,
}

/// What [`Feed::claim_tile`] found for a new history item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    pub source: ItemSource,
    /// The tile it replaces, if it had one on screen: the item goes in its place.
    pub slot: Option<TileKey>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

impl Feed {
    /// What the popup shows now: devices (by name) and the incoming clips.
    pub fn view(&self) -> View {
        let mut devices: Vec<Device> = self.devices.values().cloned().collect();
        devices.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        View {
            available: self.available,
            connected: self.connected,
            paused: self.paused,
            you: self.you.clone(),
            devices,
            pending: {
                let mut shown: Vec<Pending> = self
                    .pending
                    .iter()
                    .filter(|p| p.shown && p.kind == Kind::Image)
                    .cloned()
                    .collect();
                // Oldest first, by the sender's order where there is one (clips copied together
                // stay in order even when they finish out of order). The popup places each tile
                // in the list by its key (tile_order.rs).
                shown.sort_by(|a, b| tile_order::newest_first(&b.key, &a.key));
                shown
            },
            credits: Vec::new(),
        }
    }

    /// A key for a tile opening now.
    fn open_key(&mut self, order: Option<(u64, u64, String)>) -> TileKey {
        let now_ms = chrono::Utc::now().timestamp_millis();
        self.last_opened_ms = now_ms.max(self.last_opened_ms + 1);
        TileKey {
            opened_ms: self.last_opened_ms,
            order,
        }
    }

    /// Forgets every tile and device (Win11Clip was unlinked from clipsync, or the activity
    /// setting turned off): nothing of clipsync shows. Returns true when anything was shown.
    pub fn clear(&mut self) -> bool {
        let shown = self.available || self.pending.iter().any(|p| p.shown);
        *self = Feed {
            last_opened_ms: self.last_opened_ms,
            ..Feed::default()
        };
        shown
    }

    /// [`Feed::view`] with the credits made since the last call.
    pub fn take_view(&mut self) -> View {
        let mut view = self.view();
        view.credits = std::mem::take(&mut self.credits);
        view
    }

    /// The app added a history item of `kind` (after [`Feed::claim`]), credited or not.
    pub fn note_item(&mut self, item_id: &str, kind: Kind, credited: Option<&str>, now: Instant) {
        self.recent
            .retain(|r| now.duration_since(r.at) <= LATE_WINDOW);
        let awaits_flow = credited.is_some() && std::mem::take(&mut self.last_claim_announced);
        self.outs
            .retain(|(_, at)| now.duration_since(*at) <= LATE_WINDOW);
        let local = credited.is_none()
            && match self
                .outs
                .iter()
                .position(|(k, _)| *k == kind || *k == Kind::Unknown)
            {
                Some(i) => {
                    self.outs.remove(i);
                    true
                }
                None => false,
            };
        self.recent.push(Recent {
            item_id: item_id.to_owned(),
            kind,
            at: now,
            credited: credited.map(str::to_owned),
            awaits_flow,
            local,
        });
        if self.recent.len() > MAX_PENDING {
            self.recent.remove(0);
        }
    }

    /// A clip from `from`: credits a recent history item when there is one, else waits for it
    /// (on screen when `early`). Returns true when the view or the credits changed.
    fn arrival(
        &mut self,
        event: &Value,
        from: String,
        early: bool,
        announce: bool,
        now: Instant,
    ) -> bool {
        let mime = text(event, "mime");
        let kind = Kind::of(mime.as_deref());
        let fits = |k: Kind| k == kind || kind == Kind::Unknown;
        self.recent
            .retain(|r| now.duration_since(r.at) <= LATE_WINDOW);
        if !announce {
            // An image already announced: this is its flow, not a second image.
            if let Some(p) = self
                .pending
                .iter_mut()
                .find(|p| p.announced && p.source.device_id == from && fits(p.kind))
            {
                p.announced = false;
                return false;
            }
            // The confirmation of an item credited from its announce.
            if let Some(i) = self.recent.iter().position(|r| {
                r.awaits_flow && fits(r.kind) && r.credited.as_deref() == Some(from.as_str())
            }) {
                self.recent.remove(i);
                return false;
            }
            // The newest: a confirmation follows its own clip within moments.
            if let Some(i) = self
                .recent
                .iter()
                .rposition(|r| fits(r.kind) && r.credited.is_none() && !r.local)
            {
                let r = self.recent.remove(i);
                self.credits.push((r.item_id, self.source(&from)));
                return true;
            }
        }
        self.next_id += 1;
        let shown = early && kind == Kind::Image;
        let key = self.open_key(None);
        self.pending.push(Pending {
            id: self.next_id,
            source: self.source(&from),
            kind,
            mime,
            bytes: event.get("bytes").and_then(Value::as_u64).unwrap_or(0),
            state: State::Arriving,
            started: now,
            failed_at: None,
            shown,
            announced: announce,
            cs_id: None,
            cs_state: None,
            reason: None,
            key,
            arrived_at: None,
        });
        if self.pending.len() > MAX_PENDING {
            self.pending.remove(0);
        }
        shown
    }

    /// One clipsync `incoming` entry (an event, or a line of the snapshot's `incoming` list).
    /// Returns true when the view changed.
    fn incoming_entry(&mut self, entry: &Value, now: Instant) -> bool {
        let Some(cs_id) = text(entry, "id") else {
            return false;
        };
        let Some(from) = entry.get("from").and_then(|f| text(f, "id")) else {
            return false;
        };
        let source = self.source_of(&entry["from"]);
        let state = text(entry, "state").unwrap_or_default();
        let mime = text(entry, "mime");
        let kind = match entry.get("kind").and_then(Value::as_str) {
            Some("image") => Kind::Image,
            Some("text") => Kind::Text,
            _ => Kind::of(mime.as_deref()),
        };
        // Until clipsync has the image (`writing`) only its size on the wire is known: base64
        // and encryption make that about 16/9 of the image, so the tile shows it as about 9/16.
        let bytes = entry
            .get("size")
            .and_then(Value::as_u64)
            .or_else(|| {
                entry
                    .get("wire_bytes")
                    .and_then(Value::as_u64)
                    .map(|w| w * 9 / 16)
            })
            .unwrap_or(0);
        let order = entry
            .get("order")
            .and_then(Value::as_array)
            .and_then(|a| Some((a.first()?.as_u64()?, a.get(1)?.as_u64()?, from.clone())));
        let index = self
            .pending
            .iter()
            .position(|p| p.cs_id.as_deref() == Some(cs_id.as_str()));
        match (state.as_str(), index) {
            ("arrived", Some(i)) => {
                let written = entry
                    .get("written")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if !written {
                    // Already on the clipboard: no new item will come for it.
                    return self.pending.remove(i).shown;
                }
                let p = &mut self.pending[i];
                let changed = p.state == State::Failed;
                p.state = State::Arriving;
                p.failed_at = None;
                p.reason = None;
                p.arrived_at = Some(now);
                p.cs_state = Some(state);
                changed && p.shown
            }
            // Arrived with no tile (a short text): the confirmed `flow in` credits it as before.
            ("arrived", None) => false,
            ("failed" | "timed_out", Some(i)) => {
                let reason = text(entry, "reason").unwrap_or_else(|| state.clone());
                let p = &mut self.pending[i];
                p.cs_state = Some(state);
                p.reason = Some(reason);
                p.arrived_at = None;
                if p.state == State::Failed {
                    return false;
                }
                p.state = State::Failed;
                p.failed_at = Some(now);
                p.shown
            }
            ("failed" | "timed_out", None) => false,
            // sending, forwarding, writing (or a newer in-progress state): on its way.
            (_, Some(i)) => {
                let p = &mut self.pending[i];
                // The tile shows the phase, so a new phase is a change (sending, forwarding).
                let mut changed = p.cs_state.as_deref() != Some(state.as_str());
                p.cs_state = Some(state);
                // The image's own size once clipsync knows it (`writing`), not the wire size.
                if let Some(size) = entry.get("size").and_then(Value::as_u64) {
                    changed = p.bytes != size;
                    p.bytes = size;
                }
                if mime.is_some() {
                    p.mime = mime;
                    p.kind = kind;
                }
                if p.state == State::Failed {
                    // A timed-out clip showed up after all (a resend, a new hub): same tile.
                    p.state = State::Arriving;
                    p.failed_at = None;
                    p.reason = None;
                    return p.shown;
                }
                changed && p.shown
            }
            (_, None) => {
                self.next_id += 1;
                let shown = kind == Kind::Image;
                let key = self.open_key(order);
                let failed = matches!(state.as_str(), "failed" | "timed_out");
                self.pending.push(Pending {
                    id: self.next_id,
                    source,
                    kind,
                    mime,
                    bytes,
                    state: State::Arriving,
                    started: now,
                    failed_at: None,
                    shown,
                    // Its confirmed `flow in` follows; it is not a second clip.
                    announced: true,
                    cs_id: Some(cs_id),
                    reason: failed.then(|| text(entry, "reason").unwrap_or_else(|| state.clone())),
                    cs_state: Some(state),
                    key,
                    arrived_at: None,
                });
                if self.pending.len() > MAX_PENDING {
                    self.pending.remove(0);
                }
                shown
            }
        }
    }

    /// The snapshot's `incoming` list: tiles that clipsync no longer lists are gone (or, when
    /// clipsync restarted, did not arrive), and the listed ones are brought up to date.
    fn incoming_snapshot(&mut self, event: &Value, now: Instant) -> bool {
        let session = text(event, "session");
        let restarted = session.is_some() && self.session.is_some() && session != self.session;
        self.session = session;
        let listed: Vec<&Value> = event
            .get("incoming")
            .and_then(Value::as_array)
            .map(|l| l.iter().collect())
            .unwrap_or_default();
        let ids: Vec<String> = listed.iter().filter_map(|e| text(e, "id")).collect();
        let mut changed = false;
        let mut kept = Vec::with_capacity(self.pending.len());
        for mut p in std::mem::take(&mut self.pending) {
            let gone =
                p.state == State::Arriving && p.cs_id.as_ref().is_some_and(|id| !ids.contains(id));
            if gone && restarted {
                p.state = State::Failed;
                p.failed_at = Some(now);
                p.reason = Some("clipsync_restarted".into());
                changed |= p.shown;
            } else if gone {
                changed |= p.shown;
                continue;
            }
            kept.push(p);
        }
        self.pending = kept;
        for entry in listed {
            changed |= self.incoming_entry(entry, now);
        }
        changed
    }

    /// Whether the connection to clipsync's status feed is up.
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
            self.lost_at = Some(Instant::now());
        } else {
            self.lost_at = None;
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
                        send: d.get("send").and_then(Value::as_bool).unwrap_or(true),
                        id,
                    },
                ))
            })
            .collect();
    }

    /// The sender of an `incoming` entry: the device as the roster has it, else what the entry
    /// says (`from.name`, `kind`, `color`), else its id.
    fn source_of(&self, from: &Value) -> ItemSource {
        let id = text(from, "id").unwrap_or_default();
        if self.devices.contains_key(&id) {
            return self.source(&id);
        }
        ItemSource {
            name: text(from, "name").unwrap_or_else(|| id.clone()),
            kind: text(from, "kind").unwrap_or_else(|| "other".into()),
            color: from
                .get("color")
                .and_then(Value::as_u64)
                .map(|c| c.min(255) as u8),
            device_id: id,
        }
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
                self.incoming_snapshot(&event, now);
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
                // With `clip` the device confirmed it: the clip has landed already.
                let early = event.get("clip").is_none();
                self.arrival(&event, from, early, false, now)
            }
            Some("flow") if event.get("dir").and_then(Value::as_str) == Some("out") => {
                // A copy made here went out: its history item is not from another device.
                let kind = Kind::of(text(&event, "mime").as_deref());
                let fits = |k: Kind| k == kind || kind == Kind::Unknown;
                self.recent
                    .retain(|r| now.duration_since(r.at) <= LATE_WINDOW);
                match self
                    .recent
                    .iter_mut()
                    .rev()
                    .find(|r| fits(r.kind) && r.credited.is_none() && !r.local)
                {
                    Some(r) => r.local = true,
                    None => {
                        self.outs.push((kind, now));
                        if self.outs.len() > MAX_PENDING {
                            self.outs.remove(0);
                        }
                    }
                }
                false
            }
            Some("incoming") if event.get("from").is_some_and(Value::is_object) => {
                self.incoming_entry(&event, now)
            }
            Some("incoming") => {
                let Some(from) = text(&event, "from") else {
                    return false;
                };
                self.arrival(&event, from, true, true, now)
            }
            _ => false,
        }
    }

    /// A new history item of `kind` appeared: the oldest arrival it can be, if any, is taken
    /// off the list and its device returned. Text only matches within [`TEXT_WINDOW`]; an
    /// image matches until its failure is dropped.
    pub fn claim(&mut self, kind: Kind, now: Instant) -> Option<ItemSource> {
        self.claim_tile(kind, now).map(|c| c.source)
    }

    /// [`Feed::claim`], with the tile the item replaces when one was on screen.
    pub fn claim_tile(&mut self, kind: Kind, now: Instant) -> Option<Claimed> {
        let fits = |p: &Pending| p.kind == kind || p.kind == Kind::Unknown;
        // First a tile clipsync says is on the clipboard now (the newest), then one it is
        // writing (the clipboard can change a moment before the feed says so).
        let arrived = self
            .pending
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                fits(p)
                    && p.arrived_at
                        .is_some_and(|at| now.duration_since(at) <= ARRIVED_WINDOW)
            })
            .max_by_key(|(_, p)| p.arrived_at)
            .map(|(i, _)| i);
        let writing = || {
            self.pending.iter().position(|p| {
                fits(p) && p.state == State::Arriving && p.cs_state.as_deref() == Some("writing")
            })
        };
        let index = arrived.or_else(writing).or_else(|| {
            self.pending.iter().position(|p| {
                // A tile clipsync drives is only taken once it says the clip is here.
                let fresh = match kind {
                    Kind::Image => true,
                    _ => now.duration_since(p.started) <= TEXT_WINDOW,
                };
                p.cs_id.is_none() && fits(p) && fresh
            })
        })?;
        let pending = self.pending.remove(index);
        self.last_claim_announced = pending.announced;
        Some(Claimed {
            slot: pending.shown.then_some(pending.key),
            source: pending.source,
        })
    }

    /// Ages the arrivals: an image past its deadline fails, a failure past [`FAILED_KEEP`] and
    /// any text or unknown arrival past [`TEXT_WINDOW`] (or the image deadline) is dropped.
    /// Returns true when the view changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        let lost_long = self
            .lost_at
            .is_some_and(|at| now.saturating_duration_since(at) >= RECONNECT_GRACE);
        for p in &mut self.pending {
            if p.cs_id.is_some() {
                // clipsync's own timers decide; only a feed gone too long fails its tiles.
                if lost_long && p.state == State::Arriving {
                    p.state = State::Failed;
                    p.failed_at = Some(now);
                    p.reason = Some("clipsync_gone".into());
                    changed |= p.shown;
                }
                continue;
            }
            if p.shown
                && p.kind == Kind::Image
                && p.state == State::Arriving
                && now.duration_since(p.started) >= p.deadline()
            {
                p.state = State::Failed;
                p.failed_at = Some(now);
                p.reason = Some("timeout".into());
                changed = true;
            }
        }
        let shown_before = self.pending.iter().filter(|p| p.shown).count();
        self.pending.retain(|p| match (p.shown, p.failed_at) {
            // On the clipboard per clipsync but never seen here: not ours to show any more.
            _ if p
                .arrived_at
                .is_some_and(|at| now.duration_since(at) > LATE_WINDOW) =>
            {
                false
            }
            (true, Some(at)) => now.duration_since(at) < FAILED_KEEP,
            (true, None) => true,
            // Hidden: only waits for the watcher to see the item.
            (false, _) => now.duration_since(p.started) <= TEXT_WINDOW,
        });
        let shown_after = self.pending.iter().filter(|p| p.shown).count();
        changed || shown_after != shown_before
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
        let was_enabled = enabled();
        // A link or unlink ends any wait at once (within a second), not after the back-off.
        let woken = || stop() || enabled() != was_enabled;
        if !was_enabled {
            failures = 0;
            // Unlinked or switched off: nothing of clipsync shows, not even failed tiles.
            let cleared = {
                let mut f = feed.lock();
                f.clear().then(|| f.take_view())
            };
            if let Some(view) = cleared {
                update(view);
            }
        }
        let path = if enabled() { socket() } else { None };
        let stream = path.as_deref().and_then(|p| UnixStream::connect(p).ok());
        let Some(stream) = stream else {
            let gone = {
                let mut f = feed.lock();
                f.set_available(false).then(|| f.take_view())
            };
            if let Some(view) = gone {
                update(view);
            }
            if was_enabled {
                failures = failures.saturating_add(1);
            }
            idle(
                feed,
                &update,
                &woken,
                backoff(failures).max(Duration::from_secs(1)),
            );
            continue;
        };
        let read_ok = read_stream(stream, &enabled, feed, &update);
        if read_ok {
            eprintln!("[clipsync] feed closed; trying again");
        }
        let gone = {
            let mut f = feed.lock();
            f.set_available(false).then(|| f.take_view())
        };
        if let Some(view) = gone {
            update(view);
        }
        // A stream that ended at once (an old daemon without `subscribe`, too many
        // subscribers) counts as a failure; one that ran for a while starts over quickly.
        failures = if read_ok {
            1
        } else {
            failures.saturating_add(1)
        };
        idle(feed, &update, &woken, backoff(failures));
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
        let view = {
            let mut f = feed.lock();
            f.tick(Instant::now()).then(|| f.take_view())
        };
        if let Some(view) = view {
            update(view);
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
                let text = String::from_utf8_lossy(&line).into_owned();
                line.clear();
                if !got_snapshot {
                    // The first line is the snapshot, or `<code> <message>` when refused.
                    if !text.trim_start().starts_with('{') {
                        eprintln!("[clipsync] feed refused: {:.80}", text.trim());
                        return false;
                    }
                    got_snapshot = true;
                    feed.lock().set_available(true);
                    eprintln!("[clipsync] feed connected");
                }
                // `update` runs with the lock released: the app locks its history in it.
                let view = {
                    let mut f = feed.lock();
                    let changed = f.apply(&text, Instant::now());
                    let ticked = f.tick(Instant::now());
                    (changed || ticked).then(|| f.take_view())
                };
                if let Some(view) = view {
                    update(view);
                }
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
                let view = {
                    let mut f = feed.lock();
                    f.tick(Instant::now()).then(|| f.take_view())
                };
                if let Some(view) = view {
                    update(view);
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
        assert!(pixel.send, "\"send\": true in the snapshot");
        let laptop = view.devices.iter().find(|d| d.id == "laptop-1").unwrap();
        assert!(laptop.send, "no \"send\" key: true");
    }

    #[test]
    fn a_device_the_send_rules_block_is_marked() {
        let mut feed = Feed::default();
        feed.set_available(true);
        let blocked = SNAPSHOT.replacen(r#""send":true"#, r#""send":false"#, 1);
        assert!(feed.apply(&blocked, Instant::now()));
        let view = feed.view();
        let pixel = view.devices.iter().find(|d| d.id == "phone-1").unwrap();
        assert!(!pixel.send);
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

    fn acked(mime: &str) -> String {
        format!(
            r#"{{"event":"flow","v":1,"dir":"in","from":"phone-1","mime":{mime},"bytes":9,"time":2,"clip":[2,1,"phone-1"]}}"#
        )
    }

    #[test]
    fn a_confirmed_flow_after_the_item_credits_it_and_shows_nothing() {
        let (mut feed, now) = fed();
        assert!(feed.claim(Kind::Image, now).is_none());
        feed.note_item("item-7", Kind::Image, None, now);
        assert!(feed.apply(&acked(r#""image/png""#), now + Duration::from_millis(300)));
        let view = feed.take_view();
        assert!(
            view.pending.is_empty(),
            "no placeholder for a clip that landed"
        );
        assert_eq!(view.credits.len(), 1);
        assert_eq!(view.credits[0].0, "item-7");
        assert_eq!(view.credits[0].1.name, "Pixel");
        assert!(
            feed.take_view().credits.is_empty(),
            "credits are handed out once"
        );
    }

    #[test]
    fn a_confirmed_flow_before_the_item_is_claimed_but_never_fails() {
        let (mut feed, now) = fed();
        assert!(
            !feed.apply(&acked(r#""image/png""#), now),
            "nothing on screen"
        );
        assert!(feed.view().pending.is_empty());
        assert_eq!(
            feed.claim(Kind::Image, now + Duration::from_millis(400))
                .map(|s| s.device_id),
            Some("phone-1".into())
        );
        // Unclaimed, it just goes away: no false "did not arrive".
        feed.apply(&acked(r#""image/png""#), now);
        assert!(!feed.tick(now + IMAGE_TIMEOUT_MAX));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn a_confirmed_flow_credits_the_newest_item_not_a_local_copy_before_it() {
        let (mut feed, now) = fed();
        feed.note_item("local", Kind::Text, None, now);
        feed.note_item("from-phone", Kind::Text, None, now + Duration::from_secs(2));
        feed.apply(&acked(r#""text/plain""#), now + Duration::from_millis(2300));
        let credits = feed.take_view().credits;
        assert_eq!(credits.len(), 1);
        assert_eq!(credits[0].0, "from-phone");
    }

    #[test]
    fn a_confirmed_flow_is_not_credited_to_an_old_item() {
        let (mut feed, now) = fed();
        feed.note_item("old", Kind::Text, None, now);
        feed.apply(
            &acked(r#""text/plain""#),
            now + LATE_WINDOW + Duration::from_millis(1),
        );
        assert!(feed.take_view().credits.is_empty());
    }

    fn sent_out(mime: &str) -> String {
        format!(
            r#"{{"event":"flow","v":1,"dir":"out","to":["phone-1"],"mime":{mime},"bytes":9,"time":2,"clip":[2,0,"laptop-1"]}}"#
        )
    }

    #[test]
    fn a_local_copy_is_never_credited_whichever_comes_first() {
        // Found in the live check: an incoming text announced before the watcher saw it was
        // credited to the local copy made a second before.
        for out_first in [true, false] {
            let (mut feed, now) = fed();
            if out_first {
                feed.apply(&sent_out(r#""text/plain""#), now);
                feed.note_item("local", Kind::Text, None, now);
            } else {
                feed.note_item("local", Kind::Text, None, now);
                feed.apply(&sent_out(r#""text/plain""#), now);
            }
            let later = now + Duration::from_millis(600);
            feed.apply(&acked(r#""text/plain""#), later);
            assert!(
                feed.take_view().credits.is_empty(),
                "out first: {out_first}"
            );
            assert!(
                feed.claim(Kind::Text, later).is_some(),
                "waits for the real item"
            );
        }
    }

    #[test]
    fn two_confirmed_texts_in_a_row_are_both_credited() {
        // Found in the live check: the second flow was taken for the first one's echo.
        let (mut feed, now) = fed();
        feed.apply(&acked(r#""text/plain""#), now);
        let first = feed.claim(Kind::Text, now).unwrap();
        feed.note_item("one", Kind::Text, Some(&first.device_id), now);
        let later = now + Duration::from_millis(1500);
        feed.apply(&acked(r#""text/plain""#), later);
        assert!(
            feed.claim(Kind::Text, later).is_some(),
            "the second text is credited too"
        );
    }

    #[test]
    fn an_announce_shows_a_placeholder_and_its_flow_is_not_a_second_one() {
        let (mut feed, now) = fed();
        let announce =
            r#"{"event":"incoming","v":1,"from":"phone-1","mime":"image/png","bytes":3000000}"#;
        assert!(feed.apply(announce, now));
        assert_eq!(feed.view().pending.len(), 1);
        assert!(!feed.apply(&flow(r#""image/png""#, 3000000), now));
        assert_eq!(feed.view().pending.len(), 1);
        let source = feed.claim(Kind::Image, now).unwrap();
        feed.note_item("item-2", Kind::Image, Some(&source.device_id), now);
        assert!(!feed.apply(&acked(r#""image/png""#), now));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn backoff_grows_and_stops_growing() {
        assert!(backoff(1) < backoff(2) && backoff(2) < backoff(3));
        assert_eq!(backoff(4), backoff(40));
    }

    // -- clipsync's `incoming` entries (feature `incoming` 1) ---------------------------------

    fn entry(id_ms: u64, state: &str, extra: &str) -> String {
        format!(
            r#"{{"event":"incoming","v":1,"session":"s1","id":"{id_ms}.0.phone-1","from":{{"id":"phone-1","name":"Pixel","kind":"phone","color":2}},"order":[{id_ms},0],"kind":"image","mime":"image/png","wire_bytes":8000000,"size":null,"state":"{state}","progress":null,"started":1,"updated":1,"deadline":null,"reason":null,"late":false{extra}}}"#
        )
    }

    #[test]
    fn an_incoming_entry_shows_a_tile_at_once_and_the_image_takes_its_place() {
        let (mut feed, now) = fed();
        assert!(feed.apply(&entry(100, "sending", ""), now));
        let view = feed.view();
        assert_eq!(view.pending.len(), 1);
        assert_eq!(view.pending[0].source.name, "Pixel");
        assert_eq!(
            view.pending[0].bytes, 4_500_000,
            "about 9/16 of the wire size"
        );
        // Still arriving: a clipboard image now is not this one (a local copy).
        assert!(feed.claim(Kind::Image, now).is_none());
        feed.apply(&entry(100, "forwarding", ""), now);
        let writing = entry(100, "writing", "").replace(r#""size":null"#, r#""size":4400000"#);
        assert!(
            feed.apply(&writing, now),
            "the real size replaces the estimate"
        );
        assert_eq!(feed.view().pending[0].bytes, 4_400_000);
        feed.apply(
            &entry(100, "arrived", r#","on_clipboard":true,"written":true"#),
            now,
        );
        assert_eq!(
            feed.view().pending.len(),
            1,
            "the tile stays until the item is seen"
        );
        let source = feed
            .claim(Kind::Image, now + Duration::from_millis(600))
            .unwrap();
        assert_eq!(source.device_id, "phone-1");
        assert!(feed.view().pending.is_empty());
        // Its confirmed `flow in` comes later and opens nothing.
        feed.note_item("item-1", Kind::Image, Some("phone-1"), now);
        let confirmed = r#"{"event":"flow","v":1,"dir":"in","from":"phone-1","mime":"image/png","bytes":9,"time":2,"clip":[100,0,"phone-1"]}"#;
        assert!(!feed.apply(confirmed, now));
        assert!(feed.view().pending.is_empty() && feed.take_view().credits.is_empty());
    }

    #[test]
    fn a_new_phase_on_a_shown_tile_tells_the_popup() {
        let (mut feed, now) = fed();
        assert!(feed.apply(&entry(100, "sending", ""), now));
        assert!(
            feed.apply(&entry(100, "forwarding", ""), now),
            "sending to forwarding shows on the tile (Win11Clip B75)"
        );
        assert!(
            !feed.apply(&entry(100, "forwarding", ""), now),
            "the same phase again changes nothing"
        );
        assert_eq!(feed.view().pending[0].cs_state.as_deref(), Some("forwarding"));
    }

    #[test]
    fn incoming_tiles_keep_the_senders_order_and_the_right_one_is_replaced() {
        let (mut feed, now) = fed();
        for ms in [100, 400, 700] {
            feed.apply(&entry(ms, "sending", ""), now);
        }
        // The second finishes first.
        feed.apply(&entry(400, "arrived", r#","written":true"#), now);
        let ids: Vec<u64> = feed.view().pending.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        feed.claim(Kind::Image, now).unwrap();
        let ids: Vec<u64> = feed.view().pending.iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            vec![1, 3],
            "the second tile was replaced, the others stayed"
        );
    }

    #[test]
    fn a_failed_or_timed_out_entry_fails_its_tile_and_a_late_one_revives_it() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "sending", ""), now);
        assert!(feed.apply(&entry(100, "timed_out", r#","reason":"no_frame""#), now));
        assert_eq!(feed.view().pending[0].state, State::Failed);
        // Our own timer does not touch it.
        assert!(!feed.tick(now + Duration::from_secs(30)));
        assert!(feed.apply(&entry(100, "forwarding", ""), now));
        assert_eq!(feed.view().pending[0].state, State::Arriving);
        feed.apply(&entry(200, "sending", ""), now);
        assert!(feed.apply(&entry(200, "failed", r#","reason":"superseded""#), now));
        assert_eq!(feed.view().pending[1].state, State::Failed);
    }

    #[test]
    fn arrived_without_a_write_just_removes_the_tile() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "forwarding", ""), now);
        assert!(feed.apply(&entry(100, "arrived", r#","written":false"#), now));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn an_arrived_tile_that_is_never_seen_goes_after_a_while() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "writing", ""), now);
        feed.apply(&entry(100, "arrived", r#","written":true"#), now);
        assert!(feed.tick(now + LATE_WINDOW + Duration::from_millis(1)));
        assert!(feed.view().pending.is_empty());
    }

    #[test]
    fn the_snapshot_lists_entries_and_a_new_session_fails_the_missing_ones() {
        let (mut feed, now) = fed();
        let snapshot = |session: &str, list: &str| {
            SNAPSHOT.replacen(
                r#""rules""#,
                &format!(r#""features":{{"incoming":1}},"session":"{session}","incoming":[{list}],"rules""#),
                1,
            )
        };
        let listed = entry(100, "forwarding", "").replacen(r#""event":"incoming","#, "", 1);
        feed.apply(&snapshot("s1", &listed), now);
        assert_eq!(
            feed.view().pending.len(),
            1,
            "a reader that connects mid-transfer sees it"
        );
        feed.apply(&entry(200, "sending", ""), now);
        // Reconnect, same session, only the first still listed: the second is gone.
        feed.apply(&snapshot("s1", &listed), now);
        assert_eq!(feed.view().pending.len(), 1);
        // clipsync restarted: what it no longer lists did not arrive.
        feed.apply(&snapshot("s2", ""), now);
        assert_eq!(feed.view().pending[0].state, State::Failed);
    }

    #[test]
    fn tiles_driven_by_clipsync_fail_only_after_the_feed_is_gone_a_while() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "sending", ""), now);
        feed.set_available(false);
        let later = Instant::now() + RECONNECT_GRACE + Duration::from_millis(10);
        assert!(feed.tick(later));
        assert_eq!(feed.view().pending[0].state, State::Failed);
    }

    #[test]
    fn a_claimed_tile_gives_its_slot_and_a_text_credit_has_none() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "sending", ""), now);
        feed.apply(&entry(100, "arrived", r#","written":true"#), now);
        let claimed = feed.claim_tile(Kind::Image, now).unwrap();
        let slot = claimed.slot.expect("the tile was on screen");
        assert_eq!(slot.order, Some((100, 0, "phone-1".into())));
        // A text clipsync announces gets no tile, so no slot: it goes on top as before.
        feed.apply(&flow(r#""text/plain""#, 10), now);
        assert_eq!(feed.claim_tile(Kind::Text, now).unwrap().slot, None);
    }

    #[test]
    fn failures_carry_their_reason_and_a_late_arrival_clears_it() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "sending", ""), now);
        // `entry` has "reason":null already; the later key wins when serde_json reads it.
        feed.apply(&entry(100, "failed", r#","reason":"write_failed""#), now);
        let p = &feed.view().pending[0];
        assert_eq!(p.state, State::Failed);
        assert_eq!(p.reason.as_deref(), Some("write_failed"));
        feed.apply(&entry(200, "sending", ""), now);
        feed.apply(&entry(200, "timed_out", r#","reason":"no_frame""#), now);
        feed.apply(&entry(200, "forwarding", r#","late":true"#), now);
        let p = feed
            .view()
            .pending
            .into_iter()
            .find(|p| p.key.order.as_ref().unwrap().0 == 200)
            .unwrap();
        assert_eq!((p.state, p.reason), (State::Arriving, None));
    }

    #[test]
    fn a_restart_fails_the_tile_then_the_same_id_revives_it_in_the_same_place() {
        let (mut feed, now) = fed();
        let snapshot = |session: &str, list: &str| {
            SNAPSHOT.replacen(
                r#""rules""#,
                &format!(r#""features":{{"incoming":1}},"session":"{session}","incoming":[{list}],"rules""#),
                1,
            )
        };
        feed.apply(&snapshot("s1", ""), now);
        feed.apply(&entry(100, "sending", ""), now);
        let before = feed.view().pending[0].clone();
        feed.apply(&snapshot("s2", ""), now);
        let failed = &feed.view().pending[0];
        assert_eq!(failed.reason.as_deref(), Some("clipsync_restarted"));
        feed.apply(&entry(100, "forwarding", ""), now);
        let revived = &feed.view().pending[0];
        assert_eq!((revived.id, &revived.key), (before.id, &before.key));
        assert_eq!(revived.state, State::Arriving);
    }

    #[test]
    fn two_senders_interleave_by_when_each_copied() {
        let (mut feed, now) = fed();
        let tablet = |ms: u64| {
            entry(ms, "sending", "")
                .replace("phone-1", "tablet-1")
                .replace(r#""name":"Pixel""#, r#""name":"Tablet""#)
        };
        feed.apply(&tablet(300), now);
        feed.apply(&entry(200, "sending", ""), now);
        feed.apply(&tablet(100), now);
        let order: Vec<(u64, String)> = feed
            .view()
            .pending
            .iter()
            .map(|p| {
                let o = p.key.order.clone().unwrap();
                (o.0, p.source.name.clone())
            })
            .collect();
        assert_eq!(
            order,
            vec![
                (100, "Tablet".into()),
                (200, "Pixel".into()),
                (300, "Tablet".into())
            ]
        );
    }

    #[test]
    fn clear_forgets_tiles_and_devices() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "sending", ""), now);
        assert!(feed.clear());
        let view = feed.view();
        assert!(!view.available && view.pending.is_empty() && view.devices.is_empty());
        assert!(!feed.clear(), "nothing left to clear");
        // A tile opened later still gets a later key.
        feed.set_available(true);
        feed.apply(&entry(50, "sending", ""), now);
        assert!(feed.view().pending[0].key.opened_ms > 0);
    }

    #[test]
    fn the_popup_gets_the_phase_the_reason_and_the_key() {
        let (mut feed, now) = fed();
        feed.apply(&entry(100, "forwarding", ""), now);
        let json = serde_json::to_value(feed.view()).unwrap();
        let tile = &json["pending"][0];
        assert_eq!(tile["phase"], "forwarding");
        assert_eq!(tile["reason"], Value::Null);
        assert_eq!(tile["key"]["order"], serde_json::json!([100, 0, "phone-1"]));
        assert!(tile["key"]["opened_ms"].as_i64().unwrap() > 0);
    }
}
