//! The Tauri commands the popup, Settings and the Setup Wizard call with `invoke(...)`.
//! They are registered in `main()`'s `generate_handler!` list; their argument names are
//! checked against the frontend by `tests/ipc_args.rs`.

use crate::*;

/// What clipsync's feed shows now: devices and incoming-image placeholders.
#[tauri::command]
pub(crate) fn get_clipsync_view(state: State<'_, AppState>) -> clipsync_feed::View {
    state.clipsync_feed.lock().view()
}

/// Closes an incoming-image placeholder (or its failure).
#[tauri::command]
pub(crate) fn dismiss_clipsync_pending(app: AppHandle, state: State<'_, AppState>, id: u64) {
    let mut feed = state.clipsync_feed.lock();
    if feed.dismiss(id) {
        let _ = app.emit("clipsync-feed", feed.view());
    }
}

/// "Send to devices": puts the item on the clipboard and asks clipsync to send it.
/// Never fails: every result, clipsync's answer or an error on the way, comes back in plain
/// words with a state for the row's icon ([`send_outcome::describe`]).
#[tauri::command]
pub(crate) async fn send_item_to_devices(
    state: State<'_, AppState>,
    id: String,
) -> Result<SendOutcome, String> {
    let result = send_item(&state, id).await;
    println!("[clipsync] send to devices: {result:?}");
    let view = state.clipsync_feed.lock().view();
    let outcome = send_outcome::describe(&result, &view);
    println!(
        "[clipsync] send to devices, shown: {:?} {}",
        outcome.state, outcome.text
    );
    Ok(outcome)
}

