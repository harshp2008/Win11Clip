//! A rich text item written for a paste keeps its HTML on a real X11 clipboard (Win11Clip
//! B22), on an `Xvfb` this test starts for itself: the session's clipboard is never used.
//! Skipped (and says so) when `Xvfb` or `xclip` is not installed.

mod common;

use common::{private_x_server, TempDir};
use std::process::Command;
use win11clip_lib::clipboard_manager::ClipboardManager;

/// What the clipboard offers as `target`; empty when nothing does.
fn xclip_read(target: &str) -> String {
    let out = Command::new("timeout")
        .args(["20", "xclip", "-selection", "clipboard", "-o", "-t", target])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn rich_text_keeps_its_formatting_on_the_clipboard() {
    let Some(_server) = private_x_server() else {
        eprintln!("SKIPPED: Xvfb is not installed");
        return;
    };
    if Command::new("xclip").arg("-version").output().is_err() {
        eprintln!("SKIPPED: xclip is not installed");
        return;
    }
    let dir = TempDir::new("rich");
    let mut manager = ClipboardManager::new(dir.0.join("history.json"), 50);
    let item = manager
        .add_text("bold words".into(), Some("<b>bold</b> words".into()))
        .expect("a new item");

    // With no handle held, arboard stops offering as soon as the write is over (there is no
    // clipboard manager here). On GNOME, whose manager keeps the text only, that is how the
    // formatting was lost.
    manager.put_item_on_clipboard(&item).unwrap();
    assert_eq!(
        xclip_read("text/html"),
        "",
        "the test can see a dropped write"
    );

    // The handle the app holds for its whole life (main.rs).
    let _keeper = arboard::Clipboard::new().unwrap();
    manager.put_item_on_clipboard(&item).unwrap();
    assert!(
        xclip_read("text/html").contains("<b>bold</b> words"),
        "html: {:?}",
        xclip_read("text/html")
    );
    assert_eq!(xclip_read("UTF8_STRING"), "bold words");

    // "Keep formatting when pasting" off: the plain text only.
    manager.set_keep_formatting(false);
    manager.put_item_on_clipboard(&item).unwrap();
    assert_eq!(xclip_read("text/html"), "");
    assert_eq!(xclip_read("UTF8_STRING"), "bold words");

    manager.set_keep_formatting(true);
    manager.put_item_on_clipboard(&item).unwrap();
    assert!(xclip_read("text/html").contains("<b>bold</b> words"));
}
