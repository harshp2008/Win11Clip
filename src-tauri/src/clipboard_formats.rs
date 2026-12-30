//! Which formats the clipboard's owner offers (X11 `TARGETS`), asked before reading.
//!
//! Some programs (`xclip`, and the screenshot scripts built on it) answer a request for any
//! format with the data they hold. Asking such an owner of a large picture for text started a
//! transfer in pieces that was dropped half way; the owner then answered nobody, so the picture
//! neither entered the history nor pasted anywhere (Win11Clip B60). So the app reads only what
//! is offered.

use std::os::fd::AsRawFd;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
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
}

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
        Some(Self {
            conn,
            window,
            atoms,
        })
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
            while let Some(event) = self.conn.poll_for_event().ok()? {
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

/// What the clipboard offers now. `None` when that cannot be told: on a data-control compositor
/// (arboard asks for offered types only there), without an X server, or when the owner does not
/// answer. Then read as usual.
pub fn offered() -> Option<Formats> {
    if crate::clipboard_image::data_control() {
        return None;
    }
    let mut reader = READER.lock().unwrap_or_else(|e| e.into_inner());
    if reader.is_none() {
        *reader = Reader::connect();
    }
    let formats = reader.as_ref()?.formats();
    if formats.is_none() {
        // A late answer must not be taken for the next one.
        *reader = None;
    }
    formats
}

/// Whether reading this kind is worth asking the owner for (yes when it cannot be told).
pub fn may_have(formats: Option<Formats>, kind: impl FnOnce(Formats) -> bool) -> bool {
    formats.map_or(true, kind)
}