/// [`send_item_to_devices`]'s work: clipsync's answer (`sent`), or why nothing was sent.
async fn send_item(state: &State<'_, AppState>, id: String) -> Result<String, String> {
    if !UserSettingsManager::new().load().is_clipsync_linked() {
        return Err("Win11Clip is not linked to clipsync".into());
    }
    let _paste_guard = state.paste_gate.lock().await;
    let socket = clipsync_feed::socket_path().ok_or("clipsync is not running")?;
    let (item, pending) = {
        let manager = state.clipboard_manager.lock();
        let item = manager
            .get_item(&id)
            .cloned()
            .ok_or("that item is no longer in the history")?;
        let pending = pending_paste(&manager, &item)?;
        (item, pending)
    };
    let manager = state.clipboard_manager.clone();
    // The item stays where it is in the list: the popup stays open, and moving it to the top
    // would move every row under the pointer (Send flow B; a paste hides the popup first).
    tauri::async_runtime::spawn_blocking(move || {
        clipsync_notify::send_again_now(&socket, pending, || {
            manager
                .lock()
                .put_item_on_clipboard(&item)
                .map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What writing `item` to the clipboard will put there, for clipsync.
fn pending_paste(manager: &ClipboardManager, item: &ClipboardItem) -> Result<PendingPaste, String> {
    Ok(match &item.content {
        ClipboardContent::Text(text) => PendingPaste::Text(text.clone()),
        ClipboardContent::RichText { plain, .. } => PendingPaste::Text(plain.clone()),
        ClipboardContent::Image { .. } => PendingPaste::Image(manager.image_png(item)?),
    })
}

/// The whole clipboard history, pinned items included, newest first.
#[tauri::command]
pub(crate) fn get_history(state: State<AppState>) -> Vec<ClipboardItem> {
    state.clipboard_manager.lock().get_history()
}

/// "Clear all": removes every item that is not pinned.
#[tauri::command]
pub(crate) fn clear_history(state: State<AppState>) {
    state.clipboard_manager.lock().clear();
}

/// Removes one item from the history.
#[tauri::command]
pub(crate) fn delete_item(state: State<AppState>, id: String) {
    state.clipboard_manager.lock().remove_item(&id);
}

/// Pins or unpins an item; returns it as it is now.
#[tauri::command]
pub(crate) fn toggle_pin(state: State<AppState>, id: String) -> Option<ClipboardItem> {
    let result = state.clipboard_manager.lock().toggle_pin(&id);
    if result.is_none() {
        eprintln!("[toggle_pin] Item with id '{}' not found in history.", id);
    }
    result
}

/// Recently used emojis for the emoji tab.
#[tauri::command]
pub(crate) fn get_recent_emojis(state: State<AppState>) -> Vec<EmojiUsage> {
    state.emoji_manager.lock().get_recent()
}

/// The popup reports whether the pointer is over it (used when focus leaves the popup).
#[tauri::command]
pub(crate) fn set_mouse_state(state: State<AppState>, inside: bool) {
    state.is_mouse_inside.store(inside, Ordering::Relaxed);
}

/// The tab this process was asked to open via its command line flags, if any.
///
/// The frontend calls this while mounting so a cold start renders the requested tab on
/// its first paint instead of showing the clipboard tab and switching 300 ms later.
#[tauri::command]
pub(crate) fn get_startup_tab() -> Option<String> {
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
pub(crate) fn notify_tab_applied() -> bool {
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
pub(crate) fn debug_log(message: String) {
    show_debug::log("frontend handler received", &message);
}

// --- User Settings Commands ---

/// The saved settings (defaults for keys the file lacks).
#[tauri::command]
pub(crate) fn get_user_settings() -> Result<UserSettings, String> {
    let manager = UserSettingsManager::new();
    Ok(manager.load())
}

/// Saves the settings (keeping the start-at-login choice, which only `set_start_at_login` writes),
/// applies the history size, paste formatting, clipsync activity and tray icon, and sends `app-settings-changed` to
/// every window.
#[tauri::command]
pub(crate) fn set_user_settings(
    app: AppHandle,
    state: State<AppState>,
    mut new_settings: UserSettings,
) -> Result<(), String> {
    let manager = UserSettingsManager::new();
    // The start-at-login choice is only written by `set_start_at_login`; a window holding an
    // older copy of the settings must not overwrite it.
    // The same for the clipsync link: only `set_clipsync_link` writes it.
    let stored = manager.load();
    new_settings.start_at_login = stored.start_at_login;
    new_settings.clipsync_linked = stored.clipsync_linked;
    manager.save(&new_settings)?;
    CLIPSYNC_FEED_ON.store(new_settings.follows_clipsync_feed(), Ordering::SeqCst);

    // Update clipboard manager's max history size if it changed
    {
        let mut clipboard_manager = state.clipboard_manager.lock();
        if clipboard_manager.get_max_history_size() != new_settings.max_history_size {
            clipboard_manager.set_max_history_size(new_settings.max_history_size);
        }
        clipboard_manager.set_keep_formatting(new_settings.keep_formatting_on_paste);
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
pub(crate) fn set_start_at_login(app: AppHandle, enabled: bool) -> Result<(), String> {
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

// --- Theme Detection Commands ---

/// Get system color scheme from XDG Desktop Portal (supports COSMIC and other modern DEs)
#[tauri::command]
pub(crate) async fn get_system_theme() -> ThemeInfo {
    theme_manager::get_system_color_scheme().await
}

/// Check if the D-Bus event listener is running for theme changes
#[tauri::command]
pub(crate) fn is_theme_listener_active() -> bool {
    theme_manager::is_event_listener_running()
}

/// Pastes a history item into the window that had focus before the popup; `shift_held` pastes
/// with Ctrl+Shift+V (terminals).
#[tauri::command]
pub(crate) async fn paste_item(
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
            let pending = pending_paste(&state.clipboard_manager.lock(), &item)?;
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

/// Pastes text that is not in the history (an emoji, symbol or kaomoji). The pickers ask to keep
/// the popup open (keep_open.rs): then the pick joins a queue and this returns at once, so
/// picks are taken in click order however fast they come (Win11Clip B34). A sync command, so
/// Tauri runs it on the main thread in the order the page sent the picks.
#[tauri::command]
pub(crate) fn paste_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    item_type: Option<String>,
    // The pickers send `false`: keep the popup open (see keep_open.rs). History pastes and
    // older callers send nothing and close the popup as always.
    hide_window: Option<bool>,
    shift_held: Option<bool>,
) -> Result<(), String> {
    keep_open::trace("pick received");
    let shift = shift_held.unwrap_or(false);
    let keep_open = hide_window == Some(false)
        && is_wayland()
        && UserSettingsManager::new()
            .load()
            .keep_open_after_picker_paste;

    // Record emoji usage.
    if item_type.as_deref() == Some("emoji") {
        state.emoji_manager.lock().record_usage(&text);
    }

    keep_open::trace("pick checked");
    if keep_open {
        app::picks::queue(&app, text, shift);
        return Ok(());
    }

    // The ordinary paste closes the popup; it runs in the background, one at a time.
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let _paste_guard = state.paste_gate.lock().await;
        app::picks::before_picks();
        let result = match app::picks::write_pick(&state, &text) {
            Ok(()) => PasteHelper::execute_paste_pipeline(&app, shift).await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            eprintln!("[paste_text] {error}");
        }
        // The clipboard gets back what it held (Win11Clip B44).
        app::picks::after_picks(&app);
    });
    Ok(())
}

/// The popup received the paste keys of a keep-open paste (a click gave it focus just before
/// them). The worker sends them again (keep_open.rs).
#[tauri::command]
pub(crate) fn picker_keys_reached_popup() {
    keep_open::trace("popup reports it got the keys");
    keep_open::KEYS_REACHED_POPUP.store(true, Ordering::SeqCst);
}

/// Update the main window's always-on-top state live (called from Settings UI).
/// On Wayland: uses window-calls MakeAbove/UnmakeAbove (GTK set_keep_above is
/// ignored by GNOME Mutter for xdg-shell surfaces).
/// On X11: uses GTK/Tauri set_always_on_top.
#[tauri::command]
pub(crate) fn set_window_always_on_top(app: AppHandle, always_on_top: bool) -> Result<(), String> {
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

/// The Setup Wizard's last step: marks the first run done, closes the wizard and tells the popup
/// to stop waiting for it.
#[tauri::command]
pub(crate) async fn finish_setup(app: AppHandle) -> Result<(), String> {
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

/// What Settings shows about clipsync: the link, and whether clipsync runs here, is installed
/// but stopped, or is not installed (clipsync_link.rs).
#[tauri::command]
pub(crate) async fn get_clipsync_link() -> Result<clipsync_link::LinkState, String> {
    let linked = UserSettingsManager::new().load().is_clipsync_linked();
    let found = tauri::async_runtime::spawn_blocking(clipsync_link::detect_here)
        .await
        .map_err(|e| e.to_string())?;
    Ok(clipsync_link::LinkState { linked, found })
}

/// Links (Connect) or unlinks Win11Clip from clipsync: only Win11Clip's own setting changes,
/// clipsync keeps running as it was. Every window hears `app-settings-changed`; the feed
/// connects or goes within a second.
#[tauri::command]
pub(crate) fn set_clipsync_link(app: AppHandle, linked: bool) -> Result<(), String> {
    let manager = UserSettingsManager::new();
    let mut settings = manager.load();
    settings.clipsync_linked = Some(linked);
    manager.save(&settings)?;
    CLIPSYNC_FEED_ON.store(settings.follows_clipsync_feed(), Ordering::SeqCst);
    println!(
        "[Settings] clipsync {}",
        if linked { "linked" } else { "unlinked" }
    );
    app.emit("app-settings-changed", &settings)
        .map_err(|e| format!("Failed to emit settings changed event: {e}"))
}

/// "Start and connect": starts clipsync's user service (the user asked for it in Settings),
/// waits until it answers, then links. Nothing is installed.
#[tauri::command]
pub(crate) async fn start_clipsync_and_link(
    app: AppHandle,
) -> Result<clipsync_link::LinkState, String> {
    let found = tauri::async_runtime::spawn_blocking(clipsync_link::start_and_wait)
        .await
        .map_err(|e| e.to_string())??;
    set_clipsync_link(app, true)?;
    Ok(clipsync_link::LinkState {
        linked: true,
        found,
    })
}

/// Opens clipsync's setup guide in the browser, once the user confirmed it in Settings.
#[tauri::command]
pub(crate) fn open_clipsync_setup() -> Result<(), String> {
    println!("[Settings] opening clipsync's setup guide");
    clipsync_link::open_setup_guide()
}
