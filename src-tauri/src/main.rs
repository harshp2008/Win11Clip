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
use win11clip_lib::clipsync_notify::{self, Item as PendingPaste};
use win11clip_lib::config_manager::{resolve_window_position, ConfigManager};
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
use win11clip_lib::session::is_wayland;
use win11clip_lib::shortcut_manager;
use win11clip_lib::show_debug;
use win11clip_lib::theme_manager::{self, ThemeInfo};
use win11clip_lib::user_settings::{UserSettings, UserSettingsManager};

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

/// How long a deferred window show waits for the frontend to confirm it painted the
/// requested tab. The popup must never stay hidden if the webview never answers, so
/// after this timeout the window is shown anyway (the old tab may then flash briefly,
/// which only happens if the frontend is wedged or still loading).
const SHOW_TAB_CONFIRM_TIMEOUT: Duration = Duration::from_millis(300);

/// Coordinates a single deferred show of the main window with the frontend.
///
/// The second-instance handler emits `switch-tab` and then has to wait: showing the
/// window immediately makes the compositor present the frame WebKit already painted
/// (the old tab), and the new tab only appears one or more frames later. So the show
/// is armed here, the event is emitted, and the window is shown by the waiting thread
/// once the frontend calls `notify_tab_applied` (or the timeout fires).
struct ShowGate {
    generation: u64,
    pending: Option<(u64, std::sync::mpsc::Sender<()>)>,
}

impl ShowGate {
    const fn new() -> Self {
        Self {
            generation: 0,
            pending: None,
        }
    }

    /// Arms a new deferred show and returns its generation and confirmation receiver.
    fn arm(&mut self) -> (u64, std::sync::mpsc::Receiver<()>) {
        self.generation += 1;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some((self.generation, tx));
        (self.generation, rx)
    }

    /// The frontend says the requested tab is on screen; wake the waiting show.
    fn confirm(&mut self) -> bool {
        match self.pending.take() {
            Some((_generation, tx)) => tx.send(()).is_ok(),
            None => false,
        }
    }

    /// Called by the waiting thread: true when `generation` is still the newest request
    /// (and therefore owns the show), false when a newer request superseded it.
    fn finish(&mut self, generation: u64) -> bool {
        if self.generation == generation {
            self.pending = None;
            true
        } else {
            false
        }
    }
}

static SHOW_GATE: std::sync::Mutex<ShowGate> = std::sync::Mutex::new(ShowGate::new());

/// Application state shared across all handlers
pub struct AppState {
    clipboard_manager: Arc<Mutex<ClipboardManager>>,
    emoji_manager: Arc<Mutex<EmojiManager>>,
    config_manager: Arc<Mutex<ConfigManager>>,
    is_mouse_inside: Arc<AtomicBool>,
    /// Serializes the complete clipboard/focus/input transaction. Locking only
    /// the virtual device still allows two commands to swap clipboard content
    /// before either chord is emitted.
    paste_gate: tokio::sync::Mutex<()>,
    /// What clipsync's status feed says (clipsync_feed.rs).
    clipsync_feed: Arc<Mutex<Feed>>,
}

/// The "Show clipsync activity" setting, kept here so the feed thread need not read the file.
static CLIPSYNC_FEED_ON: AtomicBool = AtomicBool::new(true);

// --- Commands ---

/// What clipsync's feed shows now: devices and incoming-image placeholders.
#[tauri::command]
fn get_clipsync_view(state: State<'_, AppState>) -> clipsync_feed::View {
    state.clipsync_feed.lock().view()
}

/// Closes an incoming-image placeholder (or its failure).
#[tauri::command]
fn dismiss_clipsync_pending(app: AppHandle, state: State<'_, AppState>, id: u64) {
    let mut feed = state.clipsync_feed.lock();
    if feed.dismiss(id) {
        let _ = app.emit("clipsync-feed", feed.view());
    }
}

