//! `win11clip-bin`: parses the command line, sets up the single instance, tray, windows and
//! background threads, and registers the Tauri commands. The pieces live in `src/app/`; the
//! library (`src/lib.rs`) holds everything that does not need the running app.

// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, State, WebviewWindow,
    WindowEvent,
};
use win11clip_lib::adaptive_dock;
use win11clip_lib::app_id::{APP_ID, COMMAND_NAME, DATA_DIR_NAME, DISPLAY_NAME};
use win11clip_lib::autostart_manager;
use win11clip_lib::clipboard_manager::{ClipboardContent, ClipboardItem, ClipboardManager};
use win11clip_lib::clipsync_feed::{self, Feed, Kind as FeedKind};
use win11clip_lib::clipsync_link;
use win11clip_lib::clipsync_notify::{self, Item as PendingPaste};
use win11clip_lib::emoji_manager::{EmojiManager, EmojiUsage};
use win11clip_lib::focus_manager::x11_robust_activate;
use win11clip_lib::focus_manager::{
    gnome_extension_force_pin, restore_focused_window, save_focused_window,
    wayland_activate_window_id, wayland_clear_saved_window_id, wayland_get_clipboard_window_id,
    wayland_get_saved_window_id, wayland_popup_has_focus, wayland_save_focused_window_id,
    wayland_set_keep_above,
};
use win11clip_lib::input_simulator::simulate_paste_keystroke;
use win11clip_lib::keep_open;
use win11clip_lib::permission_checker;
use win11clip_lib::rendering_env;
use win11clip_lib::send_outcome::{self, SendOutcome};
use win11clip_lib::session::is_wayland;
use win11clip_lib::shortcut_manager;
use win11clip_lib::show_debug;
use win11clip_lib::theme_manager::{self, ThemeInfo};
use win11clip_lib::user_settings::{UserSettings, UserSettingsManager};
use win11clip_lib::window_position::resolve_window_position;

/// Global flag to track if we started in background mode
/// This is used to block the initial window show
static STARTED_IN_BACKGROUND: AtomicBool = AtomicBool::new(false);

/// Global flag indicating whether the initial show is allowed
/// While false, background mode will still hide the window on focus
/// After the first user toggle, this is set to true to allow normal show/hide behavior
static INITIAL_SHOW_ALLOWED: AtomicBool = AtomicBool::new(false);

/// Guard flag set while a single-instance IPC tab-switch is in flight.
/// Prevents the focus-loss handler from hiding the window during the brief
/// moment the second Tauri process steals compositor focus.
static IPC_TAB_SWITCH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

/// Guard flag set while keep-open emoji paste is temporarily yielding focus to the target editor.
static KEEP_OPEN_PASTE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

/// Application state shared across all handlers
pub struct AppState {
    clipboard_manager: Arc<Mutex<ClipboardManager>>,
    emoji_manager: Arc<Mutex<EmojiManager>>,
    is_mouse_inside: Arc<AtomicBool>,
    /// Serializes the complete clipboard/focus/input transaction. Locking only
    /// the virtual device still allows two commands to swap clipboard content
    /// before either chord is emitted.
    paste_gate: tokio::sync::Mutex<()>,
    /// What clipsync's status feed says (clipsync_feed.rs).
    clipsync_feed: Arc<Mutex<Feed>>,
}

/// Linked to clipsync and "Show clipsync activity" on (`UserSettings::follows_clipsync_feed`),
/// kept here so the feed thread need not read the file.
static CLIPSYNC_FEED_ON: AtomicBool = AtomicBool::new(true);

mod app;
use app::image_protocol;
// The app modules see main.rs's imports, flags and AppState through their `use crate::*`.
use app::commands::*;
use app::paste::*;
use app::reveal::popup_painted;
use app::show_gate::*;
use app::watchers::*;
use app::window::*;

