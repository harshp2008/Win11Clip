//! Image items keep a thumbnail and `has_alpha` (Win11Clip B43): old history files still load,
//! the backfill fills them in, and the full picture is what a paste uses.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::io::Cursor;
use std::path::PathBuf;
use win11clip_lib::clipboard_manager::{ClipboardContent, ClipboardManager};
use win11clip_lib::thumbnail;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("w11c-thumbs-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn png(width: u32, height: u32, alpha: u8) -> String {
    let picture = image::RgbaImage::from_pixel(width, height, image::Rgba([9, 99, 199, alpha]));
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    BASE64.encode(bytes.get_ref())
}

/// A history file as rounds 1 and 2 wrote it: image items without `thumb` and `has_alpha`.
fn old_history(big: &str, small: &str) -> String {
    format!(
        r#"[
 {{"id":"big","content":{{"type":"Image","data":{{"base64":"{big}","width":1200,"height":900}}}},"timestamp":"2026-12-20T10:00:00Z","pinned":false,"preview":"Image (1200x900) #1"}},
 {{"id":"small","content":{{"type":"Image","data":{{"base64":"{small}","width":16,"height":16}}}},"timestamp":"2026-12-20T09:00:00Z","pinned":false,"preview":"Image (16x16) #2"}},
 {{"id":"text","content":{{"type":"Text","data":"hello"}},"timestamp":"2026-12-20T08:00:00Z","pinned":false,"preview":"hello"}}
]"#
    )
}

#[test]
fn an_old_history_loads_and_the_backfill_adds_thumbnails() {
    let dir = TempDir::new();
    let path = dir.0.join("history.json");
    let (big, small) = (png(1200, 900, 255), png(16, 16, 0));
    std::fs::write(&path, old_history(&big, &small)).unwrap();

    let mut manager = ClipboardManager::new(path.clone(), 50);
    let history = manager.get_history();
    assert_eq!(history.len(), 3);
    assert!(matches!(
        &history[0].content,
        ClipboardContent::Image {
            thumb: None,
            has_alpha: false,
            ..
        }
    ));

    let todo = manager.images_without_thumbs();
    assert_eq!(
        todo.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["big", "small"]
    );
    let mut changed = 0;
    for (id, base64) in todo {
        let (thumb, alpha) = thumbnail::for_stored(&base64).unwrap();
        changed += manager.set_thumb(&id, thumb, alpha) as u32;
    }
    // The big one got a thumbnail; the small one only its alpha (it never gets a thumbnail).
    assert_eq!(changed, 2);
    manager.save_history();

    let reloaded = ClipboardManager::new(path, 50).get_history();
    match &reloaded[0].content {
        ClipboardContent::Image {
            base64,
            thumb: Some(thumb),
            has_alpha: false,
            ..
        } => {
            // The full picture is kept byte for byte: paste uses it, not the thumbnail.
            assert_eq!(base64, &big);
            let small_copy = image::load_from_memory(&BASE64.decode(thumb).unwrap()).unwrap();
            assert_eq!((small_copy.width(), small_copy.height()), (256, 192));
        }
        other => panic!("big image: {other:?}"),
    }
    assert!(matches!(
        &reloaded[1].content,
        ClipboardContent::Image {
            thumb: None,
            has_alpha: true,
            ..
        }
    ));
}

#[test]
fn a_second_backfill_changes_nothing() {
    let dir = TempDir::new();
    let path = dir.0.join("history.json");
    std::fs::write(&path, old_history(&png(1200, 900, 255), &png(16, 16, 255))).unwrap();
    let mut manager = ClipboardManager::new(path, 50);
    for (id, base64) in manager.images_without_thumbs() {
        let (thumb, alpha) = thumbnail::for_stored(&base64).unwrap();
        manager.set_thumb(&id, thumb, alpha);
    }
    // Only the small, opaque picture is still without a thumbnail, and it stays as it is.
    let todo = manager.images_without_thumbs();
    assert_eq!(todo.len(), 1);
    for (id, base64) in todo {
        let (thumb, alpha) = thumbnail::for_stored(&base64).unwrap();
        assert!(!manager.set_thumb(&id, thumb, alpha));
    }
    assert!(!manager.set_thumb("text", None, true));
    assert!(!manager.set_thumb("no such id", None, true));
}

#[test]
fn a_new_item_is_saved_with_its_fields_and_read_back() {
    let item = win11clip_lib::clipboard_manager::ClipboardItem::new_image(
        png(2, 2, 255),
        2,
        2,
        7,
        Some("dGh1bWI=".into()),
        true,
    );
    let json = serde_json::to_string(&item).unwrap();
    assert!(json.contains(r#""thumb":"dGh1bWI=""#) && json.contains(r#""has_alpha":true"#));
    let back: win11clip_lib::clipboard_manager::ClipboardItem =
        serde_json::from_str(&json).unwrap();
    assert_eq!(back.content, item.content);
}