/// "Send to devices": puts the item on the clipboard and asks clipsync to send it.
/// Returns clipsync's answer, such as `sent`.
#[tauri::command]
async fn send_item_to_devices(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let _paste_guard = state.paste_gate.lock().await;
    let socket = clipsync_feed::socket_path().ok_or("clipsync is not running")?;
    let item = state
        .clipboard_manager
        .lock()
        .get_item(&id)
        .cloned()
        .ok_or("that item is no longer in the history")?;
    let pending = match &item.content {
        ClipboardContent::Text(text) => PendingPaste::Text(text.clone()),
        ClipboardContent::RichText { plain, .. } => PendingPaste::Text(plain.clone()),
        ClipboardContent::Image { base64, .. } => PendingPaste::Image(base64.clone()),
    };
    let manager = state.clipboard_manager.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        clipsync_notify::send_again_now(&socket, pending, || {
            let mut manager = manager.lock();
            manager
                .prepare_item_for_paste(&item)
                .map_err(|e| e.to_string())?;
            let _ = app.emit("history-sync", &manager.get_history());
            Ok(())
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    println!("[clipsync] send to devices: {result:?}");
    result
}

#[tauri::command]
fn get_history(state: State<AppState>) -> Vec<ClipboardItem> {
    state.clipboard_manager.lock().get_history()
}

#[tauri::command]
fn clear_history(state: State<AppState>) {
    state.clipboard_manager.lock().clear();
}

#[tauri::command]
fn delete_item(state: State<AppState>, id: String) {
    state.clipboard_manager.lock().remove_item(&id);
}

#[tauri::command]
fn toggle_pin(state: State<AppState>, id: String) -> Option<ClipboardItem> {
    let result = state.clipboard_manager.lock().toggle_pin(&id);
    if result.is_none() {
        eprintln!("[toggle_pin] Item with id '{}' not found in history.", id);
    }
    result
}

#[tauri::command]
fn get_recent_emojis(state: State<AppState>) -> Vec<EmojiUsage> {
    state.emoji_manager.lock().get_recent()
}

#[tauri::command]
fn set_mouse_state(state: State<AppState>, inside: bool) {
    state.is_mouse_inside.store(inside, Ordering::Relaxed);
}

/// The tab this process was asked to open via its command line flags, if any.
///
/// The frontend calls this while mounting so a cold start renders the requested tab on
/// its first paint instead of showing the clipboard tab and switching 300 ms later.
#[tauri::command]
fn get_startup_tab() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    [
        ("--clipboard", "clipboard"),
        ("--emoji", "emoji"),
        ("--kaomoji", "kaomoji"),
        ("--symbols", "symbols"),
    ]
    .into_iter()
    .find(|(flag, _)| args.iter().any(|arg| arg == flag))
    .map(|(_, tab)| tab.to_string())
}

/// The frontend confirms it has painted the tab requested by the last `switch-tab`
/// event. This releases the deferred single-instance window show, so the window is
/// presented with the new tab already on screen.
#[tauri::command]
fn notify_tab_applied() -> bool {
    let confirmed = SHOW_GATE.lock().unwrap().confirm();
    if confirmed {
        show_debug::log("confirmation received", "notify_tab_applied");
    } else {
        show_debug::log("confirmation ignored", "no deferred show pending");
    }
    println!(
        "[WindowController] Frontend confirmed tab applied (deferred show released: {confirmed})"
    );
    confirmed
}

/// Opt-in timing log forwarded from the frontend (`W11C_SHOW_DEBUG=1` only).
///
/// The frontend calls this from its `switch-tab` handler so the backend log shows
/// when the event reached React. Without the environment variable this is a no-op.
#[tauri::command]
fn debug_log(message: String) {
    show_debug::log("frontend handler received", &message);
}

// --- User Settings Commands ---

#[tauri::command]
fn get_user_settings() -> Result<UserSettings, String> {
    let manager = UserSettingsManager::new();
    Ok(manager.load())
}

#[tauri::command]
fn set_user_settings(
    app: AppHandle,
    state: State<AppState>,
    mut new_settings: UserSettings,
) -> Result<(), String> {
    let manager = UserSettingsManager::new();
    // The start-at-login choice is only written by `set_start_at_login`; a window holding an
    // older copy of the settings must not overwrite it.
    new_settings.start_at_login = manager.load().start_at_login;
    manager.save(&new_settings)?;
    CLIPSYNC_FEED_ON.store(new_settings.show_clipsync_activity, Ordering::SeqCst);

    // Update clipboard manager's max history size if it changed
    {
        let mut clipboard_manager = state.clipboard_manager.lock();
        if clipboard_manager.get_max_history_size() != new_settings.max_history_size {
            clipboard_manager.set_max_history_size(new_settings.max_history_size);
        }
    }

    // Emit event to notify all windows that settings have changed
    app.emit("app-settings-changed", &new_settings)
        .map_err(|e| format!("Failed to emit settings changed event: {}", e))?;

    // Refresh tray icon immediately to reflect possible dynamic setting change
    theme_manager::update_dynamic_tray_flag(new_settings.enable_dynamic_tray_icon);

    let app_for_tray = app.clone();
    let settings_for_tray = new_settings.clone();
    tauri::async_runtime::spawn(async move {
        theme_manager::refresh_tray_icon(&app_for_tray, &settings_for_tray).await;
    });

    Ok(())
}

/// Remembers the "Start at login" choice, then applies it (creates or removes the autostart
/// entry). The choice is saved first so a failing apply still leaves what the user asked for;
/// the error is returned and the caller re-reads the real state with `autostart_is_enabled`.
#[tauri::command]
fn set_start_at_login(app: AppHandle, enabled: bool) -> Result<(), String> {
    let manager = UserSettingsManager::new();
    let mut settings = manager.load();
    settings.start_at_login = Some(enabled);
    manager.save(&settings)?;
    // Let an open Settings window pick up the new choice
    let _ = app.emit("app-settings-changed", &settings);

    if enabled {
        autostart_manager::autostart_enable()
    } else {
        autostart_manager::autostart_disable()
    }
}

#[tauri::command]
fn is_settings_window_visible(app: AppHandle) -> bool {
    app.get_webview_window("settings")
        .map(|w| w.is_visible().unwrap_or(false))
        .unwrap_or(false)
}

// --- Theme Detection Commands ---

/// Get system color scheme from XDG Desktop Portal (supports COSMIC and other modern DEs)
#[tauri::command]
async fn get_system_theme() -> ThemeInfo {
    theme_manager::get_system_color_scheme().await
}

/// Clear the cached theme value (useful when system theme might have changed)
#[tauri::command]
async fn refresh_system_theme() -> ThemeInfo {
    theme_manager::clear_theme_cache().await;
    theme_manager::get_system_color_scheme().await
}

/// Check if the D-Bus event listener is running for theme changes
#[tauri::command]
fn is_theme_listener_active() -> bool {
    theme_manager::is_event_listener_running()
}

#[tauri::command]
async fn paste_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    shift_held: Option<bool>,
) -> Result<(), String> {
    let _paste_guard = state.paste_gate.lock().await;

    // 1. Get Item (Scope lock tightly)
    let item = {
        let manager = state.clipboard_manager.lock();
        manager.get_item(&id).cloned()
    };

    match item {
        Some(item) => {
            // 1. Write cleanly to in-memory clipboard
            let pending = match &item.content {
                ClipboardContent::Text(text) => PendingPaste::Text(text.clone()),
                ClipboardContent::RichText { plain, .. } => PendingPaste::Text(plain.clone()),
                ClipboardContent::Image { base64, .. } => PendingPaste::Image(base64.clone()),
            };
            // clipsync is told first, so that this paste is not sent to other devices.
            clipsync_notify::paste(pending, || {
                let mut manager = state.clipboard_manager.lock();
                manager
                    .prepare_item_for_paste(&item)
                    .map_err(|e| e.to_string())?;
                // Notify frontend of history change (item moved to top)
                let history = manager.get_history();
                let _ = app.emit("history-sync", &history);
                Ok::<(), String>(())
            })?;

            let is_text = matches!(
                item.content,
                ClipboardContent::Text(_) | ClipboardContent::RichText { .. }
            );
            let effective_shift = if is_text {
                shift_held.unwrap_or(false)
            } else {
                false
            };

            PasteHelper::execute_paste_pipeline(&app, effective_shift).await?;
        }
        None => {
            eprintln!(
                "[paste_item] Item with id '{}' not found in history. Syncing frontend...",
                id
            );
            // Emit event to trigger frontend refresh
            let history = state.clipboard_manager.lock().get_history();
            let _ = app.emit("history-sync", &history);
            return Err(format!("Item '{}' not found. History has been synced.", id));
        }
    }
    Ok(())
}

