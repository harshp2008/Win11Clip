//! `PasteHelper`: hides the popup, gives focus back to the target window and sends the paste
//! keystroke. The commands in `commands.rs` call it after putting an item on the clipboard.

use crate::*;

pub(crate) struct PasteHelper;

impl PasteHelper {
    pub(crate) async fn execute_paste_pipeline(
        app: &AppHandle,
        shift_held: bool,
    ) -> Result<(), String> {
        // 2. Hide window completely
        WindowController::hide(app);

        // 3. Unmap settle delay: Give Mutter 70ms to unmap the Wayland surface from the screen
        tokio::time::sleep(Duration::from_millis(70)).await;

        // 4. Activate target editor window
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

        // 5. Seat focus settle delay: Give GTK4 / Mutter 120ms to bind keyboard seat focus
        tokio::time::sleep(Duration::from_millis(120)).await;

        // 6. Inject keystroke
        simulate_paste_keystroke(shift_held).map_err(|e| e.to_string())?;

        if is_wayland() {
            wayland_clear_saved_window_id();
        }

        Ok(())
    }
}
