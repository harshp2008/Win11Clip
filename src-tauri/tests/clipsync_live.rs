//! Manual check against the real clipboard and a running clipsync daemon. Never runs by
//! default. It does what a paste does up to the keystroke: tell clipsync, then write.
//!
//! ```text
//! CLIPSYNC_LIVE_TEXT=CLIPSYNC-TEST-1 cargo test --test clipsync_live -- --ignored
//! ```

use std::thread;
use std::time::{Duration, Instant};
use win11clip_lib::clipsync_notify::{paste, Item};

#[test]
#[ignore = "writes the real clipboard; run by hand"]
fn paste_a_test_value_on_the_real_clipboard() {
    let text = std::env::var("CLIPSYNC_LIVE_TEXT").expect("set CLIPSYNC_LIVE_TEXT");
    // Only dummy values, so nothing of the user's can end up on another device by mistake.
    assert!(text.starts_with("CLIPSYNC-TEST-"));
    let mut clipboard = arboard::Clipboard::new().expect("no clipboard");
    let started = Instant::now();
    paste(Item::Text(text.clone()), || {
        clipboard.set_text(text.clone()).expect("write failed")
    });
    println!("notice and write took {:?}", started.elapsed());
    // This process owns the value on X11: stay long enough to be read.
    thread::sleep(Duration::from_secs(3));
}