#[tauri::command]
async fn paste_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    item_type: Option<String>,
    // The pickers send `false`: keep the popup open (see keep_open.rs). History pastes and
    // older callers send nothing and close the popup as always.
    hide_window: Option<bool>,
    shift_held: Option<bool>,
) -> Result<(), String> {
    let _paste_guard = state.paste_gate.lock().await;
    let shift = shift_held.unwrap_or(false);
    let keep_open = hide_window == Some(false)
        && is_wayland()
        && UserSettingsManager::new()
            .load()
            .keep_open_after_picker_paste;

    // Record emoji usage.
    if let Some(t) = item_type.as_deref() {
        if t == "emoji" {
            state.emoji_manager.lock().record_usage(&text);
        }
    }

    // 1. Write text cleanly to in-memory clipboard
    clipsync_notify::paste(PendingPaste::Text(text.clone()), || {
        let mut manager = state.clipboard_manager.lock();
        manager.mark_text_as_pasted(&text);
        manager.set_text_robust(&text)
    })?;

    if keep_open {
        let outcome = tauri::async_runtime::spawn_blocking(move || {
            keep_open::paste(
                &mut keep_open::SystemDesk,
                &KEEP_OPEN_PASTE_IN_PROGRESS,
                shift,
            )
        })
        .await
        .map_err(|e| e.to_string())??;
        eprintln!("[KeepOpen] {:?}", outcome);
        if !matches!(outcome, keep_open::Outcome::NotPossible(_)) {
            return Ok(());
        }
    }

    PasteHelper::execute_paste_pipeline(&app, shift).await?;

    Ok(())
}

