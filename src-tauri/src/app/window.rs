//! Showing, hiding and placing the popup (`WindowController`) and the Settings window
//! (`SettingsController`).

use crate::*;

// --- Window Controller (Visibility & Positioning) ---

/// Show, hide, toggle and place the popup window (`main`).
pub(crate) struct WindowController;

impl WindowController {
    /// Super+V with no tab asked for: shows the popup, or hides it if it is showing.
    pub fn toggle(app: &AppHandle) {
        Self::toggle_with_tab(app, None);
    }

    /// Toggle window visibility with optional tab selection.
    /// Used for tray/shortcut toggles where closing the window is intentional.
    /// If tab is Some("emoji"), emits switch-tab; if window is visible with no
    /// tab specified, hides it (toggle behaviour).
    pub fn toggle_with_tab(app: &AppHandle, tab: Option<&str>) {
        // User-initiated toggle - mark that we're now allowing shows
        if STARTED_IN_BACKGROUND.load(Ordering::SeqCst) {
            INITIAL_SHOW_ALLOWED.store(true, Ordering::SeqCst);
        }

        if let Some(window) = app.get_webview_window("main") {
            if window.is_visible().unwrap_or(false) {
                if let Some(tab_name) = tab {
                    let _ = app.emit("switch-tab", tab_name);
                } else {
                    let _ = window.hide();
                }
            } else {
                // Capture the previously focused app before we take seat focus.
                if is_wayland() {
                    wayland_save_focused_window_id();
                } else {
                    save_focused_window();
                }
                if let Some(tab_name) = tab {
                    let _ = app.emit("switch-tab", tab_name);
                }

                // Immediate cleanup of outdated items before showing
                if let Some(state) = app.try_state::<AppState>() {
                    let settings = UserSettingsManager::new().load();
                    let interval_in_minutes = settings.auto_delete_interval_in_minutes();
                    let mut manager = state.clipboard_manager.lock();
                    if manager.cleanup_old_items(interval_in_minutes) {
                        manager.save_history();
                        let _ = app.emit("history-cleared", ());
                    }
                }

                Self::position_and_show(&window, app, true);
            }
        }
    }

