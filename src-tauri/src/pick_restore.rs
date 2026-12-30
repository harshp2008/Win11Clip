//! Puts back what the clipboard held before a picker paste (Win11Clip B44).
//!
//! An emoji, symbol or kaomoji is pasted through the clipboard: Win11Clip writes it and sends
//! Ctrl+V. Before this, the pick then stayed on the clipboard: clipsync could see it as a copy,
//! and the user's own copy was gone. Windows' emoji panel never touches the clipboard. Now the
//! clipboard is read once before the first pick of a burst ([`Restorer::begin`]) and written back
//! [`RESTORE_AFTER`] after the last paste of the burst ([`Restorer::finish`], [`Restorer::due`]),
//! so the target has long read the pick by then.
//!
//! It is put back only if the clipboard still holds the last pick: a copy made in the meantime
//! (Ctrl+C in the target, a history paste) wins and nothing is written. A burst that starts
//! before the restore keeps the first snapshot, so a fast run of picks is one snapshot and one
//! restore.

use crate::clipboard_formats;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// From the last paste of a burst to putting the clipboard back. Long enough for a slow target
/// to have asked for the pick; short enough that a later Ctrl+V of the user's finds their copy.
pub const RESTORE_AFTER: Duration = Duration::from_millis(1000);

/// What the clipboard held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Snapshot {
    /// Nothing (or nothing Win11Clip can read): it is cleared again.
    Empty,
    /// Text, with its HTML when it was rich text.
    Text { text: String, html: Option<String> },
    /// An image as RGBA.
    Image {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    /// Files copied in a file manager (put back as a file list).
    Files(Vec<PathBuf>),
}

/// The clipboard as the restorer sees it. A trait so tests never touch the real one.
pub trait Board {
    /// What the clipboard holds now.
    fn read(&mut self) -> Snapshot;
    /// The clipboard's text now (None: no text, or it cannot be read).
    fn text(&mut self) -> Option<String>;
    /// Writes `snapshot` back.
    fn write(&mut self, snapshot: &Snapshot) -> Result<(), String>;
}

#[derive(Debug)]
struct Pending {
    before: Snapshot,
    /// The last pick written to the clipboard ("" before the first).
    last_pick: String,
}

#[derive(Debug, Default)]
struct State {
    pending: Option<Pending>,
    /// Moves on with every begin and finish: a scheduled restore acts only for its own finish.
    generation: u64,
}

/// What [`Restorer::due`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Restored {
    /// The clipboard holds what it held before the picks again.
    PutBack,
    /// A newer burst or a newer restore owns the snapshot; nothing done.
    Superseded,
    /// The clipboard no longer holds the pick (a new copy): left alone.
    ClipboardChanged,
    /// Nothing to put back.
    Nothing,
    /// Writing failed (the text stays on the clipboard).
    Failed(String),
}

/// The pending snapshot, shared by the paste worker and the restore timer.
#[derive(Debug, Default)]
pub struct Restorer {
    state: Mutex<State>,
}