/// Update the main window's always-on-top state live (called from Settings UI).
/// On Wayland: uses window-calls MakeAbove/UnmakeAbove (GTK set_keep_above is
/// ignored by GNOME Mutter for xdg-shell surfaces).
/// On X11: uses GTK/Tauri set_always_on_top.
#[tauri::command]
fn set_window_always_on_top(app: AppHandle, always_on_top: bool) -> Result<(), String> {
    if is_wayland() {
        match wayland_get_clipboard_window_id() {
            Ok(cb_id) => wayland_set_keep_above(cb_id, always_on_top),
            Err(e) => Err(format!("Could not find clipboard window: {}", e)),
        }
    } else if let Some(window) = app.get_webview_window("main") {
        window
            .set_always_on_top(always_on_top)
            .map_err(|e| format!("set_always_on_top failed: {}", e))
    } else {
        Err("Main window not found".to_string())
    }
}

#[tauri::command]
async fn paste_gif_from_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<(), String> {
    let _paste_guard = state.paste_gate.lock().await;

    // 1. Download (Blocking) - Window stays open to show loading if UI supports it
    let url_clone = url.clone();
    let file_uri = tokio::task::spawn_blocking(move || {
        win11clip_lib::gif_manager::paste_gif_to_clipboard_with_uri(&url_clone)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;

    // 2. Mark as pasted
    if let Some(uri) = file_uri {
        let mut manager = state.clipboard_manager.lock();
        manager.mark_text_as_pasted(&uri);
        if let Some(trimmed) = uri.strip_suffix('\n') {
            manager.mark_text_as_pasted(trimmed);
        }
    }

    // 3. Prepare Environment & Paste
    PasteHelper::execute_paste_pipeline(&app, false).await?;

    Ok(())
}

#[tauri::command]
async fn finish_paste(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _paste_guard = state.paste_gate.lock().await;
    PasteHelper::execute_paste_pipeline(&app, false).await?;
    Ok(())
}

#[tauri::command]
async fn copy_text_to_clipboard(_state: State<'_, AppState>, text: String) -> Result<(), String> {
    // 1. Update Internal Manager (for history consistency, optional but good)
    // Only write to the system clipboard; the history manager is updated by the clipboard watcher if enabled.

    use arboard::Clipboard;
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_text(text).map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
async fn finish_setup(app: AppHandle) -> Result<(), String> {
    // 0. Register Adaptive Dock bypass state if installed or applicable
    win11clip_lib::adaptive_dock::register_bypass_if_applicable();

    // 1. Mark first run as complete (redundant but safe)
    win11clip_lib::permission_checker::mark_first_run_complete().map_err(|e| e.to_string())?;

    // 2. Close setup window
    if let Some(setup_window) = app.get_webview_window("setup") {
        let _ = setup_window.close();
    }

    // 3. Notify user to use shortcut instead of showing main window directly
    // This allows `spawn-at` to properly calculate the mouse cursor coordinates for first launch.
    std::thread::spawn(|| {
        let _ = std::process::Command::new("notify-send")
            .arg("-a")
            .arg(DISPLAY_NAME)
            .arg("-i")
            .arg(APP_ID)
            .arg("Setup Complete")
            .arg(format!("Press Super+V to open {}.", DISPLAY_NAME))
            .output();
    });

    // 4. Emit event to main window to update its state (stop waiting)
    // We emit to all just in case, or specifically to main
    let _ = app.emit("setup_complete", ());

    Ok(())
}

// --- Helper for Paste Logic ---

struct PasteHelper;

impl PasteHelper {
    async fn execute_paste_pipeline(app: &AppHandle, shift_held: bool) -> Result<(), String> {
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

// --- Window Controller (Visibility & Positioning) ---

struct WindowController;

impl WindowController {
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

    pub fn hide(app: &AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            // FLUSH CONFIG TO DISK ON HIDE
            if let Some(state) = app.try_state::<AppState>() {
                if is_wayland() {
                    state.config_manager.lock().sync_to_disk();
                }
            }
            let _ = window.hide();
        }
    }

    fn position_and_show(window: &WebviewWindow, app: &AppHandle, snap_to_cursor: bool) {
        let state = app.state::<AppState>();

        if is_wayland() {
            Self::position_for_wayland(window, &state);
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
    fn x11_activate_window_xdotool() -> Result<(), String> {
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

    fn position_for_wayland(window: &WebviewWindow, state: &State<AppState>) {
        let config = state.config_manager.lock();

        if let Ok(monitors) = window.available_monitors() {
            if !monitors.is_empty() {
                let win_size = window.outer_size().unwrap_or(PhysicalSize::new(360, 480));

                let window_state = config.get_state();
                let pos = resolve_window_position(&window_state, &monitors, win_size);

                let _ = window.set_position(pos);
            }
        }
    }

    fn position_for_non_wayland(window: &WebviewWindow) {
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

    fn find_monitor_containing(window: &WebviewWindow, x: i32, y: i32) -> Option<Monitor> {
        window.available_monitors().ok()?.into_iter().find(|m| {
            let p = m.position();
            let s = m.size();
            x >= p.x && x < (p.x + s.width as i32) && y >= p.y && y < (p.y + s.height as i32)
        })
    }

    fn clamp_window_to_monitor(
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

    fn get_cursor_position(window: &WebviewWindow) -> Option<(i32, i32)> {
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

    fn get_cursor_xdotool() -> Option<(i32, i32)> {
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

    fn get_cursor_x11() -> Option<(i32, i32)> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        let (conn, n) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(n)?.root;
        let r = conn.query_pointer(root).ok()?.reply().ok()?;
        Some((r.root_x as i32, r.root_y as i32))
    }
}

// --- Settings Window Controller ---

struct SettingsController;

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

// --- Window Event Helper ---

fn handle_window_moved_for_wayland(
    window: &WebviewWindow,
    state: &State<AppState>,
    _pos: &PhysicalPosition<i32>,
) {
    if !is_wayland() || !window.is_visible().unwrap_or(false) {
        return;
    }

    let _monitor_name = window
        .current_monitor()
        .ok()
        .flatten()
        .and_then(|m| m.name().map(|n| n.to_string()));

    let _config = state.config_manager.lock();
    // UPDATE MEMORY ONLY (No Disk I/O here)
    // config.update_state(monitor_name, pos.x, pos.y);
}

// --- Background Listeners ---

/// Follows clipsync's status feed and tells the windows when it changes (clipsync_feed.rs).
/// Late credits (a device named after its item was added) are stored with the items.
fn start_clipsync_feed(
    app: AppHandle,
    feed: Arc<Mutex<Feed>>,
    clipboard_manager: Arc<Mutex<ClipboardManager>>,
) {
    std::thread::spawn(move || {
        clipsync_feed::follow(
            clipsync_feed::socket_path,
            || CLIPSYNC_FEED_ON.load(Ordering::SeqCst),
            &feed,
            |mut view| {
                let credits = std::mem::take(&mut view.credits);
                if !credits.is_empty() {
                    let mut manager = clipboard_manager.lock();
                    let mut changed = false;
                    for (id, source) in credits {
                        println!("[clipsync] item came from {} (late)", source.device_id);
                        changed |= manager.set_source(&id, source);
                    }
                    if changed {
                        let _ = app.emit("history-sync", &manager.get_history());
                    }
                }
                let _ = app.emit("clipsync-feed", view);
            },
            || false,
        )
    });
}

/// The device a new clipboard item of `kind` came from, if clipsync just delivered one.
fn claim_source(
    app: &AppHandle,
    feed: &Mutex<Feed>,
    kind: FeedKind,
) -> Option<clipsync_feed::ItemSource> {
    let mut feed = feed.lock();
    let shown_before = feed.view().pending.len();
    let source = feed.claim(kind, std::time::Instant::now());
    if let Some(source) = &source {
        println!(
            "[clipsync] new {kind:?} item came from {}",
            source.device_id
        );
    }
    if feed.view().pending.len() != shown_before {
        let _ = app.emit("clipsync-feed", feed.view());
    }
    source
}

fn start_clipboard_watcher(
    app: AppHandle,
    clipboard_manager: Arc<Mutex<ClipboardManager>>,
    feed: Arc<Mutex<Feed>>,
) {
    std::thread::spawn(move || {
        let mut last_text_hash: Option<u64> = None;
        let mut last_image_hash: Option<u64> = None;
        let mut cleanup_counter = 0;

        loop {
            std::thread::sleep(Duration::from_millis(500));
            cleanup_counter += 1;

            let mut manager = clipboard_manager.lock();

            // Background cleanup every ~30 seconds (60 * 500ms)
            if cleanup_counter >= 60 {
                cleanup_counter = 0;
                let settings = UserSettingsManager::new().load();
                let interval_in_minutes = settings.auto_delete_interval_in_minutes();

                if interval_in_minutes > 0 && manager.cleanup_old_items(interval_in_minutes) {
                    println!("[Watcher] Background cleanup triggered sync");
                    let _ = app.emit("history-cleared", ());
                }
            }

            // Text
            if let Ok(text) = manager.get_current_text() {
                if !text.is_empty() {
                    let text_hash = win11clip_lib::clipboard_manager::calculate_hash(&text);

                    if Some(text_hash) != last_text_hash {
                        last_text_hash = Some(text_hash);
                        last_image_hash = None;

                        // Try to get HTML content for rich text support
                        let html = manager.get_current_html();
                        let source = claim_source(&app, &feed, FeedKind::Text);
                        let credited = source.as_ref().map(|s| s.device_id.clone());
                        manager.set_next_source(source);

                        if let Some(item) = manager.add_text(text, html) {
                            feed.lock().note_item(
                                &item.id,
                                FeedKind::Text,
                                credited.as_deref(),
                                std::time::Instant::now(),
                            );
                            let _ = app.emit("clipboard-changed", &item);
                        }
                    }
                }
            }

            // Image
            if let Ok(Some((image_data, hash))) = manager.get_current_image() {
                if Some(hash) != last_image_hash {
                    last_image_hash = Some(hash);
                    last_text_hash = None;
                    let source = claim_source(&app, &feed, FeedKind::Image);
                    let credited = source.as_ref().map(|s| s.device_id.clone());
                    manager.set_next_source(source);
                    if let Some(item) = manager.add_image(image_data, hash) {
                        feed.lock().note_item(
                            &item.id,
                            FeedKind::Image,
                            credited.as_deref(),
                            std::time::Instant::now(),
                        );
                        let _ = app.emit("clipboard-changed", &item);
                    }
                }
            }
        }
    });
}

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
    let clipboard_manager = Arc::new(Mutex::new(ClipboardManager::new(
        history_path,
        user_settings.max_history_size,
    )));

    let emoji_manager = Arc::new(Mutex::new(EmojiManager::new(base_dir.clone())));

    let config_manager = Arc::new(Mutex::new(ConfigManager::new(base_dir)));

    CLIPSYNC_FEED_ON.store(user_settings.show_clipsync_activity, Ordering::SeqCst);
    let clipsync_feed = Arc::new(Mutex::new(Feed::default()));

    tauri::Builder::default()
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
            config_manager: config_manager.clone(),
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
                                        state.config_manager.lock().sync_to_disk();
                                        state.is_mouse_inside.store(false, Ordering::Relaxed);
                                    }
                                    let _ = window.hide();
                                }
                            });
                        }
                        return;
                    }

                    if is_wayland() {
                        state.config_manager.lock().sync_to_disk();
                    }

                    let _ = w_clone.hide();
                }

                WindowEvent::Moved(pos) => {
                    let state = w_clone.state::<AppState>();
                    handle_window_moved_for_wayland(&w_clone, &state, pos);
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
            get_clipsync_view,
            dismiss_clipsync_pending,
            send_item_to_devices,
            get_recent_emojis,
            paste_gif_from_url,
            finish_paste,
            finish_setup, // Register the new command
            set_mouse_state,
            get_startup_tab,
            notify_tab_applied,
            debug_log,
            get_user_settings,
            set_user_settings,
            set_start_at_login,
            is_settings_window_visible,
            copy_text_to_clipboard,
            get_system_theme,
            refresh_system_theme,
            is_theme_listener_active,
            set_window_always_on_top,
            permission_checker::check_permissions,
            permission_checker::fix_permissions_now,
            permission_checker::is_first_run,
            permission_checker::mark_first_run_complete,
            permission_checker::reset_first_run,
            shortcut_manager::get_desktop_environment,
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
            adaptive_dock::is_adaptive_dock_installed,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod show_gate_tests {
    use super::ShowGate;
    use std::time::Duration;

    /// The normal path: the frontend confirms the tab and the waiting show is released.
    #[test]
    fn confirmation_releases_the_waiting_show() {
        let mut gate = ShowGate::new();
        let (generation, receiver) = gate.arm();

        assert!(gate.confirm());
        assert!(receiver.recv_timeout(Duration::from_millis(100)).is_ok());
        assert!(gate.finish(generation));
    }

    /// If the frontend never confirms, the timeout still lets the show proceed (the
    /// popup must never be left hidden).
    #[test]
    fn timeout_still_allows_the_show() {
        let mut gate = ShowGate::new();
        let (generation, receiver) = gate.arm();

        assert!(receiver.recv_timeout(Duration::from_millis(5)).is_err());
        assert!(gate.finish(generation));
    }

    /// The requested tab can already be the active tab (e.g. Super+. pressed twice on
    /// the emoji tab). The frontend confirms from the event handler whether or not the
    /// tab changed, and the gate must release immediately instead of waiting for the
    /// timeout. The backend has no "did it change" condition, so a confirmation is
    /// always accepted.
    #[test]
    fn confirmation_releases_even_when_the_tab_did_not_change() {
        let mut gate = ShowGate::new();
        let (generation, receiver) = gate.arm();

        // The frontend always calls notify_tab_applied from its switch-tab handler.
        assert!(gate.confirm());
        assert!(receiver.recv_timeout(Duration::from_millis(100)).is_ok());
        assert!(gate.finish(generation));

        // A duplicate confirmation is a harmless no-op.
        assert!(!gate.confirm());
    }

    /// A newer tab request supersedes an older pending show; only the newest request
    /// shows the window, so two triggers cannot present two different tabs.
    #[test]
    fn a_newer_request_supersedes_the_older_show() {
        let mut gate = ShowGate::new();
        let (first, first_receiver) = gate.arm();
        let (second, second_receiver) = gate.arm();

        // The superseded show's sender was dropped, so its wait ends without confirming.
        assert!(first_receiver
            .recv_timeout(Duration::from_millis(5))
            .is_err());
        assert!(!gate.finish(first));

        // The newest request still owns (and performs) the show.
        assert!(gate.confirm());
        assert!(second_receiver
            .recv_timeout(Duration::from_millis(100))
            .is_ok());
        assert!(gate.finish(second));

        // Nothing is left pending afterwards.
        assert!(!gate.confirm());
    }
}
