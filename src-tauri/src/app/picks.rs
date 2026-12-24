//! Picker pastes that keep the popup open: the queue of picks and its worker thread
//! (`keep_open::drain`), on the real desktop. `paste_text` in `commands.rs` adds to the queue.

use crate::*;
use keep_open::{Desk, Pick, PickQueue};

/// The picks waiting to be pasted (Win11Clip B34: one worker, merged picks, no closing).
pub(crate) static PICKS: PickQueue = PickQueue::new();

/// Adds a pick and starts the worker if none runs.
pub(crate) fn queue(app: &AppHandle, text: String, shift: bool) {
    if PICKS.push(Pick { text, shift }) {
        let app = app.clone();
        std::thread::spawn(move || {
            // History pastes and Send to devices wait while picks are being pasted.
            let state = app.state::<AppState>();
            let _paste_guard = state.paste_gate.blocking_lock();
            // The popup ignores a Ctrl+V that reaches it while this is set (keep_open.rs).
            let _ = app.emit("picker-paste-busy", true);
            keep_open::drain(
                &mut AppDesk { app: app.clone() },
                &PICKS,
                &KEEP_OPEN_PASTE_IN_PROGRESS,
            );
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
        let state = self.app.state::<AppState>();
        clipsync_notify::paste(PendingPaste::Text(text.to_string()), || {
            let mut manager = state.clipboard_manager.lock();
            manager.mark_text_as_pasted(text);
            manager.set_text_robust(text)
        })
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
        let _ = self.app.emit("picker-paste-failed", why);
    }
}
