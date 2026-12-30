//! Background threads started in `main()`: the clipboard watcher (new items into history) and
//! the clipsync status feed.

use crate::*;

/// Follows clipsync's status feed and tells the windows when it changes (clipsync_feed.rs).
/// Late credits (a device named after its item was added) are stored with the items.
pub(crate) fn start_clipsync_feed(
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
                log_tiles(&view);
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
pub(crate) fn claim_source(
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
        let view = feed.view();
        log_tiles(&view);
        let _ = app.emit("clipsync-feed", view);
    }
    source
}

/// Logs the placeholder tiles when their count changes (counts only, no content). The live
/// check (scripts/clipsync-live, `--slow`) times these lines.
fn log_tiles(view: &clipsync_feed::View) {
    static LAST: parking_lot::Mutex<(usize, usize)> = parking_lot::const_mutex((0, 0));
    let arriving = view
        .pending
        .iter()
        .filter(|p| p.state == clipsync_feed::State::Arriving)
        .count();
    let tiles = (arriving, view.pending.len() - arriving);
    let mut last = LAST.lock();
    if *last != tiles {
        *last = tiles;
        println!("[clipsync] placeholders: {} arriving, {} failed", tiles.0, tiles.1);
    }
}

/// Polls the system clipboard and adds new text, rich text and images to the history (skipping
/// what Win11Clip itself just pasted).
pub(crate) fn start_clipboard_watcher(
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
