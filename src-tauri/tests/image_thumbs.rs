//! Image items keep a thumbnail and `has_alpha` (Win11Clip B43): old history files still load,
//! the backfill fills them in, and the full picture is what a paste uses.

mod common;

use common::{image_item, old_history, png, text_item, uuid, TempDir};
use win11clip_lib::clipboard_manager::{ClipboardContent, ClipboardItem, ClipboardManager};
use win11clip_lib::thumbnail;

fn backfill(manager: &mut ClipboardManager) -> u32 {
    let mut changed = 0;
    for (id, picture) in manager.images_without_thumbs() {
        let (thumb, alpha) = thumbnail::for_stored(&picture.bytes().unwrap()).unwrap();
        changed += manager.set_thumb(&id, thumb, alpha) as u32;
    }
    changed
}

#[test]
fn an_old_history_loads_and_the_backfill_adds_thumbnails() {
    let dir = TempDir::new("thumbs");
    let path = dir.history();
    let (big, small) = (png(1200, 900, 255), png(16, 16, 0));
    let (big_id, small_id) = (uuid(1), uuid(2));
    std::fs::write(
        &path,
        old_history(&[image_item(&big_id, &big), image_item(&small_id, &small)]),
    )
    .unwrap();

    let mut manager = ClipboardManager::new(path.clone(), 50);
    assert_eq!(manager.get_history().len(), 2);
    let todo = manager.images_without_thumbs();
    assert_eq!(
        todo.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        [big_id.as_str(), small_id.as_str()]
    );
    // The big one got a thumbnail; the small one only its alpha (it never gets a thumbnail).
    assert_eq!(backfill(&mut manager), 2);
    manager.save_history();

    let reloaded = ClipboardManager::new(path, 50);
    let history = reloaded.get_history();
    let ClipboardContent::Image {
        thumb_file: Some(thumb_file),
        has_alpha: false,
        ..
    } = &history[0].content
    else {
        panic!("big image: {:?}", history[0].content);
    };
    let small_copy = reloaded.images().read(thumb_file).unwrap();
    let small_copy = image::load_from_memory(&small_copy).unwrap();
    assert_eq!((small_copy.width(), small_copy.height()), (256, 192));
    // The full picture is kept byte for byte: paste uses it, not the thumbnail.
    let full = reloaded.image_png(&history[0]).unwrap();
    assert_eq!(full.bytes().unwrap().as_ref(), big.as_slice());
    assert!(matches!(
        &history[1].content,
        ClipboardContent::Image {
            thumb_file: None,
            has_alpha: true,
            ..
        }
    ));
}

#[test]
fn a_second_backfill_changes_nothing() {
    let dir = TempDir::new("thumbs-again");
    let path = dir.history();
    std::fs::write(
        &path,
        old_history(&[
            image_item(&uuid(1), &png(1200, 900, 255)),
            image_item(&uuid(2), &png(16, 16, 255)),
            text_item("text", "hello", false),
        ]),
    )
    .unwrap();
    let mut manager = ClipboardManager::new(path, 50);
    backfill(&mut manager);
    // Only the small, opaque picture is still without a thumbnail, and it stays as it is.
    assert_eq!(manager.images_without_thumbs().len(), 1);
    assert_eq!(backfill(&mut manager), 0);
    assert!(!manager.set_thumb("text", None, true));
    assert!(!manager.set_thumb("no such id", None, true));
}

#[test]
fn a_new_item_is_saved_with_its_fields_and_read_back() {
    let dir = TempDir::new("thumbs-new");
    let mut manager = ClipboardManager::new(dir.history(), 50);
    let picture = image::RgbaImage::from_pixel(900, 500, image::Rgba([1, 2, 3, 128]));
    let item = manager
        .add_image(
            arboard::ImageData {
                width: 900,
                height: 500,
                bytes: picture.into_raw().into(),
            },
            7,
        )
        .unwrap();
    let json = serde_json::to_string(&item).unwrap();
    assert!(json.contains(&format!(r#""file":"{}.png""#, item.id)));
    assert!(json.contains(&format!(r#""thumb_file":"{}.thumb.png""#, item.id)));
    assert!(json.contains(r#""has_alpha":true"#));
    // Older builds need the key, and no picture travels with the item (Win11Clip B59).
    assert!(json.contains(r#""base64":"""#), "{json}");
    assert!(json.len() < 600, "{}", json.len());
    let back: ClipboardItem = serde_json::from_str(&json).unwrap();
    assert_eq!(back.content, item.content);
}
