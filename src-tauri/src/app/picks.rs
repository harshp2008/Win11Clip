//! Picker pastes that keep the popup open: the queue of picks and its worker thread
//! (`keep_open::drain`), on the real desktop. `paste_text` in `commands.rs` adds to the queue.

use crate::*;
use keep_open::{Desk, Pick, PickQueue};
use win11clip_lib::pick_restore::{Restored, Restorer, Snapshot, SystemBoard, RESTORE_AFTER};

/// The picks waiting to be pasted (Win11Clip B34: one worker, merged picks, no closing).
pub(crate) static PICKS: PickQueue = PickQueue::new();

/// What the clipboard held before the picks, put back after them (Win11Clip B44).
pub(crate) static RESTORE: Restorer = Restorer::new();

/// Before the first clipboard write of a burst of picks (with the paste gate held).
pub(crate) fn before_picks() {
    RESTORE.begin(&mut SystemBoard);
}

/// Writes a pick to the clipboard: tells clipsync first (so it is not synced), marks it so the
/// history does not add it, and remembers it for the restore.
pub(crate) fn write_pick(state: &AppState, text: &str) -> Result<(), String> {
    clipsync_notify::paste(PendingPaste::Text(text.to_string()), || {
        let mut manager = state.clipboard_manager.lock();
        manager.mark_text_as_pasted(text);
        manager.set_pick_text(text)
    })?;
    RESTORE.wrote(text);
    Ok(())
}

/// After the last paste of a burst: puts the clipboard back [`RESTORE_AFTER`] later, unless
/// more picks come first or the clipboard got something new.
pub(crate) fn after_picks(app: &AppHandle) {
    let generation = RESTORE.finish();
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(RESTORE_AFTER);
        let state = app.state::<AppState>();
        // Not in the middle of a history paste or a new burst.
        let _paste_guard = state.paste_gate.blocking_lock();
        let result = RESTORE.due(generation, &mut SystemBoard, |snapshot, write| {
            clipsync_notify::restore(|| {
                // Marked first, so the history watcher does not take it for a new copy.
                let mut manager = state.clipboard_manager.lock();
                match snapshot {
                    Snapshot::Text { text, .. } => manager.mark_text_as_pasted(text),
                    Snapshot::Image { rgba, .. } => manager.mark_image_bytes_as_pasted(rgba),
                    Snapshot::Files(_) | Snapshot::Empty => {}
                }
                write()
            })
        });
        match result {
            Restored::PutBack => eprintln!("[Picks] clipboard put back"),
            Restored::Superseded | Restored::Nothing => {}
            Restored::ClipboardChanged => {
                eprintln!("[Picks] clipboard has a new copy; not put back")
            }
            Restored::Failed(error) => {
                eprintln!("[Picks] putting the clipboard back failed: {error}")
            }
        }
    });
}

/// Adds a pick and starts the worker if none runs.
pub(crate) fn queue(app: &AppHandle, text: String, shift: bool) {
    if PICKS.push(Pick { text, shift }) {
        let app = app.clone();
        std::thread::spawn(move || {
            // History pastes and Send to devices wait while picks are being pasted.
            let state = app.state::<AppState>();
            keep_open::trace("worker started");
            let _paste_guard = state.paste_gate.blocking_lock();
            keep_open::trace("paste gate taken");
            // The popup ignores a Ctrl+V that reaches it while this is set (keep_open.rs).
            let _ = app.emit("picker-paste-busy", true);
            before_picks();
            keep_open::trace("clipboard read for the restore");
            keep_open::drain(
                &mut AppDesk { app: app.clone() },
                &PICKS,
                &KEEP_OPEN_PASTE_IN_PROGRESS,
            );
            after_picks(&app);
            let _ = app.emit("picker-paste-busy", false);
        });
    }
}

/// The desktop as `keep_open` sees it, with the app's clipboard and ordinary paste.
struct AppDesk {
    app: AppHandle,
}

impl Desk for AppDesk {
    fn target(&mut self) -> u64 {
        keep_open::system::target()
    }
    fn popup(&mut self) -> Option<u64> {
        keep_open::system::popup()
    }
    fn focused(&mut self) -> Option<u64> {
        keep_open::system::focused()
    }
    fn activate(&mut self, window: u64) -> Result<(), String> {
        keep_open::system::activate(window)
    }
    fn send_paste(&mut self, shift: bool) -> Result<(), String> {
        keep_open::system::send_paste(shift)
    }
    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
    fn popup_got_keys(&mut self) -> bool {
        keep_open::system::popup_got_keys()
    }
    fn write_clipboard(&mut self, text: &str) -> Result<(), String> {
        write_pick(&self.app.state::<AppState>(), text)
    }
    fn ordinary_paste(&mut self, shift: bool) {
        if let Err(error) =
            tauri::async_runtime::block_on(PasteHelper::execute_paste_pipeline(&self.app, shift))
        {
            eprintln!("[KeepOpen] ordinary paste failed: {error}");
        }
    }
    fn gave_up(&mut self, text: &str, why: &str) {
        eprintln!(
            "[KeepOpen] gave up ({why}); {} chars left on the clipboard",
            text.chars().count()
        );
        // The popup says "It is on the clipboard": it stays there.
        RESTORE.forget();
        let _ = self.app.emit("picker-paste-failed", why);
    }
}