impl Restorer {
    /// A restorer with nothing pending.
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                pending: None,
                generation: 0,
            }),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }

    /// Before the first clipboard write of a burst: reads the clipboard, unless a restore is
    /// still pending and the clipboard still holds its pick (then that snapshot is kept: the
    /// clipboard holds a pick now, not the user's item). Cancels a scheduled restore.
    pub fn begin(&self, board: &mut impl Board) {
        let keep = self.with(|s| {
            s.generation += 1;
            s.pending.as_ref().map(|p| p.last_pick.clone())
        });
        let keep = match keep {
            Some(last_pick) if last_pick.is_empty() => true,
            Some(last_pick) => board.text().as_deref() == Some(last_pick.as_str()),
            None => false,
        };
        if keep {
            return;
        }
        let before = board.read();
        self.with(|s| {
            s.pending = Some(Pending {
                before,
                last_pick: String::new(),
            })
        });
    }

    /// A pick was written to the clipboard.
    pub fn wrote(&self, pick: &str) {
        self.with(|s| {
            if let Some(p) = s.pending.as_mut() {
                p.last_pick = pick.to_string();
            }
        });
    }

    /// The burst's last paste is done: returns the generation to hand to [`Restorer::due`]
    /// after [`RESTORE_AFTER`].
    pub fn finish(&self) -> u64 {
        self.with(|s| {
            s.generation += 1;
            s.generation
        })
    }

    /// The restore of the finish that returned `generation`: puts the snapshot back if no burst
    /// came since and the clipboard still holds the last pick. `write_back` gets the snapshot
    /// and the write, and wraps it (the app tells clipsync and marks the item as its own first).
    pub fn due(
        &self,
        generation: u64,
        board: &mut impl Board,
        write_back: impl FnOnce(&Snapshot, &mut dyn FnMut() -> Result<(), String>) -> Result<(), String>,
    ) -> Restored {
        let pending = self.with(|s| {
            if s.generation != generation {
                return Err(Restored::Superseded);
            }
            s.pending.take().ok_or(Restored::Nothing)
        });
        let pending = match pending {
            Ok(p) => p,
            Err(r) => return r,
        };
        if pending.last_pick.is_empty() {
            return Restored::Nothing;
        }
        if board.text().as_deref() != Some(pending.last_pick.as_str()) {
            return Restored::ClipboardChanged;
        }
        let before = pending.before;
        match write_back(&before, &mut || board.write(&before)) {
            Ok(()) => Restored::PutBack,
            Err(e) => Restored::Failed(e),
        }
    }

    /// Drops the snapshot: the pick must stay on the clipboard (a paste that was given up says
    /// "It is on the clipboard"). Cancels a scheduled restore.
    pub fn forget(&self) {
        self.with(|s| {
            s.generation += 1;
            s.pending = None;
        });
    }

    /// True while a snapshot waits to be put back (tests and logs).
    pub fn is_pending(&self) -> bool {
        self.with(|s| s.pending.is_some())
    }
}

/// The real clipboard (CLIPBOARD selection), through arboard.
pub struct SystemBoard;

