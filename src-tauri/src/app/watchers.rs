//! Background threads started in `main()`: the clipboard watcher (new items into history) and
//! the clipsync status feed.

use crate::*;
use win11clip_lib::clipboard_formats;

/// Makes the thumbnails that items from before B43 lack (thumbnail.rs), one item at a time with
/// the history unlocked meanwhile, then saves and tells the list once.
pub(crate) fn start_thumbnail_backfill(
    app: AppHandle,
    clipboard_manager: Arc<Mutex<ClipboardManager>>,
) {
    std::thread::spawn(move || {
        let todo = clipboard_manager.lock().images_without_thumbs();
        if todo.is_empty() {
            return;
        }
        let started = std::time::Instant::now();
        let mut changed = 0;
        for (id, png) in todo {
            let Ok(bytes) = png.bytes() else {
                continue;
            };
            let Some((thumb, alpha)) = win11clip_lib::thumbnail::for_stored(&bytes) else {
                continue;
            };
            if clipboard_manager.lock().set_thumb(&id, thumb, alpha) {
                changed += 1;
            }
        }
        if changed > 0 {
            let mut manager = clipboard_manager.lock();
            manager.save_history();
            let _ = app.emit("history-sync", &manager.get_history());
            println!(
                "[Thumbnails] {changed} old image items got a thumbnail in {} ms",
                started.elapsed().as_millis()
            );
        }
    });
}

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

/// The device a new clipboard item of `kind` came from, if clipsync just delivered one, and
/// the tile it replaces (the item then goes in the tile's place, tile_order.rs). The windows
/// hear of the tile going only once the item is in the history (`tell_tiles`): told before,
/// the rows below would move up and back while a big image is stored.
pub(crate) fn claim_source(
    feed: &Mutex<Feed>,
    kind: FeedKind,
) -> (Option<clipsync_feed::Claimed>, Option<clipsync_feed::View>) {
    let mut feed = feed.lock();
    let shown_before = feed.view().pending.len();
    let source = feed.claim_tile(kind, std::time::Instant::now());
    if let Some(claimed) = &source {
        println!(
            "[clipsync] new {kind:?} item came from {}{}",
            claimed.source.device_id,
            if claimed.slot.is_some() {
                ", in its tile's place"
            } else {
                ""
            }
        );
    }
    let changed = (feed.view().pending.len() != shown_before).then(|| feed.view());
    (source, changed)
}

/// Tells the windows the tiles changed (after the item that replaced one was added).
fn tell_tiles(app: &AppHandle, view: Option<clipsync_feed::View>) {
    if let Some(view) = view {
        log_tiles(&view);
        let _ = app.emit("clipsync-feed", view);
    }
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
        println!(
            "[clipsync] placeholders: {} arriving, {} failed",
            tiles.0, tiles.1
        );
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
        // The clipboard owner the picture was last read from.
        let mut image_read_at: Option<u64> = None;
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

            // Only what the owner offers is asked for (clipboard_formats.rs): asking `xclip`
            // for text while it holds a large picture leaves it answering nobody
            // (Win11Clip B60).
            // Asked first: a change during the reads below is then seen on the next turn.
            let change = clipboard_formats::change_count();
            let formats = clipboard_formats::offered();

            // Text
            if let Some(Ok(text)) =
                clipboard_formats::may_have(formats, |f| f.text).then(|| manager.get_current_text())
            {
                if !text.is_empty() {
                    let text_hash = win11clip_lib::clipboard_manager::calculate_hash(&text);

                    if Some(text_hash) != last_text_hash {
                        last_text_hash = Some(text_hash);
                        last_image_hash = None;

                        // Try to get HTML content for rich text support
                        let html = manager.get_current_html();
                        let (claimed, tiles) = claim_source(&feed, FeedKind::Text);
                        let credited = claimed.as_ref().map(|c| c.source.device_id.clone());
                        manager.set_next_slot(claimed.as_ref().and_then(|c| c.slot.clone()));
                        manager.set_next_source(claimed.map(|c| c.source));

                        if let Some(item) = manager.add_text(text, html) {
                            feed.lock().note_item(
                                &item.id,
                                FeedKind::Text,
                                credited.as_deref(),
                                std::time::Instant::now(),
                            );
                            let _ = app.emit("clipboard-changed", &item);
                        }
                        tell_tiles(&app, tiles);
                    }
                }
            }

            // Image. Not read while the clipboard holds the large picture Win11Clip offers
            // (x11_image.rs): it is known, and reading it twice a second would take it all
            // through the X server each time.
            if win11clip_lib::x11_image::offered().is_some() {
                manager.forget_pasted_image();
            } else if change.is_some() && change == image_read_at {
                // Read already, and nothing was copied since.
            } else if let Some(Ok(Some((image_data, hash)))) =
                clipboard_formats::may_have(formats, |f| f.image)
                    .then(|| manager.get_current_image())
            {
                image_read_at = change;
                if Some(hash) != last_image_hash {
                    last_image_hash = Some(hash);
                    last_text_hash = None;
                    let (claimed, tiles) = claim_source(&feed, FeedKind::Image);
                    let credited = claimed.as_ref().map(|c| c.source.device_id.clone());
                    manager.set_next_slot(claimed.as_ref().and_then(|c| c.slot.clone()));
                    manager.set_next_source(claimed.map(|c| c.source));
                    if let Some(item) = manager.add_image(image_data, hash) {
                        feed.lock().note_item(
                            &item.id,
                            FeedKind::Image,
                            credited.as_deref(),
                            std::time::Instant::now(),
                        );
                        let _ = app.emit("clipboard-changed", &item);
                    }
                    tell_tiles(&app, tiles);
                }
            }
        }
    });
}
