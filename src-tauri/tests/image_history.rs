//! Pictures as files beside the history (Win11Clip B59): moving an old history over, what a
//! damaged or half-written one leads to, that files go when their items go, and the size limits.

mod common;

use arboard::ImageData;
use common::{encode, image_item, noise, old_history, png, text_item, uuid, TempDir};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, SystemTime};
use win11clip_lib::clipboard_manager::{
    calculate_hash, ClipboardContent, ClipboardItem, ClipboardManager,
};

fn add(manager: &mut ClipboardManager, picture: &image::RgbaImage) -> Option<ClipboardItem> {
    let bytes = picture.as_raw().clone();
    let hash = calculate_hash(&bytes.as_slice());
    manager.add_image(
        ImageData {
            width: picture.width() as usize,
            height: picture.height() as usize,
            bytes: bytes.into(),
        },
        hash,
    )
}

fn file_of(item: &ClipboardItem) -> &str {
    match &item.content {
        ClipboardContent::Image { file, .. } => file.as_deref().expect("a file"),
        other => panic!("not an image: {other:?}"),
    }
}

/// An old history of a large picture, a small one and a text.
fn write_old(dir: &TempDir) -> (Vec<u8>, Vec<u8>, String) {
    let big = encode(&noise(700, 500, 3));
    let small = png(16, 16, 255);
    let history = old_history(&[
        image_item(&uuid(1), &big),
        image_item(&uuid(2), &small),
        text_item("t", "hello", true),
    ]);
    std::fs::write(dir.history(), &history).unwrap();
    (big, small, history)
}

#[test]
fn an_old_history_moves_its_pictures_into_files_after_a_backup() {
    let dir = TempDir::new("migrate");
    let (big, small, old) = write_old(&dir);

    let manager = ClipboardManager::new(dir.history(), 50);

    let history = manager.get_history();
    assert_eq!(
        history.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["t", &uuid(1), &uuid(2)],
        "pinned first, the rest in order"
    );
    assert_eq!(
        std::fs::read(dir.images().join(format!("{}.png", uuid(1)))).unwrap(),
        big
    );
    assert_eq!(
        std::fs::read(dir.images().join(format!("{}.png", uuid(2)))).unwrap(),
        small
    );
    // The history file holds no picture; the copy made before holds the old one.
    let now = std::fs::read_to_string(dir.history()).unwrap();
    assert!(now.len() < 2000, "{}", now.len());
    let backup = dir.0.join("history.json.before-images");
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), old);
    let mode = |p: std::path::PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(backup), 0o600);
    assert_eq!(mode(dir.history()), 0o600);
    assert_eq!(mode(dir.images().join(format!("{}.png", uuid(1)))), 0o600);

    // A second start changes nothing more.
    let again = ClipboardManager::new(dir.history(), 50);
    assert_eq!(std::fs::read_to_string(dir.history()).unwrap(), now);
    assert_eq!(again.get_history().len(), 3);
    assert_eq!(
        dir.files(),
        ["history.json", "history.json.before-images", "images"]
    );
}

#[test]
fn an_inline_thumbnail_moves_to_a_file_too() {
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
    let dir = TempDir::new("migrate-thumb");
    let (big, thumb) = (png(900, 600, 255), png(288, 192, 255));
    let item = image_item(&uuid(1), &big).replace(
        r#""width":900"#,
        &format!(r#""thumb":"{}","width":900"#, BASE64.encode(&thumb)),
    );
    std::fs::write(dir.history(), old_history(&[item])).unwrap();

    let manager = ClipboardManager::new(dir.history(), 50);

    assert_eq!(
        dir.image_files(),
        [format!("{}.png", uuid(1)), format!("{}.thumb.png", uuid(1))]
    );
    let history = manager.get_history();
    assert!(matches!(
        &history[0].content,
        ClipboardContent::Image {
            thumb: None,
            thumb_file: Some(_),
            ..
        }
    ));
    assert!(manager.images_without_thumbs().is_empty());
}

#[test]
fn without_a_backup_nothing_is_moved() {
    let dir = TempDir::new("no-backup");
    let (big, _, old) = write_old(&dir);
    // The backup's name is taken by folders: it cannot be written.
    for n in 0..5 {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!(".{n}")
        };
        std::fs::create_dir_all(dir.0.join(format!("history.json.before-images{suffix}/x")))
            .unwrap();
    }

    let manager = ClipboardManager::new(dir.history(), 50);

    assert_eq!(std::fs::read_to_string(dir.history()).unwrap(), old);
    assert!(dir.image_files().is_empty());
    // The items are all there and still paste.
    let history = manager.get_history();
    assert_eq!(history.len(), 3);
    assert_eq!(
        manager
            .image_png(&history[1])
            .unwrap()
            .bytes()
            .unwrap()
            .as_ref(),
        big.as_slice()
    );
}

