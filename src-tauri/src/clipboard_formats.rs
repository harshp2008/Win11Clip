//! Which formats the clipboard's owner offers (X11 `TARGETS`), asked before reading.
//!
//! Some programs (`xclip`, and the screenshot scripts built on it) answer a request for any
//! format with the data they hold. Asking such an owner of a large picture for text started a
//! transfer in pieces that was dropped half way; the owner then answered nobody, so the picture
//! neither entered the history nor pasted anywhere (Win11Clip B60). So the app reads only what
//! is offered.
//!
//! The same connection counts changes of the clipboard's owner (XFixes), so the history watcher
//! reads a picture once per copy instead of taking it through the X server twice a second.

use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

/// The longest wait for the owner's list.
const TIMEOUT: Duration = Duration::from_millis(300);

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        W11C_TARGETS,
        UTF8_STRING,
        TEXT,
        PLAIN: b"text/plain",
        PLAIN_UTF8: b"text/plain;charset=utf-8",
        PLAIN_UTF8_UPPER: b"text/plain;charset=UTF-8",
        PNG: b"image/png",
        URI_LIST: b"text/uri-list",
    }
}

/// What can be read from the clipboard.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Formats {
    pub text: bool,
    /// A PNG, the picture format the app reads.
    pub image: bool,
    /// A list of copied files.
    pub files: bool,
}

struct Reader {
    conn: RustConnection,
    window: Window,
    atoms: Atoms,
    /// Whether the server tells this connection about new owners.
    watching: bool,
}

/// Goes up with every new owner, and with every new connection (which may have missed some).
static CHANGES: AtomicU64 = AtomicU64::new(1);

static READER: Mutex<Option<Reader>> = Mutex::new(None);

impl Reader {
    fn connect() -> Option<Self> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let window = conn.generate_id().ok()?;
        conn.create_window(
            0,
            window,
            conn.setup().roots[screen].root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )
        .ok()?;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        let watching = conn
            .xfixes_query_version(5, 0)
            .ok()
            .and_then(|version| version.reply().ok())
            .is_some()
            && conn
                .xfixes_select_selection_input(
                    window,
                    atoms.CLIPBOARD,
                    SelectionEventMask::SET_SELECTION_OWNER
                        | SelectionEventMask::SELECTION_WINDOW_DESTROY
                        | SelectionEventMask::SELECTION_CLIENT_CLOSE,
                )
                .ok()
                .is_some_and(|request| request.check().is_ok());
        CHANGES.fetch_add(1, Ordering::Relaxed);
        Some(Self {
            conn,
            window,
            atoms,
            watching,
        })
    }

    /// The next event, counting owner changes on the way.
    fn next_event(&self) -> Option<Option<Event>> {
        let event = self.conn.poll_for_event().ok()?;
        if matches!(event, Some(Event::XfixesSelectionNotify(_))) {
            CHANGES.fetch_add(1, Ordering::Relaxed);
        }
        Some(event)
    }

    /// The owner's target atoms, `Some(empty)` without an owner, `None` when it does not say.
    fn targets(&self) -> Option<Vec<Atom>> {
        let owner = self
            .conn
            .get_selection_owner(self.atoms.CLIPBOARD)
            .ok()?
            .reply()
            .ok()?
            .owner;
        if owner == x11rb::NONE {
            return Some(Vec::new());
        }
        self.conn
            .convert_selection(
                self.window,
                self.atoms.CLIPBOARD,
                self.atoms.TARGETS,
                self.atoms.W11C_TARGETS,
                x11rb::CURRENT_TIME,
            )
            .ok()?;
        self.conn.flush().ok()?;
        let end = Instant::now() + TIMEOUT;
        loop {
            while let Some(event) = self.next_event()? {
                if let Event::SelectionNotify(event) = event {
                    if event.property == x11rb::NONE {
                        return None;
                    }
                    let reply = self
                        .conn
                        .get_property(true, self.window, event.property, AtomEnum::ANY, 0, 1024)
                        .ok()?
                        .reply()
                        .ok()?;
                    return Some(reply.value32()?.collect());
                }
            }
            let left = end.checked_duration_since(Instant::now())?;
            let mut fd = libc::pollfd {
                fd: self.conn.stream().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one valid pollfd, for the length of the call.
            unsafe { libc::poll(&mut fd, 1, left.as_millis() as libc::c_int + 1) };
        }
    }

    fn formats(&self) -> Option<Formats> {
        let targets = self.targets()?;
        let has = |atom: Atom| targets.contains(&atom);
        let a = &self.atoms;
        Some(Formats {
            text: [
                a.UTF8_STRING,
                a.TEXT,
                Atom::from(AtomEnum::STRING),
                a.PLAIN,
                a.PLAIN_UTF8,
                a.PLAIN_UTF8_UPPER,
            ]
            .into_iter()
            .any(has),
            image: has(a.PNG),
            files: has(a.URI_LIST),
        })
    }
}

/// Runs `ask` on the shared connection, made on first use. A connection that did not answer is
/// dropped: a late answer must not be taken for the next one.
fn with_reader<T>(ask: impl FnOnce(&Reader) -> Option<T>) -> Option<T> {
    if crate::clipboard_image::data_control() {
        return None;
    }
    let mut reader = READER.lock().unwrap_or_else(|e| e.into_inner());
    if reader.is_none() {
        *reader = Reader::connect();
    }
    let answer = ask(reader.as_ref()?);
    if answer.is_none() {
        *reader = None;
    }
    answer
}

/// A number that stays the same while the clipboard has the same owner with the same content:
/// every copy sets the owner again. `None` when that cannot be told.
pub fn change_count() -> Option<u64> {
    with_reader(|reader| {
        while reader.next_event()?.is_some() {}
        Some(reader.watching.then(|| CHANGES.load(Ordering::Relaxed)))
    })?
}

/// What the clipboard offers now. `None` when that cannot be told: on a data-control compositor
/// (arboard asks for offered types only there), without an X server, or when the owner does not
/// answer. Then read as usual.
pub fn offered() -> Option<Formats> {
    with_reader(Reader::formats)
}

/// Whether reading this kind is worth asking the owner for (yes when it cannot be told).
pub fn may_have(formats: Option<Formats>, kind: impl FnOnce(Formats) -> bool) -> bool {
    formats.map_or(true, kind)
}
