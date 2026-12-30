//! Large pictures on a real X11 clipboard (Win11Clip B23), on an `Xvfb` this test starts for
//! itself: the session's own display and clipboard are never used. Skipped (and says so) when
//! `Xvfb` or `xclip` is not installed.

mod common;

use common::{encode, noise, png, TempDir};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use win11clip_lib::clipboard_formats::{self, Formats};
use win11clip_lib::clipboard_image::{self, DIRECT_LIMIT};
use win11clip_lib::clipsync_notify::{Probe, SystemClipboard};
use win11clip_lib::image_store::Png;
use win11clip_lib::pick_restore::{Board, Snapshot, SystemBoard};
use win11clip_lib::x11_image;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, CreateWindowAux, WindowClass};
use x11rb::protocol::Event;

struct Xvfb(Child);

impl Drop for Xvfb {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts a private X server and points this process at it.
fn private_x_server() -> Option<Xvfb> {
    let mut child = Command::new("Xvfb")
        .args([
            "-displayfd",
            "1",
            "-screen",
            "0",
            "640x480x24",
            "-nolisten",
            "tcp",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut number = String::new();
    BufReader::new(child.stdout.take()?)
        .read_line(&mut number)
        .ok()?;
    let server = Xvfb(child);
    let number: u32 = number.trim().parse().ok()?;
    // Set before anything connects; this file has one test, so no other thread reads them.
    std::env::set_var("DISPLAY", format!(":{number}"));
    std::env::remove_var("WAYLAND_DISPLAY");
    std::env::remove_var("XAUTHORITY");
    Some(server)
}

fn xclip_read(target: &str) -> Vec<u8> {
    let out = Command::new("timeout")
        .args(["20", "xclip", "-selection", "clipboard", "-o", "-t", target])
        .output()
        .unwrap();
    out.stdout
}

fn arboard_pixels() -> Vec<u8> {
    arboard::Clipboard::new()
        .unwrap()
        .get_image()
        .expect("arboard reads the picture")
        .bytes
        .into_owned()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A reader that asks for the picture, takes the first piece and goes away.
fn read_one_piece_and_leave() {
    let (conn, screen) = x11rb::connect(None).unwrap();
    let window = conn.generate_id().unwrap();
    conn.create_window(
        0,
        window,
        conn.setup().roots[screen].root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new(),
    )
    .unwrap();
    let atom = |name: &str| {
        conn.intern_atom(false, name.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let (clipboard, target, property) = (atom("CLIPBOARD"), atom("image/png"), atom("W11C_TEST"));
    conn.convert_selection(window, clipboard, target, property, x11rb::CURRENT_TIME)
        .unwrap();
    conn.flush().unwrap();
    loop {
        if let Event::SelectionNotify(event) = conn.wait_for_event().unwrap() {
            assert_eq!(event.property, property, "the transfer started");
            break;
        }
    }
    // Deleting the INCR announcement asks for the first piece.
    let announcement = conn
        .get_property(true, window, property, AtomEnum::ANY, 0, 1)
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(announcement.type_, atom("INCR"));
    conn.destroy_window(window).unwrap();
    conn.flush().unwrap();
}

#[test]
fn large_pictures_reach_the_clipboard() {
    let Some(_server) = private_x_server() else {
        eprintln!("SKIPPED: Xvfb is not installed");
        return;
    };
    if Command::new("xclip").arg("-version").output().is_err() {
        eprintln!("SKIPPED: xclip is not installed");
        return;
    }
    // What the app keeps for its whole life (main.rs).
    let _keeper = arboard::Clipboard::new().unwrap();

    // About 26 MB as PNG: well over the 16 MiB a single X request can carry.
    let picture = noise(3000, 2200, 7);
    let bytes = encode(&picture);
    assert!(bytes.len() > 20 * 1024 * 1024, "{}", bytes.len());
    let dir = TempDir::new("big-x11");
    let file = dir.0.join("big.png");
    std::fs::write(&file, &bytes).unwrap();
    let big = Png::File(file.clone());

    // A file of the store, read by xclip and by arboard.
    clipboard_image::set_png(&big).unwrap();
    assert_eq!(x11_image::offered(), Some(big.clone()));
    let targets = String::from_utf8(xclip_read("TARGETS")).unwrap();
    assert!(targets.contains("image/png"), "{targets}");
    let read = xclip_read("image/png");
    assert!(
        read == bytes,
        "xclip read {} of {}",
        read.len(),
        bytes.len()
    );
    assert!(
        arboard_pixels() == *picture.as_raw(),
        "arboard's pixels differ"
    );
    // A format that is not offered is refused, not left hanging.
    let started = Instant::now();
    assert!(xclip_read("text/html").is_empty());
    assert!(started.elapsed() < Duration::from_secs(5));

    // The file may be deleted while it is offered (the item was removed from the history).
    std::fs::remove_file(&file).unwrap();
    assert_eq!(xclip_read("image/png").len(), bytes.len());

    // A reader that leaves in the middle does not stop the next one; two read at once.
    read_one_piece_and_leave();
    let other = std::thread::spawn(|| xclip_read("image/png"));
    assert!(xclip_read("image/png") == bytes);
    assert!(other.join().unwrap() == bytes);

    assert_eq!(
        clipboard_formats::offered(),
        Some(Formats {
            text: false,
            image: true,
            files: false
        })
    );

    // One number per copy, so the watcher reads a picture once (and not twice a second).
    let at = clipboard_formats::change_count().expect("XFixes on Xvfb");
    assert_eq!(clipboard_formats::offered().map(|f| f.image), Some(true));
    assert_eq!(clipboard_formats::change_count(), Some(at));
    clipboard_image::set_png(&Png::Bytes(bytes.clone().into())).unwrap();
    wait_for("the new owner to be noticed", || {
        clipboard_formats::change_count() != Some(at)
    });

    // Another program takes the clipboard: the offer ends.
    let mut xclip = Command::new("xclip")
        .args(["-selection", "clipboard", "-i"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    xclip
        .stdin
        .take()
        .unwrap()
        .write_all(b"someone else's copy")
        .unwrap();
    xclip.wait().unwrap();
    wait_for("the offer to end", || x11_image::offered().is_none());
    assert_eq!(xclip_read("UTF8_STRING"), b"someone else's copy");

    // Bytes in memory, and pixels (the clipboard given back after a picker paste).
    let held = Png::Bytes(bytes.clone().into());
    clipboard_image::set_png(&held).unwrap();
    assert!(xclip_read("image/png") == bytes);
    let again = noise(2400, 1800, 9);
    clipboard_image::set_rgba(2400, 1800, again.as_raw()).unwrap();
    assert!(
        arboard_pixels() == *again.as_raw(),
        "set_rgba's pixels differ"
    );
    assert!(x11_image::offered().is_some());

    // A small picture is arboard's, as before; it takes the clipboard from the large one.
    let small = png(40, 30, 255);
    assert!((small.len() as u64) < DIRECT_LIMIT);
    clipboard_image::set_png(&Png::Bytes(small.into())).unwrap();
    wait_for("the large offer to end", || x11_image::offered().is_none());
    assert_eq!(arboard_pixels().len(), 40 * 30 * 4);

    // xclip answers a request for any format with its data: asked for text while it holds a
    // large picture it stops answering (Win11Clip B60). So the formats are asked first.
    std::fs::write(&file, &bytes).unwrap();
    let mut owner = Command::new("xclip")
        .args(["-quiet", "-selection", "clipboard", "-t", "image/png", "-i"])
        .arg(&file)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // (The small picture before it offers the same format: wait for this one's bytes.)
    wait_for("xclip to own the clipboard", || {
        xclip_read("image/png") == bytes
    });
    assert_eq!(
        clipboard_formats::offered(),
        Some(Formats {
            text: false,
            image: true,
            files: false
        })
    );
    let mut board = SystemBoard;
    assert_eq!(board.text(), None);
    assert!(SystemClipboard.text().is_none());
    let what = match board.read() {
        Snapshot::Image { rgba, .. } if rgba == *picture.as_raw() => "the picture".to_string(),
        Snapshot::Image { width, height, .. } => format!("another picture, {width}x{height}"),
        Snapshot::Text { text, .. } => format!("text of {} bytes", text.len()),
        Snapshot::Files(files) => format!("{} files", files.len()),
        Snapshot::Empty => format!(
            "nothing; arboard: {:?}",
            arboard::Clipboard::new()
                .unwrap()
                .get_image()
                .map(|i| i.width)
        ),
    };
    assert_eq!(what, "the picture", "what gets saved for later");
    assert!(xclip_read("image/png") == bytes, "xclip still answers");
    let _ = owner.kill();
    let _ = owner.wait();
    wait_for("no owner", || {
        clipboard_formats::offered() == Some(Formats::default())
    });

    // A picture that cannot be read is an error, not silence.
    let missing = Png::File(dir.0.join("no-such.png"));
    assert!(clipboard_image::set_png(&missing).is_err());

    // No X server: the large picture's write says why.
    std::env::set_var("DISPLAY", ":1999");
    let error = clipboard_image::set_png(&Png::Bytes(bytes.into())).unwrap_err();
    assert!(
        error.contains("too large to put on the clipboard"),
        "{error}"
    );
}
