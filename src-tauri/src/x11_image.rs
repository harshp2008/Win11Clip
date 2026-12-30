//! Offers a PNG of any size on the X11 CLIPBOARD, in pieces (ICCCM "INCR").
//!
//! arboard hands the whole picture to the X server in one request, which the server refuses
//! above 16 MiB: nothing arrived, and nothing said so (Win11Clip B23). GNOME has no Wayland
//! data-control protocol, so there too the app writes through X11 (XWayland).
//!
//! Each [`offer`] has its own X connection and thread. The thread owns the selection and answers
//! requests until another program (or a later offer) takes the clipboard, finishes the
//! transfers under way, and ends. A file is read piece by piece, so the picture is not held in
//! memory.

use crate::image_store::Png;
use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask,
    PropMode, Property, SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
    SELECTION_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// One piece of a transfer. Small enough that a piece leaves within a few milliseconds: arboard
/// (the app's own reads, and other programs built on it) gives up when the next one takes more
/// than 10 ms.
pub const CHUNK: usize = 1024 * 1024;
/// A reader that has not asked for its next piece in this long is forgotten.
const STALLED: Duration = Duration::from_secs(30);
/// How long the thread stays after losing the clipboard for transfers under way.
const AFTER_LOSS: Duration = Duration::from_secs(60);
/// How long [`offer`] waits for the thread to take the clipboard.
const TAKE_TIMEOUT: Duration = Duration::from_secs(3);

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        TIMESTAMP,
        INCR,
        PNG: b"image/png",
    }
}

/// The offer that owns the clipboard now: its number and what it offers.
static OWNED: Mutex<Option<(u64, Png)>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

fn owned_slot() -> std::sync::MutexGuard<'static, Option<(u64, Png)>> {
    OWNED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The picture this program offers on the clipboard now, if it still owns it.
pub fn offered() -> Option<Png> {
    owned_slot().as_ref().map(|(_, png)| png.clone())
}

fn release(number: u64) {
    let mut slot = owned_slot();
    if slot.as_ref().is_some_and(|(n, _)| *n == number) {
        *slot = None;
    }
}

/// The bytes offered.
enum Source {
    File(File, usize),
    Bytes(Arc<[u8]>),
}

impl Source {
    fn open(png: &Png) -> Result<Self, String> {
        let source = match png {
            Png::File(path) => {
                // The open file stays readable if the item is deleted while it is offered.
                let file = File::open(path).map_err(|e| format!("cannot open the picture: {e}"))?;
                let len = file
                    .metadata()
                    .map_err(|e| format!("cannot read the picture: {e}"))?
                    .len() as usize;
                Source::File(file, len)
            }
            Png::Bytes(bytes) => Source::Bytes(bytes.clone()),
        };
        if source.len() == 0 {
            return Err("the picture is empty".to_string());
        }
        Ok(source)
    }

    fn len(&self) -> usize {
        match self {
            Source::File(_, len) => *len,
            Source::Bytes(bytes) => bytes.len(),
        }
    }

    /// Up to `max` bytes from `offset` (empty at the end).
    fn piece(&self, offset: usize, max: usize) -> std::io::Result<Vec<u8>> {
        let size = max.min(self.len().saturating_sub(offset));
        match self {
            Source::File(file, _) => {
                let mut buffer = vec![0; size];
                file.read_exact_at(&mut buffer, offset as u64)?;
                Ok(buffer)
            }
            Source::Bytes(bytes) => Ok(bytes[offset..offset + size].to_vec()),
        }
    }
}

/// One reader being fed piece by piece.
struct Transfer {
    offset: usize,
    /// The next piece, read ahead so that it can leave the moment it is asked for.
    next: Vec<u8>,
    last: Instant,
}