#[test]
fn a_picture_that_cannot_be_written_stays_inline() {
    let dir = TempDir::new("no-images");
    write_old(&dir);
    // `images` is a file: no picture can be written.
    std::fs::write(dir.images(), "in the way").unwrap();

    let manager = ClipboardManager::new(dir.history(), 50);

    let history = manager.get_history();
    assert_eq!(history.len(), 3);
    assert!(manager.image_png(&history[1]).is_ok());
    assert!(std::fs::read_to_string(dir.history()).unwrap().len() > 10_000);
}

#[test]
fn a_damaged_history_is_set_aside_with_its_pictures() {
    let dir = TempDir::new("damaged");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, &noise(40, 40, 1)).unwrap();
    drop(manager);
    let damaged = std::fs::read_to_string(dir.history()).unwrap();
    let damaged = &damaged[..damaged.len() / 2];
    std::fs::write(dir.history(), damaged).unwrap();

    let mut manager = ClipboardManager::new(dir.history(), 50);
    assert!(manager.get_history().is_empty());
    manager.add_text("new".into(), None).unwrap();

    let files = dir.files();
    let aside = files
        .iter()
        .find(|f| f.starts_with("history.json.unreadable-"))
        .expect("set aside");
    assert_eq!(std::fs::read_to_string(dir.0.join(aside)).unwrap(), damaged);
    let pictures = files
        .iter()
        .find(|f| f.starts_with("images.unreadable-"))
        .expect("the pictures with it");
    assert_eq!(std::fs::read_dir(dir.0.join(pictures)).unwrap().count(), 1);
}

#[test]
fn a_history_that_cannot_be_read_is_not_written_over() {
    let dir = TempDir::new("unreadable");
    // A folder in its place stands for any read error that is not a damaged file.
    std::fs::create_dir(dir.history()).unwrap();
    let mut manager = ClipboardManager::new(dir.history(), 50);
    manager.add_text("kept in memory".into(), None).unwrap();
    assert_eq!(manager.get_history().len(), 1);
    assert!(dir.history().is_dir());
    assert_eq!(dir.files(), ["history.json"]);
}

#[test]
fn files_go_with_their_items() {
    let dir = TempDir::new("gc");
    let mut manager = ClipboardManager::new(dir.history(), 3);
    let big = |seed| noise(600, 300, seed);
    let first = add(&mut manager, &big(1)).unwrap();
    let second = add(&mut manager, &big(2)).unwrap();
    let third = add(&mut manager, &big(3)).unwrap();
    assert_eq!(dir.image_files().len(), 6, "a picture and a thumbnail each");

    // Past the history limit.
    let fourth = add(&mut manager, &big(4)).unwrap();
    assert!(!dir.images().join(file_of(&first)).exists());
    assert_eq!(dir.image_files().len(), 6);
    // Deleted.
    manager.remove_item(&second.id);
    assert_eq!(dir.image_files().len(), 4);
    // Clear all keeps the pinned one's files only.
    manager.toggle_pin(&third.id).unwrap();
    manager.clear();
    assert_eq!(
        dir.image_files(),
        [
            format!("{}.png", third.id),
            format!("{}.thumb.png", third.id)
        ]
    );
    assert!(!dir.images().join(file_of(&fourth)).exists());
    // A smaller history size.
    manager.toggle_pin(&third.id).unwrap();
    add(&mut manager, &big(5)).unwrap();
    manager.set_max_history_size(1);
    assert_eq!(dir.image_files().len(), 2);
}

