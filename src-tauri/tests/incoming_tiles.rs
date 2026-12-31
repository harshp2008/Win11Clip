//! Incoming-image tiles (2026-12-31): the item clipsync delivers goes where its tile was, in the
//! sender's order, never to the top past newer rows; tiles are never saved to the history.

mod common;

use arboard::ImageData;
use common::TempDir;
use serde_json::Value;
use std::time::Instant;
use win11clip_lib::clipboard_manager::{calculate_hash, ClipboardManager};
use win11clip_lib::clipsync_feed::{Feed, Kind};
use win11clip_lib::tile_order::{self, TileKey};

fn key(opened_ms: i64, wall: u64, from: &str) -> TileKey {
    TileKey {
        opened_ms,
        order: Some((wall, 0, from.to_owned())),
    }
}

fn texts(manager: &ClipboardManager) -> Vec<String> {
    manager
        .get_history()
        .iter()
        .map(|i| i.preview.clone())
        .collect()
}

fn add(manager: &mut ClipboardManager, text: &str, slot: Option<TileKey>) {
    manager.set_next_slot(slot);
    manager.add_text(text.to_owned(), None).expect("added");
}

#[test]
fn the_shared_cases_hold() {
    let cases: Value =
        serde_json::from_str(include_str!("data/tile_order_cases.json")).expect("cases");
    let parse = |v: &Value| -> TileKey { serde_json::from_value(v.clone()).expect("a key") };
    for case in cases["cases"].as_array().unwrap() {
        let tile = parse(&case["tile"]);
        let items: Vec<(i64, Option<TileKey>)> = case["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| (i["ts"].as_i64().unwrap(), i.get("slot").map(parse)))
            .collect();
        let at = tile_order::position(items.iter().map(|(ts, s)| (*ts, s.as_ref())), &tile);
        assert_eq!(
            at as u64,
            case["position"].as_u64().unwrap(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn three_images_finishing_out_of_order_land_in_the_senders_order() {
    let dir = TempDir::new("tiles-three");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, "old", None);
    let now = chrono::Utc::now().timestamp_millis();
    let (a, b, c) = (
        key(now + 10, 100, "tablet"),
        key(now + 11, 200, "tablet"),
        key(now + 12, 300, "tablet"),
    );
    add(&mut manager, "B", Some(b));
    add(&mut manager, "A", Some(a));
    add(&mut manager, "C", Some(c));
    assert_eq!(texts(&manager), ["C", "B", "A", "old"]);
    // Their times follow the list, so anything that sorts by time keeps the order.
    let history = manager.get_history();
    assert!(history.windows(2).all(|w| w[0].timestamp >= w[1].timestamp));
}

#[test]
fn a_local_copy_made_while_images_arrive_stays_above_them() {
    let dir = TempDir::new("tiles-local");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, "old", None);
    let opened = chrono::Utc::now().timestamp_millis();
    std::thread::sleep(std::time::Duration::from_millis(5));
    add(&mut manager, "local", None);
    add(
        &mut manager,
        "from the phone",
        Some(key(opened, 100, "phone")),
    );
    assert_eq!(texts(&manager), ["local", "from the phone", "old"]);
}

#[test]
fn pinned_items_stay_first_and_an_item_with_no_slot_goes_on_top() {
    let dir = TempDir::new("tiles-pinned");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, "pin me", None);
    let id = manager.get_history()[0].id.clone();
    manager.toggle_pin(&id);
    add(&mut manager, "old", None);
    let opened = chrono::Utc::now().timestamp_millis() + 5;
    add(&mut manager, "arrived", Some(key(opened, 100, "phone")));
    add(&mut manager, "newest", None);
    assert_eq!(texts(&manager), ["pin me", "newest", "arrived", "old"]);
}

#[test]
fn the_slot_is_kept_with_the_item_so_later_tiles_sort_against_it() {
    let dir = TempDir::new("tiles-persist");
    let slot = key(chrono::Utc::now().timestamp_millis() + 5, 200, "tablet");
    {
        let mut manager = ClipboardManager::new(dir.history(), 50);
        add(&mut manager, "old", None);
        add(&mut manager, "B", Some(slot.clone()));
    }
    let mut manager = ClipboardManager::new(dir.history(), 50);
    assert_eq!(manager.get_history()[0].slot.as_ref(), Some(&slot));
    // After a restart, A (copied before B on the tablet) still goes below B.
    add(
        &mut manager,
        "A",
        Some(key(slot.opened_ms - 1, 100, "tablet")),
    );
    assert_eq!(texts(&manager), ["B", "A", "old"]);
}

#[test]
fn an_image_replaces_its_tile_in_place() {
    let dir = TempDir::new("tiles-image");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, "old", None);
    let now = chrono::Utc::now().timestamp_millis();
    add(&mut manager, "newer B", Some(key(now + 10, 200, "tablet")));
    let picture = image::RgbaImage::from_pixel(40, 30, image::Rgba([10, 20, 30, 255]));
    let bytes = picture.as_raw().clone();
    let hash = calculate_hash(&bytes.as_slice());
    manager.set_next_slot(Some(key(now + 9, 100, "tablet")));
    let item = manager
        .add_image(
            ImageData {
                width: 40,
                height: 30,
                bytes: bytes.into(),
            },
            hash,
        )
        .expect("added");
    let ids: Vec<String> = manager.get_history().iter().map(|i| i.id.clone()).collect();
    assert_eq!(ids[1], item.id, "below the newer B, above the old item");
}

/// The feed side: three tiles from one sender, the second arriving first, then the others;
/// the claimed slots put the items where the tiles were.
#[test]
fn feed_and_history_together_keep_three_in_order() {
    let dir = TempDir::new("tiles-feed");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, "old", None);
    let mut feed = Feed::default();
    let now = Instant::now();
    feed.set_available(true);
    let entry = |ms: u64, state: &str| {
        format!(
            r#"{{"event":"incoming","v":1,"session":"s1","id":"{ms}.0.tablet-1","from":{{"id":"tablet-1","name":"Tablet","kind":"tablet","color":2}},"order":[{ms},0],"kind":"image","mime":"image/png","wire_bytes":3000000,"size":null,"state":"{state}","progress":null,"reason":null,"late":false,"written":true}}"#
        )
    };
    for ms in [100, 400, 700] {
        feed.apply(&entry(ms, "sending"), now);
    }
    for (ms, name) in [(400, "second"), (100, "first"), (700, "third")] {
        feed.apply(&entry(ms, "arrived"), now);
        let claimed = feed.claim_tile(Kind::Image, now).expect("a tile");
        assert_eq!(claimed.source.device_id, "tablet-1");
        assert!(claimed.slot.is_some(), "{name} had a tile on screen");
        add(&mut manager, name, claimed.slot);
    }
    assert_eq!(texts(&manager), ["third", "second", "first", "old"]);
    assert!(feed.view().pending.is_empty());
}

#[test]
fn tiles_are_never_saved_to_the_history_file() {
    let dir = TempDir::new("tiles-not-saved");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, "old", None);
    let mut feed = Feed::default();
    feed.set_available(true);
    feed.apply(
        r#"{"event":"incoming","v":1,"id":"1.0.tablet-1","from":{"id":"tablet-1","name":"Tablet"},"order":[1,0],"kind":"image","mime":"image/png","wire_bytes":3000000,"state":"sending"}"#,
        Instant::now(),
    );
    assert_eq!(feed.view().pending.len(), 1);
    manager.save_history();
    let file = std::fs::read_to_string(dir.history()).unwrap();
    assert!(
        !file.contains("tablet-1") && !file.contains("sending"),
        "{file}"
    );
    assert_eq!(texts(&manager), ["old"]);
}
