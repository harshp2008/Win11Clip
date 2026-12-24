//! `PasteHelper`: hides the popup, gives focus back to the target window and sends the paste
//! keystroke. The commands in `commands.rs` call it after putting an item on the clipboard.

use crate::*;

/// The ordinary paste: hide the popup, focus the target window, send the keystroke.
pub(crate) struct PasteHelper;

impl PasteHelper {
    /// Runs the ordinary paste once the item is on the clipboard.
    pub(crate) async fn execute_paste_pipeline(
        app: &AppHandle,
        shift_held: bool,
    ) -> Result<(), String> {
        // 1. Hide window completely
        WindowController::hide(app);

        // 2. Unmap settle delay: Give Mutter 70ms to unmap the Wayland surface from the screen
        tokio::time::sleep(Duration::from_millis(70)).await;

        // 3. Activate target editor window
        if is_wayland() {
            let target_id = wayland_get_saved_window_id();
            if target_id > 0 {
                if let Err(e) = wayland_activate_window_id(target_id) {
                    eprintln!("[PasteHelper] Target Activate failed: {}", e);
                }
            }
        } else {
            let _ = restore_focused_window();
        }

        // 4. Seat focus settle delay: Give GTK4 / Mutter 120ms to bind keyboard seat focus
        tokio::time::sleep(Duration::from_millis(120)).await;

        // 5. Inject keystroke
        simulate_paste_keystroke(shift_held).map_err(|e| e.to_string())?;

        if is_wayland() {
            wayland_clear_saved_window_id();
        }

        Ok(())
    }
}