impl Board for SystemBoard {
    fn read(&mut self) -> Snapshot {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return Snapshot::Empty;
        };
        // Only what is offered is asked for (clipboard_formats.rs, Win11Clip B60).
        let formats = clipboard_formats::offered();
        if clipboard_formats::may_have(formats, |f| f.files) {
            if let Ok(files) = clipboard.get().file_list() {
                if !files.is_empty() {
                    return Snapshot::Files(files);
                }
            }
        }
        // Text first, as the history watcher reads it (app/watchers.rs).
        if clipboard_formats::may_have(formats, |f| f.text) {
            if let Ok(text) = clipboard.get_text() {
                if !text.is_empty() {
                    let html = clipboard.get().html().ok().filter(|h| !h.trim().is_empty());
                    return Snapshot::Text { text, html };
                }
            }
        }
        if clipboard_formats::may_have(formats, |f| f.image) {
            if let Ok(image) = clipboard.get_image() {
                return Snapshot::Image {
                    width: image.width,
                    height: image.height,
                    rgba: image.bytes.into_owned(),
                };
            }
        }
        Snapshot::Empty
    }

    fn text(&mut self) -> Option<String> {
        if !clipboard_formats::may_have(clipboard_formats::offered(), |f| f.text) {
            return None;
        }
        arboard::Clipboard::new().ok()?.get_text().ok()
    }

    fn write(&mut self, snapshot: &Snapshot) -> Result<(), String> {
        let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        match snapshot {
            Snapshot::Empty => clipboard.clear(),
            Snapshot::Text { text, html: None } => clipboard.set_text(text.as_str()),
            Snapshot::Text {
                text,
                html: Some(html),
            } => clipboard.set_html(html.as_str(), Some(text.as_str())),
            // Of any size (Win11Clip B23).
            Snapshot::Image {
                width,
                height,
                rgba,
            } => return crate::clipboard_image::set_rgba(*width as u32, *height as u32, rgba),
            Snapshot::Files(files) => clipboard.set().file_list(files),
        }
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        now: Option<Snapshot>,
        writes: Vec<Snapshot>,
        reads: u32,
    }

    impl Fake {
        fn holding(s: Snapshot) -> Self {
            Self {
                now: Some(s),
                ..Self::default()
            }
        }
        fn put_text(&mut self, t: &str) {
            self.now = Some(text(t));
        }
    }

    impl Board for Fake {
        fn read(&mut self) -> Snapshot {
            self.reads += 1;
            self.now.clone().unwrap_or(Snapshot::Empty)
        }
        fn text(&mut self) -> Option<String> {
            match &self.now {
                Some(Snapshot::Text { text, .. }) => Some(text.clone()),
                _ => None,
            }
        }
        fn write(&mut self, snapshot: &Snapshot) -> Result<(), String> {
            self.writes.push(snapshot.clone());
            self.now = Some(snapshot.clone());
            Ok(())
        }
    }

    fn text(t: &str) -> Snapshot {
        Snapshot::Text {
            text: t.to_string(),
            html: None,
        }
    }

    fn plain(_: &Snapshot, f: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        f()
    }

    /// One pick as the app does it: begin, write, finish.
    fn pick(r: &Restorer, b: &mut Fake, t: &str) -> u64 {
        r.begin(b);
        b.put_text(t);
        r.wrote(t);
        r.finish()
    }

    #[test]
    fn one_pick_puts_the_text_back() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("my copy"));
        let g = pick(&r, &mut b, "😀");
        assert_eq!(r.due(g, &mut b, plain), Restored::PutBack);
        assert_eq!(b.now, Some(text("my copy")));
        assert!(!r.is_pending());
    }

    #[test]
    fn rich_text_images_and_files_come_back_as_they_were() {
        for before in [
            Snapshot::Text {
                text: "bold".into(),
                html: Some("<b>bold</b>".into()),
            },
            Snapshot::Image {
                width: 2,
                height: 1,
                rgba: vec![1, 2, 3, 255, 4, 5, 6, 0],
            },
            Snapshot::Files(vec![PathBuf::from("/tmp/a b.txt")]),
            Snapshot::Empty,
        ] {
            let r = Restorer::new();
            let mut b = Fake::holding(before.clone());
            let g = pick(&r, &mut b, "★");
            assert_eq!(r.due(g, &mut b, plain), Restored::PutBack);
            assert_eq!(b.writes, vec![before]);
        }
    }

    #[test]
    fn a_burst_reads_once_and_restores_once() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("mine"));
        let mut gens = vec![];
        for e in ["😀", "😀😃", "😀😃😄"] {
            gens.push(pick(&r, &mut b, e));
        }
        assert_eq!(
            b.reads, 1,
            "the clipboard is read once, before the first pick"
        );
        // The first two timers fire after the later picks: they do nothing.
        assert_eq!(r.due(gens[0], &mut b, plain), Restored::Superseded);
        assert_eq!(r.due(gens[1], &mut b, plain), Restored::Superseded);
        assert_eq!(r.due(gens[2], &mut b, plain), Restored::PutBack);
        assert_eq!(b.writes, vec![text("mine")]);
    }

    #[test]
    fn a_copy_made_meanwhile_is_not_overwritten() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("old"));
        let g = pick(&r, &mut b, "😀");
        b.put_text("copied in the target");
        assert_eq!(r.due(g, &mut b, plain), Restored::ClipboardChanged);
        assert!(b.writes.is_empty());
        assert_eq!(b.now, Some(text("copied in the target")));
    }

    #[test]
    fn a_new_burst_after_a_newer_copy_takes_a_new_snapshot() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("old"));
        let g = pick(&r, &mut b, "😀");
        // A history paste puts another item on the clipboard before the timer.
        b.put_text("history item");
        let g2 = pick(&r, &mut b, "😃");
        assert_eq!(r.due(g, &mut b, plain), Restored::Superseded);
        assert_eq!(r.due(g2, &mut b, plain), Restored::PutBack);
        assert_eq!(b.now, Some(text("history item")));
    }

    #[test]
    fn a_burst_with_no_write_restores_nothing() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("old"));
        r.begin(&mut b);
        let g = r.finish();
        assert_eq!(r.due(g, &mut b, plain), Restored::Nothing);
        assert!(b.writes.is_empty());
    }

    #[test]
    fn a_failed_write_is_reported() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("old"));
        let g = pick(&r, &mut b, "😀");
        let failing = |_: &Snapshot, _: &mut dyn FnMut() -> Result<(), String>| {
            Err("no clipboard".to_string())
        };
        assert_eq!(
            r.due(g, &mut b, failing),
            Restored::Failed("no clipboard".into())
        );
    }

    #[test]
    fn the_wrapper_runs_around_the_write() {
        let r = Restorer::new();
        let mut b = Fake::holding(text("old"));
        let g = pick(&r, &mut b, "😀");
        let mut order = vec![];
        let result = r.due(g, &mut b, |snapshot, write| {
            assert_eq!(snapshot, &text("old"));
            order.push("tell clipsync");
            let res = write();
            order.push("written");
            res
        });
        assert_eq!(result, Restored::PutBack);
        assert_eq!(order, ["tell clipsync", "written"]);
    }
}