    /// Show window pre-selected on `tab`, or switch to that tab if already
    /// visible. NEVER hides/closes the window — for use by the single-instance
    /// IPC handler where the focus-loss race condition can make is_visible()
    /// transiently false. The IPC_TAB_SWITCH_IN_PROGRESS guard is cleared here
    /// after the window has actually been shown (the show is deferred until the
    /// frontend confirms it painted `tab`, so clearing it earlier would let the
    /// focus-loss handler hide the window again).
    pub fn show_tab(app: &AppHandle, tab: &str) {
        if STARTED_IN_BACKGROUND.load(Ordering::SeqCst) {
            INITIAL_SHOW_ALLOWED.store(true, Ordering::SeqCst);
        }

        let Some(window) = app.get_webview_window("main") else {
            IPC_TAB_SWITCH_IN_PROGRESS.store(false, Ordering::SeqCst);
            return;
        };

        // Already visible: the tab switch happens in place and the compositor does not
        // re-present an old frame, so emitting the event is enough (existing behaviour).
        if window.is_visible().unwrap_or(false) {
            show_debug::arm(&format!(
                "tab={tab} visible=true (in-place switch, no gate)"
            ));
            let _ = app.emit("switch-tab", tab);
            show_debug::log("event emitted", &format!("switch-tab {tab}"));
            show_debug::clear();
            IPC_TAB_SWITCH_IN_PROGRESS.store(false, Ordering::SeqCst);
            return;
        }

        // Hidden window: arm the confirmation gate *before* emitting so a fast frontend
        // answer cannot be lost, then wait for it before showing. Without this, show()
        // presents the frame WebKit already had (the previously selected tab) and the
        // requested tab only appears a frame or two later — the visible flash.
        show_debug::arm(&format!("tab={tab} visible=false"));
        let (generation, confirmation) = SHOW_GATE.lock().unwrap().arm();
        let _ = app.emit("switch-tab", tab);
        show_debug::log("event emitted", &format!("switch-tab {tab}"));

        let app = app.clone();
        std::thread::spawn(move || {
            // Returns early on confirmation, after the timeout if the frontend never
            // answers. Either way the popup is not left hidden.
            match confirmation.recv_timeout(SHOW_TAB_CONFIRM_TIMEOUT) {
                Ok(()) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    show_debug::log("timeout fired", "showing without frontend confirmation");
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    show_debug::log("superseded", "newer request owns the show");
                }
            }

            if !SHOW_GATE.lock().unwrap().finish(generation) {
                // A newer tab request superseded this show; that request owns the show
                // and will clear the IPC guard itself (and re-arm the debug timer).
                return;
            }

            if let Some(window) = app.get_webview_window("main") {
                if !window.is_visible().unwrap_or(false) {
                    // Save the target window: the popup is not shown yet, so focus is still
                    // on the app the shortcut was pressed in (Win11Clip B24: this used to be
                    // skipped on this path, the shortcut's, while the IPC guard was held).
                    // The popup is still hidden, so it is never the one saved.
                    if is_wayland() {
                        wayland_save_focused_window_id();
                    } else {
                        save_focused_window();
                    }

                    // Immediate cleanup of outdated items before showing
                    if let Some(state) = app.try_state::<AppState>() {
                        let settings = UserSettingsManager::new().load();
                        let interval_in_minutes = settings.auto_delete_interval_in_minutes();
                        let mut manager = state.clipboard_manager.lock();
                        if manager.cleanup_old_items(interval_in_minutes) {
                            manager.save_history();
                            let _ = app.emit("history-cleared", ());
                        }
                    }

                    // Forwarded shortcut: `spawn-at` already placed and clamped the new
                    // window, so do not snap it again (the snap has no screen-edge clamp).
                    Self::position_and_show(&window, &app, false);
                }
            }
            show_debug::clear();
            IPC_TAB_SWITCH_IN_PROGRESS.store(false, Ordering::SeqCst);
        });
    }

    /// Hides the popup.
    pub fn hide(app: &AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
    }

    /// Places the popup (pointer on X11, bottom centre on Wayland) and shows it on top.
    pub(crate) fn position_and_show(window: &WebviewWindow, app: &AppHandle, snap_to_cursor: bool) {
        if is_wayland() {
            Self::position_for_wayland(window);
        } else {
            Self::position_for_non_wayland(window);
        }

        let is_wayland_session = is_wayland();
        let always_on_top = UserSettingsManager::new().load().always_on_top;

        if is_wayland_session {
            show_debug::log(
                "window.show() called",
                if snap_to_cursor {
                    "tray/menu path"
                } else {
                    "deferred shortcut path"
                },
            );
            let _ = window.show();
            let _ = window.set_always_on_top(true); // compositor hint (best-effort)
                                                    // On Wayland, avoid window.set_focus() as it triggers Mutter's Focus Stealing Prevention toast.
                                                    // The GTK Utility hint, set_keep_above, gtk_window.present(), and window.show() present the window on top cleanly.

            #[cfg(target_os = "linux")]
            if is_wayland_session {
                tauri::async_runtime::spawn(async move {
                    let intervals = [40, 120, 250, 500];
                    for delay in intervals {
                        tokio::time::sleep(tokio::time::Duration::from_millis(delay)).await;
                        if let Err(e) = gnome_extension_force_pin() {
                            eprintln!("[FocusManager] ForcePin D-Bus call failed: {}", e);
                        }
                    }
                });
            }
        } else {
            show_debug::log(
                "window.show() called",
                if snap_to_cursor {
                    "tray/menu path"
                } else {
                    "deferred shortcut path"
                },
            );
            let _ = window.show();
            let _ = window.set_focus();
        }

        // Apply GTK-specific hints
        #[cfg(target_os = "linux")]
        {
            if let Ok(gtk_window) = window.gtk_window() {
                use gtk::prelude::*;
                gtk_window.set_keep_above(true);
                gtk_window.set_type_hint(gtk::gdk::WindowTypeHint::Utility);
                gtk_window.present();
            }
        }

        let window_clone = window.clone();
        let app_clone = app.clone();

        std::thread::spawn(move || {
            if is_wayland_session {
                // On Wayland, skip window.set_focus() to avoid Mutter Focus Stealing Prevention toast.
                // Use window-calls MakeAbove — retry up to 15 times with 40ms intervals
                // until Mutter registers the newly created/mapped surface.
                for _ in 0..15 {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    if let Ok(cb_id) = wayland_get_clipboard_window_id() {
                        if always_on_top {
                            let _ = wayland_set_keep_above(cb_id, true);
                            let _ = gnome_extension_force_pin();
                        }
                        // Steal focus explicitly via window-calls
                        let _ = win11clip_lib::focus_manager::wayland_activate_window_id(cb_id);
                        if snap_to_cursor {
                            win11clip_lib::focus_manager::wayland_snap_to_cursor(cb_id);
                        }
                        break;
                    }
                }
            } else {
                if let Err(e) = x11_robust_activate(DISPLAY_NAME) {
                    eprintln!("[WindowController] X11 activation failed: {}", e);
                    let _ = Self::x11_activate_window_xdotool();
                }
                if always_on_top {
                    let _ = window_clone.set_always_on_top(true);
                }
            }

            let _ = app_clone.emit("window-shown", ());
        });
    }

    /// Activate window on X11 using xdotool (fallback method)
    pub(crate) fn x11_activate_window_xdotool() -> Result<(), String> {
        use std::process::Command;

        let output = Command::new("xdotool")
            // Anchored: the name is short enough to occur in other windows' titles.
            .args(["search", "--name", &format!("^{}$", DISPLAY_NAME)])
            .output()
            .map_err(|e| format!("xdotool search failed: {}", e))?;

        let window_ids = String::from_utf8_lossy(&output.stdout);
        if let Some(window_id) = window_ids.lines().next() {
            Command::new("xdotool")
                .args(["windowactivate", "--sync", window_id])
                .output()
                .map_err(|e| format!("windowactivate failed: {}", e))?;
            Ok(())
        } else {
            Err("Window not found".to_string())
        }
    }

    /// Wayland: bottom centre of the first monitor (the pointer position is not available).
    pub(crate) fn position_for_wayland(window: &WebviewWindow) {
        if let Ok(monitors) = window.available_monitors() {
            if !monitors.is_empty() {
                let win_size = window.outer_size().unwrap_or(PhysicalSize::new(360, 480));
                let pos = resolve_window_position(&monitors, win_size);

                let _ = window.set_position(pos);
            }
        }
    }

    /// X11: next to the pointer, kept inside the monitor it is on.
    pub(crate) fn position_for_non_wayland(window: &WebviewWindow) {
        let (cursor_x, cursor_y) = match Self::get_cursor_position(window) {
            Some(pos) => pos,
            None => {
                // Fallback: center the window if we can't get cursor position
                let _ = window.center();
                return;
            }
        };

        let target_monitor = Self::find_monitor_containing(window, cursor_x, cursor_y)
            .or_else(|| window.current_monitor().ok().flatten())
            .or_else(|| window.primary_monitor().ok().flatten());

        if let Some(monitor) = target_monitor {
            let pos = Self::clamp_window_to_monitor(window, &monitor, cursor_x, cursor_y);
            let _ = window.set_position(pos);
        }
    }

    /// The monitor that contains the point, if any.
    pub(crate) fn find_monitor_containing(
        window: &WebviewWindow,
        x: i32,
        y: i32,
    ) -> Option<Monitor> {
        window.available_monitors().ok()?.into_iter().find(|m| {
            let p = m.position();
            let s = m.size();
            x >= p.x && x < (p.x + s.width as i32) && y >= p.y && y < (p.y + s.height as i32)
        })
    }

    /// The popup's position at the point, moved so the whole popup stays on the monitor.
    pub(crate) fn clamp_window_to_monitor(
        window: &WebviewWindow,
        monitor: &Monitor,
        x: i32,
        y: i32,
    ) -> PhysicalPosition<i32> {
        let win_size = window.outer_size().unwrap_or(PhysicalSize::new(360, 480));
        let m_pos = monitor.position();
        let m_size = monitor.size();

        let max_x = m_pos.x + m_size.width as i32 - win_size.width as i32;
        let max_y = m_pos.y + m_size.height as i32 - win_size.height as i32;

        // Clamp with 10px padding
        let safe_x = x.clamp(m_pos.x + 10, max_x - 10);
        let safe_y = y.clamp(m_pos.y + 10, max_y - 10);

        PhysicalPosition::new(safe_x, safe_y)
    }

    /// The pointer position: from Tauri, else xdotool, else X11 directly.
    pub(crate) fn get_cursor_position(window: &WebviewWindow) -> Option<(i32, i32)> {
        if let Ok(pos) = window.cursor_position() {
            return Some((pos.x as i32, pos.y as i32));
        }

        {
            if let Some(p) = Self::get_cursor_xdotool() {
                return Some(p);
            }
            if let Some(p) = Self::get_cursor_x11() {
                return Some(p);
            }
        }

        None
    }

    /// The pointer position from `xdotool getmouselocation`.
    pub(crate) fn get_cursor_xdotool() -> Option<(i32, i32)> {
        let output = std::process::Command::new("xdotool")
            .args(["getmouselocation", "--shell"])
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let s = String::from_utf8_lossy(&output.stdout);
        let (mut x, mut y) = (None, None);
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("X=") {
                x = v.parse().ok();
            }
            if let Some(v) = line.strip_prefix("Y=") {
                y = v.parse().ok();
            }
        }
        x.zip(y)
    }

    /// The pointer position from an X11 `QueryPointer`.
    pub(crate) fn get_cursor_x11() -> Option<(i32, i32)> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        let (conn, n) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(n)?.root;
        let r = conn.query_pointer(root).ok()?.reply().ok()?;
        Some((r.root_x as i32, r.root_y as i32))
    }
}