// --- Main ---

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    #[cfg(target_os = "linux")]
    {
        // GTK takes the Wayland app id (and X11 class) from the program name; spawn-at finds the
        // popup by it, so it has to be the same id the shortcuts pass with -c.
        gtk::glib::set_prgname(Some(win11clip_lib::app_id::APP_ID));
        // Only the human-readable name; it does not change the app id.
        gtk::glib::set_application_name(DISPLAY_NAME);
    }

    let args: Vec<String> = std::env::args().collect();

    // One clipboard handle for the app's whole life. On X11 arboard stops offering what the app
    // wrote once its last handle is gone, unless a clipboard manager takes it over. GNOME's keeps
    // the plain text only, so rich text pasted as plain (Win11Clip B22); a bare X server has none,
    // so a paste or a restored clipboard could vanish (Win11Clip B31).
    let _clipboard_keeper = arboard::Clipboard::new()
        .map_err(|e| eprintln!("[Clipboard] Cannot hold the clipboard open: {e}"))
        .ok();

    // Handle --version / -v
    if args.iter().any(|arg| arg == "--version" || arg == "-v") {
        println!("{} {}", COMMAND_NAME, VERSION);
        return;
    }

    // Handle --help / -h
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{} {}", COMMAND_NAME, VERSION);
        println!();
        println!("USAGE:");
        println!("    {} [OPTIONS]", COMMAND_NAME);
        println!();
        println!("OPTIONS:");
        println!("    -h, --help       Show this help message");
        println!("    -v, --version    Show version information");
        println!("        --background Start minimized to system tray (for autostart)");
        println!("        --settings   Open settings window on startup");
        println!("        --clipboard  Open with clipboard history tab selected");
        println!("        --emoji      Open with emoji picker tab selected");
        println!("        --kaomoji    Open with kaomoji picker tab selected");
        println!("        --symbols    Open with symbols picker tab selected");
        println!();
        println!("SHORTCUTS:");
        println!("    Super+V          Open clipboard history");
        println!("    Super+.          Open emoji picker");
        println!("    Ctrl+Alt+V       Alternative shortcut");
        return;
    }

    // The webview's storage lives in a folder named after the app id; bring the old one along.
    win11clip_lib::app_id::migrate_legacy_webview_data();
    // The app's own data, config and cache folders were named after its old name; copy them once,
    // before settings, history or the first-run flag are read.
    win11clip_lib::legacy_data::migrate();

    // MUST run before Tauri / WebKit init – detects NVIDIA & AppImage and
    // sets WEBKIT_DISABLE_DMABUF_RENDERER=1 when needed.
    rendering_env::init();

    // Check if --background flag is present (start minimized to tray)
    let start_in_background = args.iter().any(|arg| arg == "--background");
    if start_in_background {
        println!("[Startup] Starting in background mode (system tray only)");
        STARTED_IN_BACKGROUND.store(true, Ordering::SeqCst);
    }

    // Check if --settings flag is present (for first instance startup)
    let open_settings_on_start = args.iter().any(|arg| arg == "--settings");

    // The tab requested on a cold start (--clipboard/--emoji/--kaomoji/--symbols) is not
    // emitted from here: the frontend reads it synchronously through the get_startup_tab
    // command while mounting, so the first frame it paints is already the right tab.
    // Emitting it after a delay (as this used to) made the window show the default
    // clipboard tab first and jump to the requested one.

    // Clone for use in setup closure
    let start_in_background_clone = start_in_background;

    win11clip_lib::session::init();

    let is_mouse_inside = Arc::new(AtomicBool::new(false));
    let base_dir = dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join(DATA_DIR_NAME);

    // Ensure base directory exists
    if let Err(e) = std::fs::create_dir_all(&base_dir) {
        eprintln!("Failed to create base directory: {}", e);
    }

    let history_path = base_dir.join("history.json");

    // Load user settings to get max_history_size
    let user_settings = UserSettingsManager::new().load();
    // Loaded in `setup`, which only the first instance reaches: every Super+V runs this far in
    // a helper process, which must not read, move or delete anything of the history.
    let clipboard_manager = Arc::new(Mutex::new(ClipboardManager::unloaded(
        history_path,
        user_settings.max_history_size,
    )));
    clipboard_manager
        .lock()
        .set_keep_formatting(user_settings.keep_formatting_on_paste);
    let images = clipboard_manager.lock().images().clone();

    let emoji_manager = Arc::new(Mutex::new(EmojiManager::new(base_dir.clone())));

    CLIPSYNC_FEED_ON.store(user_settings.follows_clipsync_feed(), Ordering::SeqCst);
    let clipsync_feed = Arc::new(Mutex::new(Feed::default()));

    tauri::Builder::default()
        // The list's pictures, read from the image store when a row shows them.
        .register_uri_scheme_protocol(image_protocol::SCHEME, move |_context, request| {
            image_protocol::respond(&images, request.uri().path())
        })
        .plugin(tauri_plugin_shell::init())
        // Global shortcut plugin for cross-platform hotkeys
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // Single Instance Plugin: When user triggers shortcut and app is already running,
        // the OS launches a new instance which signals the existing one to toggle
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // Set the IPC flag so the focus-loss handler won't race-hide the window.
            IPC_TAB_SWITCH_IN_PROGRESS.store(true, Ordering::SeqCst);

            if argv.iter().any(|arg| arg == "--settings") {
                println!(
                    "[SingleInstance] --settings flag: opening settings window"
                );
                IPC_TAB_SWITCH_IN_PROGRESS.store(false, Ordering::SeqCst);
                SettingsController::show(app);
            } else if argv.iter().any(|arg| arg == "--clipboard") {
                println!(
                    "[SingleInstance] --clipboard flag: switching to clipboard tab in-place"
                );
                // show_tab owns IPC_TAB_SWITCH_IN_PROGRESS now: it is cleared after the
                // window has been shown (or immediately when it is already visible).
                WindowController::show_tab(app, "clipboard");
            } else if argv.iter().any(|arg| arg == "--emoji") {
                println!(
                    "[SingleInstance] --emoji flag: switching to emoji tab in-place"
                );
                WindowController::show_tab(app, "emoji");
            } else if argv.iter().any(|arg| arg == "--kaomoji") {
                println!(
                    "[SingleInstance] --kaomoji flag: switching to kaomoji tab in-place"
                );
                WindowController::show_tab(app, "kaomoji");
            } else if argv.iter().any(|arg| arg == "--symbols") {
                println!(
                    "[SingleInstance] --symbols flag: switching to symbols tab in-place"
                );
                WindowController::show_tab(app, "symbols");
            } else {
                IPC_TAB_SWITCH_IN_PROGRESS.store(false, Ordering::SeqCst);
                println!("[SingleInstance] No tab flag: toggling window");
                WindowController::toggle(app);
            }
        }))
        .manage(AppState {
            clipboard_manager: clipboard_manager.clone(),
            emoji_manager: emoji_manager.clone(),
            is_mouse_inside: is_mouse_inside.clone(),
            paste_gate: tokio::sync::Mutex::new(()),
            clipsync_feed: clipsync_feed.clone(),
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "setup" {
                    // Check if setup was effectively finished.
                    // If the user clicked "Start Using", `finish_setup` would have been called.
                    // `finish_setup` calls `mark_first_run_complete`.
                    if win11clip_lib::permission_checker::is_first_run() {
                         println!("[Setup] Setup window closed without completion. Exiting app.");
                         window.app_handle().exit(0);
                    }
                }
            }
        })
        .setup(move |app| {
            let app_handle = app.handle().clone();

            // Only the first instance gets here, and no command can be handled before
            // `setup` returns: the history is read now.
            clipboard_manager.lock().load();

            // This runs only for the primary instance, after the
            // single-instance plugin has rejected shortcut helper processes.
            // Starting it earlier would hotplug a temporary keyboard every
            // time the desktop launches the shortcut command.
            win11clip_lib::input_simulator::init();
            win11clip_lib::paste_sync::init();

            // FIRST THING: If started in background mode, immediately hide the main window
            // This runs before anything else to prevent the window from appearing
            if start_in_background_clone {
                if let Some(main_window) = app.get_webview_window("main") {
                    let _ = main_window.hide();
                    println!("[Setup] Immediately hiding main window for background mode");
                }
            }

            // Auto-migrate old autostart entries to use the wrapper script
            // This fixes existing installations where autostart points to the binary directly
            match autostart_manager::autostart_migrate() {
                Ok(true) => println!("[Setup] Migrated autostart entry to use wrapper script"),
                Ok(false) => {} // No migration needed
                Err(e) => eprintln!("[Setup] Failed to migrate autostart: {}", e),
            }

            // Start at login is on unless the user switched it off: bring a missing entry back
            let start_at_login_wanted = UserSettingsManager::new().load().start_at_login_wanted();
            if let Err(e) = autostart_manager::ensure_autostart(start_at_login_wanted) {
                eprintln!("[Setup] Failed to restore the autostart entry: {}", e);
            }

            // Ensure spawn-at auto-update on login entry is configured
            let _ = autostart_manager::ensure_spawn_at_autoupdate();

            // Register Adaptive Dock bypass state if installed or applicable
            win11clip_lib::adaptive_dock::register_bypass_if_applicable();

            // Run asynchronous background spawn-at update check on startup
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                let output = std::process::Command::new("sh")
                    .arg("-c")
                    .arg("spawn-at update --headless || ~/.local/bin/spawn-at update --headless || /usr/local/bin/spawn-at update --headless")
                    .output();
                if let Ok(out) = output {
                    let msg = String::from_utf8_lossy(&out.stdout);
                    if !msg.is_empty() {
                        println!("[spawn-at] {}", msg.trim());
                    }
                }
            });

            let show = MenuItem::with_id(app, "show", "Show Clipboard", true, None::<&str>)?;
            let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &settings, &quit])?;



            // Get temp directory for tray icon (avoids permission issues with XDG_RUNTIME_DIR)
            let temp_dir = std::env::temp_dir().join(DATA_DIR_NAME);
            std::fs::create_dir_all(&temp_dir).ok();

            // Initial Dynamic Icon Setup
            let settings_manager = UserSettingsManager::new();
            let settings = settings_manager.load();

            // Initialize atomic flag for the listener loop
            theme_manager::update_dynamic_tray_flag(settings.enable_dynamic_tray_icon);

            let (icon, use_template_icon) = theme_manager::initial_tray_icon(&settings);

            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .icon_as_template(use_template_icon)
                .tooltip(DISPLAY_NAME)
                .temp_dir_path(temp_dir)
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "quit" => app.exit(0),
                    "show" => WindowController::toggle(app),
                    "settings" => SettingsController::show(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        WindowController::toggle(tray.app_handle());
                    }
                })
                .build(app)?;

            // Update icon asynchronously if dynamic is enabled (to fix the initial default icon)
            if settings.enable_dynamic_tray_icon {
                 let app_handle_bg = app.handle().clone();
                 let settings_bg = settings.clone();
                 tauri::async_runtime::spawn(async move {
                    theme_manager::refresh_tray_icon(&app_handle_bg, &settings_bg).await;
                 });
            }

            // Verify that settings window was created from config
            if app.get_webview_window("settings").is_none() {
                eprintln!("[Setup] FATAL: Settings window missing from config");
            } else {
                println!("[Setup] Settings window created successfully from config");
            }

            // Window Event Handlers (Focus & Move)
            let main_window = app.get_webview_window("main").unwrap();
            // The old tab must not show for a moment when the popup comes back (reveal.rs).
            app::reveal::install(&main_window);
            let w_clone = main_window.clone();
            let app_handle_for_event = app_handle.clone();

            main_window.on_window_event(move |event| match event {
                // Block any window show attempts when started in background mode
                WindowEvent::Focused(true) => {
                    let started_in_background = STARTED_IN_BACKGROUND.load(Ordering::SeqCst);
                    let initial_show_allowed = INITIAL_SHOW_ALLOWED.load(Ordering::SeqCst);

                    if started_in_background && !initial_show_allowed {
                        println!("[WindowController] Background mode: intercepted focus, hiding window");
                        let _ = w_clone.hide();
                    } else if is_wayland() && UserSettingsManager::new().load().always_on_top {
                        // The window the app opens with at launch is shown by GTK, not by
                        // position_and_show, so it would otherwise never be raised above others.
                        std::thread::spawn(|| {
                            for _ in 0..15 {
                                std::thread::sleep(std::time::Duration::from_millis(40));
                                if let Ok(cb_id) = wayland_get_clipboard_window_id() {
                                    let _ = wayland_set_keep_above(cb_id, true);
                                    break;
                                }
                            }
                        });
                    }
                }
                WindowEvent::Focused(false) => {
                    // Skip hide if an IPC tab-switch command is in flight.
                    if IPC_TAB_SWITCH_IN_PROGRESS.load(Ordering::SeqCst) {
                        return;
                    }

                    // Skip hide if a keep-open paste (multi-emoji) is temporarily handing focus to target.
                    if KEEP_OPEN_PASTE_IN_PROGRESS.load(Ordering::SeqCst) {
                        return;
                    }

                    // Don't hide if settings window is visible (for live preview)
                    if let Some(settings_window) =
                        app_handle_for_event.get_webview_window("settings")
                    {
                        if settings_window.is_visible().unwrap_or(false) {
                            return;
                        }
                    }

                    // The page thinks the pointer is over the popup (a click inside, a drag).
                    // WebKit does not always send it a mouseleave, so on Wayland the shell is
                    // asked shortly after where focus went: to another window means a click
                    // elsewhere, so hide (Win11Clip B30: the popup used to stay open). During a
                    // drag the shell keeps the popup as its focus window, so it stays.
                    let state = w_clone.state::<AppState>();
                    if state.is_mouse_inside.load(Ordering::Relaxed) {
                        if is_wayland() {
                            let window = w_clone.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(40));
                                if IPC_TAB_SWITCH_IN_PROGRESS.load(Ordering::SeqCst)
                                    || KEEP_OPEN_PASTE_IN_PROGRESS.load(Ordering::SeqCst)
                                    || window.is_focused().unwrap_or(true)
                                {
                                    return;
                                }
                                if wayland_popup_has_focus() == Some(false) {
                                    if let Some(state) = window.try_state::<AppState>() {
                                        state.is_mouse_inside.store(false, Ordering::Relaxed);
                                    }
                                    let _ = window.hide();
                                }
                            });
                        }
                        return;
                    }

                    let _ = w_clone.hide();
                }

                _ => {}
            });

            start_clipboard_watcher(
                app_handle.clone(),
                clipboard_manager.clone(),
                clipsync_feed.clone(),
            );
            start_clipsync_feed(
                app_handle.clone(),
                clipsync_feed.clone(),
                clipboard_manager.clone(),
            );
            start_thumbnail_backfill(app_handle.clone(), clipboard_manager.clone());

            // Start theme change listener (D-Bus event-based, more efficient than polling)
            {
                let app_handle_for_theme = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) =
                        theme_manager::start_theme_listener(app_handle_for_theme).await
                    {
                        eprintln!("[ThemeManager] Failed to start theme listener: {}", e);
                    }
                });
            }

            // If --settings flag was passed on first startup, open the settings window
            if open_settings_on_start {
                SettingsController::show(&app_handle);
            }

            // Cold-start tab flags are handled by get_startup_tab: the frontend calls it
            // while mounting and renders that tab on its first paint. See the comment
            // where the flags used to be parsed above.

            // If --background flag was passed, ensure the main window stays hidden
            // This is the primary mechanism for starting minimized to tray
            // Background mode: spawn enforcer thread as fallback
            // This catches cases where something shows the window after our initial hide
            if start_in_background_clone {
                if let Some(main_window) = app.get_webview_window("main") {
                    // Spawn a background task that keeps checking and hiding the window
                    // for the first few seconds, in case something shows it after we hide it
                    let window_clone = main_window.clone();
                    std::thread::spawn(move || {
                        for i in 0..10 {
                            std::thread::sleep(std::time::Duration::from_millis(200));

                            // User has already triggered a toggle, stop blocking
                            if INITIAL_SHOW_ALLOWED.load(Ordering::SeqCst) {
                                break;
                            }

                            // Check if window still exists and is visible, then hide it
                            // Use unwrap_or(false) to safely handle cases where window was destroyed
                            match window_clone.is_visible() {
                                Ok(true) => {
                                    println!("[Startup] Background enforcer #{}: window was visible, hiding again", i + 1);
                                    let _ = window_clone.hide();
                                }
                                Ok(false) => {} // Window exists but is hidden, nothing to do
                                Err(_) => break, // Window was destroyed, stop the enforcer
                            }
                        }
                        println!("[Startup] Background enforcer finished");
                    });
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_history,
            clear_history,
            delete_item,
            toggle_pin,
            paste_item,
            paste_text,
            picker_keys_reached_popup,
            popup_painted,
            get_clipsync_view,
            dismiss_clipsync_pending,
            send_item_to_devices,
            get_clipsync_link,
            set_clipsync_link,
            start_clipsync_and_link,
            open_clipsync_setup,
            get_recent_emojis,
            finish_setup, // Register the new command
            set_mouse_state,
            get_startup_tab,
            notify_tab_applied,
            debug_log,
            get_user_settings,
            set_user_settings,
            set_start_at_login,
            get_system_theme,
            is_theme_listener_active,
            set_window_always_on_top,
            permission_checker::check_permissions,
            permission_checker::fix_permissions_now,
            permission_checker::is_first_run,
            permission_checker::mark_first_run_complete,
            permission_checker::reset_first_run,
            shortcut_manager::register_de_shortcut,
            shortcut_manager::check_shortcut_tools,
            shortcut_manager::detect_conflicts,
            shortcut_manager::resolve_conflicts,
            autostart_manager::autostart_enable,
            autostart_manager::autostart_disable,
            autostart_manager::autostart_is_enabled,
            autostart_manager::autostart_migrate,
            rendering_env::get_rendering_environment,
            adaptive_dock::register_adaptive_dock_bypass,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