/// Puts `png` on the CLIPBOARD selection. Returns once this program owns it, or with why not.
pub fn offer(png: &Png) -> Result<(), String> {
    let source = Source::open(png)?;
    let png = png.clone();
    let (ready, taken) = mpsc::channel();
    let number = NEXT.fetch_add(1, Ordering::SeqCst);
    thread::Builder::new()
        .name("clipboard-image".to_string())
        .spawn(move || match Owner::take(source) {
            Ok(owner) => {
                *owned_slot() = Some((number, png));
                if ready.send(Ok(())).is_ok() {
                    if let Err(e) = owner.serve(number) {
                        eprintln!("[clipboard-image] stopped serving the picture: {e}");
                    }
                }
                release(number);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    taken
        .recv_timeout(TAKE_TIMEOUT)
        .unwrap_or_else(|_| Err("the X server did not answer".to_string()))
}

struct Owner {
    conn: RustConnection,
    window: Window,
    atoms: Atoms,
    /// The server time the clipboard was taken at (the TIMESTAMP target).
    time: u32,
    chunk: usize,
    source: Source,
    transfers: HashMap<(Window, Atom), Transfer>,
}

fn x_error(e: impl std::fmt::Display) -> String {
    format!("X11: {e}")
}

impl Owner {
    /// Connects, makes a hidden window and takes the CLIPBOARD with it.
    fn take(source: Source) -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(x_error)?;
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().map_err(x_error)?;
        conn.create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(x_error)?;
        let atoms = Atoms::new(&conn)
            .map_err(x_error)?
            .reply()
            .map_err(x_error)?;

        // A real server time, as ICCCM asks: from the event of a property write.
        conn.change_property8(
            PropMode::APPEND,
            window,
            atoms.TIMESTAMP,
            AtomEnum::STRING,
            &[],
        )
        .map_err(x_error)?;
        conn.flush().map_err(x_error)?;
        let time = loop {
            if let Event::PropertyNotify(event) = conn.wait_for_event().map_err(x_error)? {
                break event.time;
            }
        };

        conn.set_selection_owner(window, atoms.CLIPBOARD, time)
            .map_err(x_error)?;
        let owner = conn
            .get_selection_owner(atoms.CLIPBOARD)
            .map_err(x_error)?
            .reply()
            .map_err(x_error)?
            .owner;
        if owner != window {
            return Err("another program kept the clipboard".to_string());
        }
        let chunk = CHUNK.min(conn.maximum_request_bytes().saturating_sub(1024));
        if chunk == 0 {
            return Err("the X server takes no data".to_string());
        }
        Ok(Self {
            conn,
            window,
            atoms,
            time,
            chunk,
            source,
            transfers: HashMap::new(),
        })
    }

    fn serve(mut self, number: u64) -> Result<(), String> {
        let mut lost: Option<Instant> = None;
        loop {
            while let Some(event) = self.conn.poll_for_event().map_err(x_error)? {
                match event {
                    Event::SelectionRequest(request) => self.answer(request)?,
                    Event::PropertyNotify(event) if event.state == Property::DELETE => {
                        self.next_piece(event.window, event.atom)?
                    }
                    Event::SelectionClear(event)
                        if event.owner == self.window
                            && event.selection == self.atoms.CLIPBOARD =>
                    {
                        release(number);
                        lost = Some(Instant::now());
                    }
                    // A reader that went away in the middle: its window is the bad value.
                    Event::Error(error) => {
                        self.transfers
                            .retain(|(window, _), _| *window != error.bad_value);
                    }
                    _ => {}
                }
            }
            self.conn.flush().map_err(x_error)?;
            self.transfers.retain(|_, t| t.last.elapsed() < STALLED);
            if let Some(since) = lost {
                if self.transfers.is_empty() || since.elapsed() >= AFTER_LOSS {
                    return Ok(());
                }
            }
            self.wait()?;
        }
    }

    /// Sleeps until the server sends something, or a second passes.
    fn wait(&self) -> Result<(), String> {
        let mut fd = libc::pollfd {
            fd: self.conn.stream().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd, for the length of the call.
        let n = unsafe { libc::poll(&mut fd, 1, 1000) };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::Interrupted {
                return Err(e.to_string());
            }
        }
        Ok(())
    }

    fn answer(&mut self, request: SelectionRequestEvent) -> Result<(), String> {
        // ICCCM: an old requestor names no property; the target is used then.
        let property = if request.property == x11rb::NONE {
            request.target
        } else {
            request.property
        };
        let done = request.selection == self.atoms.CLIPBOARD
            && self.write_target(request.requestor, property, request.target)?;
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: request.sequence,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if done { property } else { x11rb::NONE },
        };
        self.conn
            .send_event(false, request.requestor, EventMask::NO_EVENT, notify)
            .map_err(x_error)?;
        self.conn.flush().map_err(x_error)
    }

    /// Writes what `target` asks for on the requestor's property. False: not offered.
    fn write_target(
        &mut self,
        requestor: Window,
        property: Atom,
        target: Atom,
    ) -> Result<bool, String> {
        if target == self.atoms.TARGETS {
            let targets = [self.atoms.TARGETS, self.atoms.TIMESTAMP, self.atoms.PNG];
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    requestor,
                    property,
                    AtomEnum::ATOM,
                    &targets,
                )
                .map_err(x_error)?;
        } else if target == self.atoms.TIMESTAMP {
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    requestor,
                    property,
                    AtomEnum::INTEGER,
                    &[self.time],
                )
                .map_err(x_error)?;
        } else if target != self.atoms.PNG {
            return Ok(false);
        } else if self.source.len() <= self.chunk {
            let bytes = self
                .source
                .piece(0, self.chunk)
                .map_err(|e| e.to_string())?;
            self.conn
                .change_property8(
                    PropMode::REPLACE,
                    requestor,
                    property,
                    self.atoms.PNG,
                    &bytes,
                )
                .map_err(x_error)?;
        } else {
            let next = self
                .source
                .piece(0, self.chunk)
                .map_err(|e| e.to_string())?;
            // Watch the property before announcing the transfer: the reader deletes it to ask
            // for each piece.
            self.conn
                .change_window_attributes(
                    requestor,
                    &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
                )
                .map_err(x_error)?;
            let size = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    requestor,
                    property,
                    self.atoms.INCR,
                    &[size],
                )
                .map_err(x_error)?;
            self.transfers.insert(
                (requestor, property),
                Transfer {
                    offset: 0,
                    next,
                    last: Instant::now(),
                },
            );
        }
        Ok(true)
    }

    /// The reader took the last piece: send the next one; an empty piece ends the transfer.
    fn next_piece(&mut self, window: Window, property: Atom) -> Result<(), String> {
        let Some(transfer) = self.transfers.get_mut(&(window, property)) else {
            return Ok(());
        };
        let piece = std::mem::take(&mut transfer.next);
        self.conn
            .change_property8(PropMode::REPLACE, window, property, self.atoms.PNG, &piece)
            .map_err(x_error)?;
        self.conn.flush().map_err(x_error)?;
        if piece.is_empty() {
            self.transfers.remove(&(window, property));
            if !self.transfers.keys().any(|(w, _)| *w == window) {
                self.conn
                    .change_window_attributes(
                        window,
                        &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
                    )
                    .map_err(x_error)?;
            }
            return Ok(());
        }
        transfer.offset += piece.len();
        transfer.last = Instant::now();
        transfer.next = self
            .source
            .piece(transfer.offset, self.chunk)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