#[test]
fn old_items_auto_deleted_take_their_files() {
    let dir = TempDir::new("auto-delete");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    add(&mut manager, &noise(40, 40, 1)).unwrap();
    drop(manager);
    let history = std::fs::read_to_string(dir.history()).unwrap();
    let stamp = history.find("\"timestamp\": \"").unwrap() + "\"timestamp\": \"".len();
    let end = stamp + history[stamp..].find('"').unwrap();
    let older = format!(
        "{}2026-01-01T00:00:00Z{}",
        &history[..stamp],
        &history[end..]
    );
    std::fs::write(dir.history(), older).unwrap();

    let mut manager = ClipboardManager::new(dir.history(), 50);
    assert!(manager.cleanup_old_items(60));
    assert!(dir.image_files().is_empty());
}

#[test]
fn orphans_are_swept_at_load_and_other_files_left() {
    let dir = TempDir::new("sweep");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    let item = add(&mut manager, &noise(40, 40, 1)).unwrap();
    drop(manager);
    std::fs::write(dir.images().join(format!("{}.png", uuid(9))), "orphan").unwrap();
    std::fs::write(dir.images().join("mine.txt"), "not ours").unwrap();

    ClipboardManager::new(dir.history(), 50);

    assert_eq!(
        dir.image_files(),
        [format!("{}.png", item.id), "mine.txt".to_string()]
    );
}

#[test]
fn a_history_moved_away_for_a_start_keeps_its_pictures() {
    let dir = TempDir::new("moved");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    let item = add(&mut manager, &noise(40, 40, 1)).unwrap();
    drop(manager);
    let aside = dir.0.join("aside.json");
    std::fs::rename(dir.history(), &aside).unwrap();

    drop(ClipboardManager::new(dir.history(), 50));
    std::fs::rename(&aside, dir.history()).unwrap();
    let manager = ClipboardManager::new(dir.history(), 50);

    assert_eq!(manager.get_history().len(), 1);
    assert_eq!(dir.image_files(), [format!("{}.png", item.id)]);
}

#[test]
fn an_unloaded_manager_touches_nothing() {
    let dir = TempDir::new("unloaded");
    let (_, _, old) = write_old(&dir);
    std::fs::create_dir(dir.images()).unwrap();
    std::fs::write(dir.images().join(format!("{}.png", uuid(9))), "orphan").unwrap();

    let manager = ClipboardManager::unloaded(dir.history(), 50);

    assert!(manager.get_history().is_empty());
    assert_eq!(std::fs::read_to_string(dir.history()).unwrap(), old);
    assert_eq!(dir.image_files(), [format!("{}.png", uuid(9))]);
    assert_eq!(dir.files(), ["history.json", "images"]);
}

#[test]
fn an_older_build_in_between_loses_no_picture() {
    let dir = TempDir::new("downgrade");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    let item = add(&mut manager, &noise(700, 500, 1)).unwrap();
    drop(manager);
    // An older build reads the file (it ignores the new fields) and writes it back.
    let history = std::fs::read_to_string(dir.history()).unwrap();
    let older: String = history
        .lines()
        .filter(|l| !l.contains("\"file\"") && !l.contains("\"thumb_file\""))
        .collect::<Vec<_>>()
        .join("\n");
    assert_ne!(older, history);
    std::fs::write(dir.history(), older).unwrap();

    let manager = ClipboardManager::new(dir.history(), 50);

    assert_eq!(manager.get_history()[0].content, item.content);
    assert_eq!(dir.image_files().len(), 2);
}

#[test]
fn a_name_that_points_outside_is_dropped_and_nothing_touched() {
    let dir = TempDir::new("traversal");
    std::fs::create_dir(dir.images()).unwrap();
    std::fs::write(dir.0.join("precious"), "keep").unwrap();
    std::fs::write(
        dir.history(),
        r#"[{"id":"x","content":{"type":"Image","data":{"base64":"","width":1,"height":1,"file":"../precious"}},"timestamp":"2026-12-20T10:00:00Z","pinned":false,"preview":"Image (1x1) #1"}]"#,
    )
    .unwrap();

    let manager = ClipboardManager::new(dir.history(), 50);

    assert!(manager.get_history().is_empty());
    assert_eq!(
        std::fs::read_to_string(dir.0.join("precious")).unwrap(),
        "keep"
    );
}

