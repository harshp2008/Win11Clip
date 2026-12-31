//! Win11Clip's library: everything the app does that does not need the running Tauri app.
//! `main.rs` and `src/app/` (the binary) build the windows and call into these modules.
//!
//! - History and the clipboard: `clipboard_manager` (history store, reading and writing the
//!   system clipboard), `image_store` (the history's pictures, as files), `thumbnail` (their
//!   small copies), `clipboard_image` and `x11_image` (writing a picture of any size to the
//!   clipboard), `clipboard_formats` (what the clipboard offers), `emoji_manager` (recently used emojis), `user_settings`
//!   (`user_settings.json`), `legacy_data` (one-time copy of the old name's data)
//! - The paste path: `focus_manager` (remember and give back the target window; X11 and GNOME
//!   Wayland via window-calls), `paste_sync` (X11 focus barriers), `input_simulator` (the
//!   Ctrl+V keystroke), `keep_open` (paste from a picker without closing the popup),
//!   `permission_checker` (uinput access)
//! - clipsync: `clipsync_notify` (tell clipsync a change is a paste, Send to devices),
//!   `clipsync_feed` (devices and incoming images from clipsync's status feed),
//!   `send_outcome` (what the popup says after Send to devices)
//! - Desktop integration: `shortcut_manager` (Super+V and friends on every desktop),
//!   `ibus_hotkey` (IBus's Super+. clash), `autostart_manager` (start at login),
//!   `adaptive_dock`, `theme_manager` (dark or light, tray icon), `rendering_env`
//!   (transparency support), `window_position` (popup placement on Wayland), `session`
//!   (Wayland or X11)
//! - Names and paths: `app_id` (every name the app is known by), `spawn_at_path`
//! - Debugging: `show_debug` (`W11C_SHOW_DEBUG=1` timing log)

pub mod adaptive_dock;
pub mod app_id;
pub mod autostart_manager;
pub mod clipboard_formats;
pub mod clipboard_image;
pub mod clipboard_manager;
pub mod clipsync_feed;
pub mod clipsync_link;
pub mod clipsync_notify;
pub mod emoji_manager;
pub mod focus_manager;
pub mod ibus_hotkey;
pub mod image_store;
pub mod input_simulator;
pub mod keep_open;
pub mod legacy_data;
pub mod paste_sync;
pub mod permission_checker;
pub mod pick_restore;
pub mod rendering_env;
pub mod send_outcome;
pub mod session;
pub mod shortcut_manager;
pub mod show_debug;
pub mod spawn_at_path;
pub mod theme_manager;
pub mod thumbnail;
pub mod tile_order;
pub mod user_settings;
pub mod window_position;
pub mod x11_image;
