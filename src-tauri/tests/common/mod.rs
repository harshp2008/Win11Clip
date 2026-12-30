//! Shared by the integration tests: a throwaway folder, test pictures and a private X server.
//! Nothing here touches the session's clipboard or the real data folder.

#![allow(dead_code)]

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::io::{BufRead, BufReader, Cursor};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// A folder under the system's temporary one, removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("w11c-{name}-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn history(&self) -> PathBuf {
        self.0.join("history.json")
    }

    pub fn images(&self) -> PathBuf {
        self.0.join("images")
    }

    /// The names in `images/`, sorted.
    pub fn image_files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.images())
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// The names of the files beside the history, sorted.
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fixed id in the app's shape (a hyphenated UUID).
pub fn uuid(n: u8) -> String {
    format!("00000000-0000-4000-8000-0000000000{n:02x}")
}

pub fn encode(picture: &image::RgbaImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// A one-colour PNG.
pub fn png(width: u32, height: u32, alpha: u8) -> Vec<u8> {
    encode(&image::RgbaImage::from_pixel(
        width,
        height,
        image::Rgba([9, 99, 199, alpha]),
    ))
}

/// Pixels that do not compress, so that a picture's PNG has about the size of its pixels.
pub fn noise(width: u32, height: u32, seed: u32) -> image::RgbaImage {
    // A different, non-zero start for every seed.
    let mut state = seed.wrapping_mul(0x9E37_79B9) ^ 0x5555_5555;
    image::RgbaImage::from_fn(width, height, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [r, g, b, _] = state.to_le_bytes();
        image::Rgba([r, g, b, 255])
    })
}

/// An image item as the builds before the image store wrote it: the picture inline, no
/// thumbnail.
pub fn image_item(id: &str, png: &[u8]) -> String {
    let picture = image::load_from_memory(png).unwrap();
    format!(
        r#"{{"id":"{id}","content":{{"type":"Image","data":{{"base64":"{}","width":{},"height":{}}}}},"timestamp":"2026-12-20T10:00:00Z","pinned":false,"preview":"Image ({}x{}) #1"}}"#,
        BASE64.encode(png),
        picture.width(),
        picture.height(),
        picture.width(),
        picture.height(),
    )
}

pub fn text_item(id: &str, text: &str, pinned: bool) -> String {
    format!(
        r#"{{"id":"{id}","content":{{"type":"Text","data":"{text}"}},"timestamp":"2026-12-20T08:00:00Z","pinned":{pinned},"preview":"{text}"}}"#
    )
}

pub fn old_history(items: &[String]) -> String {
    format!("[{}]", items.join(",\n"))
}

pub struct Xvfb(Child);

impl Drop for Xvfb {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts a private X server and points this process at it; `None` when `Xvfb` is not installed.
/// Sets `DISPLAY`, so call it from a test file that has one test.
pub fn private_x_server() -> Option<Xvfb> {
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
    // Set before anything connects; the file has one test, so no other thread reads them.
    std::env::set_var("DISPLAY", format!(":{number}"));
    std::env::remove_var("WAYLAND_DISPLAY");
    std::env::remove_var("XAUTHORITY");
    Some(server)
}
