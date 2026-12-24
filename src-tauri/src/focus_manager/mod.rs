//! Focus Manager Module
//! Tracks and restores window focus for proper paste injection on X11.
//! Also provides X11 window activation using EWMH protocols.
//!
//! Layout: this file saves and restores the X11 target window around a paste; `x11.rs`
//! activates windows on X11; `wayland.rs` does focus, saved target and keep-above on GNOME
//! Wayland through window-calls. Everything public is re-exported here, so callers use
//! `focus_manager::name` whatever file it is in.

use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, InputFocus};

/// Failure ceiling for focus restoration. Fast systems return after two
/// confirmed samples; constrained systems are allowed more time without
/// imposing that time on every paste.
const FOCUS_RESTORE_TIMEOUT: Duration = Duration::from_millis(750);

/// Stores the ID of the window that had focus before we opened
static LAST_FOCUSED_WINDOW: AtomicU32 = AtomicU32::new(0);

/// X11: remembers the window that has focus, before the popup takes it.
pub fn save_focused_window() {
    if !crate::session::is_x11() {
        return;
    }

    // Never reuse a target captured for an older popup invocation if this
    // query fails. Pasting nowhere is safer than redirecting input to a stale
    // application window.
    LAST_FOCUSED_WINDOW.store(0, Ordering::SeqCst);

    match crate::paste_sync::focused_window() {
        Some(window_id) => {
            LAST_FOCUSED_WINDOW.store(window_id, Ordering::SeqCst);
            eprintln!("[FocusManager] Saved focused window: {}", window_id);
        }
        None => eprintln!("[FocusManager] Failed to query the focused X11 window"),
    }
}

/// X11: gives focus back to the remembered window and waits until it has it.
pub fn restore_focused_window() -> Result<bool, String> {
    let window_id = LAST_FOCUSED_WINDOW.load(Ordering::SeqCst);

    if window_id == 0 {
        return Err("No previous window saved".to_string());
    }

    eprintln!("[FocusManager] Restoring focus to window: {}", window_id);

    crate::paste_sync::restore_and_settle_focus(window_id, FOCUS_RESTORE_TIMEOUT)
}

/// X11: the window that has input focus now.
pub fn get_focused_window() -> Option<u32> {
    crate::paste_sync::focused_window()
}

mod wayland;
mod x11;
pub use wayland::*;
pub use x11::*;