// --- Settings Window Controller ---

/// Opens the Settings window.
pub(crate) struct SettingsController;

impl SettingsController {
    /// Shows the settings window, recreating it if somehow destroyed
    pub fn show(app: &AppHandle) {
        use tauri::{WebviewUrl, WebviewWindowBuilder};

        match app.get_webview_window("settings") {
            Some(window) => {
                let _ = window.show();
                // On Wayland, avoid window.set_focus() as it triggers Mutter's Focus Stealing Prevention toast.
                #[cfg(not(target_os = "linux"))]
                let _ = window.set_focus();
                #[cfg(target_os = "linux")]
                {
                    if !is_wayland() {
                        let _ = window.set_focus();
                    } else if let Ok(gtk_window) = window.gtk_window() {
                        use gtk::prelude::*;
                        gtk_window.present();
                    }
                }
            }
            None => {
                // Fallback: recreate the window if it was somehow destroyed
                eprintln!(
                    "[SettingsController] Settings window missing, recreating as fallback..."
                );

                match WebviewWindowBuilder::new(
                    app,
                    "settings",
                    WebviewUrl::App("index.html".into()),
                )
                .title(format!("Settings - {}", DISPLAY_NAME))
                .inner_size(480.0, 520.0)
                .resizable(false)
                .decorations(true)
                .transparent(false)
                .visible(true)
                .skip_taskbar(false)
                .always_on_top(false)
                .center()
                .focused(true)
                .build()
                {
                    Ok(_) => {
                        println!("[SettingsController] Settings window recreated successfully")
                    }
                    Err(e) => eprintln!("[SettingsController] Failed to recreate window: {}", e),
                }
            }
        }
    }
}