#[test]
fn an_item_whose_file_is_gone_leaves_the_history() {
    let dir = TempDir::new("gone");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    let item = add(&mut manager, &noise(40, 40, 1)).unwrap();
    std::fs::remove_file(dir.images().join(file_of(&item))).unwrap();
    // While it runs, a paste of it says why it cannot.
    assert_eq!(
        manager.image_png(&item).unwrap_err(),
        "the picture's file is missing"
    );
    drop(manager);
    assert!(ClipboardManager::new(dir.history(), 50)
        .get_history()
        .is_empty());
}

#[test]
fn clear_all_removes_the_backup_and_an_old_backup_expires() {
    let dir = TempDir::new("backup-expiry");
    write_old(&dir);
    let backup = dir.0.join("history.json.before-images");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    assert!(backup.exists());
    manager.clear();
    assert!(
        !backup.exists(),
        "cleared items must not live on in the copy"
    );

    // 29 days old: kept. 31 days old: removed at start.
    for (days, kept) in [(29, true), (31, false)] {
        std::fs::write(&backup, "[]").unwrap();
        let file = std::fs::File::options().write(true).open(&backup).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60))
            .unwrap();
        ClipboardManager::new(dir.history(), 50);
        assert_eq!(backup.exists(), kept, "{days} days");
    }
}

#[test]
fn a_picture_over_the_size_limit_is_kept_smaller_and_says_so() {
    let dir = TempDir::new("shrink");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    manager.set_image_limits(200 * 1024, u64::MAX);
    let picture = noise(600, 400, 1);
    let item = add(&mut manager, &picture).unwrap();

    let ClipboardContent::Image {
        width,
        height,
        shrunk_from,
        ..
    } = &item.content
    else {
        panic!("{item:?}");
    };
    assert_eq!(*shrunk_from, Some([600, 400]));
    assert!(*width < 600 && *height < 400);
    let stored = manager
        .image_png(&item)
        .unwrap()
        .bytes()
        .unwrap()
        .into_owned();
    assert!(stored.len() <= 200 * 1024);
    // The item's hash is that of the stored pixels: what a paste puts on the clipboard is
    // recognised as this item.
    let pixels = image::load_from_memory(&stored).unwrap().to_rgba8();
    assert_eq!(
        item.extract_image_hash(),
        Some(calculate_hash(&pixels.as_raw().as_slice()))
    );
}

#[test]
fn unpinned_pictures_stay_within_their_total() {
    let dir = TempDir::new("budget");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    // Each picture is about 120 KB (and a thumbnail of some 50 KB).
    let picture = |seed| noise(200, 150, seed);
    let first = add(&mut manager, &picture(1)).unwrap();
    let one = manager.images().size(file_of(&first));
    manager.set_image_limits(u64::MAX, one * 5 / 2);
    manager.toggle_pin(&first.id).unwrap();
    let second = add(&mut manager, &picture(2)).unwrap();
    manager.add_text("text stays".into(), None).unwrap();
    let third = add(&mut manager, &picture(3)).unwrap();
    let fourth = add(&mut manager, &picture(4)).unwrap();

    let ids: Vec<_> = manager.get_history().into_iter().map(|i| i.id).collect();
    assert!(ids.contains(&first.id), "pinned pictures are never dropped");
    assert!(!ids.contains(&second.id), "the oldest unpinned one goes");
    assert!(ids.contains(&third.id) && ids.contains(&fourth.id));
    assert_eq!(ids.len(), 4);
    assert!(!dir.images().join(file_of(&second)).exists());

    // A single picture larger than the whole total is still kept.
    manager.set_image_limits(u64::MAX, 1);
    let fifth = add(&mut manager, &picture(5)).unwrap();
    let ids: Vec<_> = manager.get_history().into_iter().map(|i| i.id).collect();
    assert!(ids.contains(&fifth.id) && ids.contains(&first.id));
    assert!(!ids.contains(&fourth.id));
}

#[test]
fn the_history_keeps_fifty_and_holds_no_pictures() {
    let dir = TempDir::new("fifty");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    for seed in 0..53 {
        add(&mut manager, &noise(100, 100, seed)).unwrap();
    }
    assert_eq!(manager.get_history().len(), 50);
    assert_eq!(dir.image_files().len(), 50);
    let sent = serde_json::to_string(&manager.get_history()).unwrap();
    assert!(sent.len() < 25_000, "{}", sent.len());
}
