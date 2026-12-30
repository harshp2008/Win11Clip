//! Writes a picture to the system clipboard, whatever its size (Win11Clip B23).
//!
//! Small pictures go through arboard, as before. A large one does too on a compositor with the
//! Wayland data-control protocol (arboard streams it through a pipe there). Otherwise (GNOME,
//! X11) arboard would silently deliver nothing, so it is offered in pieces by `x11_image`.

use crate::image_store::Png;
use arboard::{Clipboard, ImageData};
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;

/// PNGs up to this size are written by arboard. The X server takes at most 16 MiB at once and
/// arboard encodes the picture again, so this keeps a margin of two.
pub const DIRECT_LIMIT: u64 = 8 * 1024 * 1024;

/// Whether arboard writes through the Wayland data-control protocol (the same test it makes).
pub(crate) fn data_control() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        && wl_clipboard_rs::utils::is_primary_selection_supported().is_ok()
}

fn with_arboard(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    Clipboard::new()
        .and_then(|mut clipboard| {
            clipboard.set_image(ImageData {
                width: width as usize,
                height: height as usize,
                bytes: rgba.into(),
            })
        })
        .map_err(|e| e.to_string())
}

fn in_pieces(png: &Png) -> Result<(), String> {
    crate::x11_image::offer(png)
        .map_err(|e| format!("the picture is too large to put on the clipboard ({e})"))
}

/// Puts a PNG on the clipboard.
pub fn set_png(png: &Png) -> Result<(), String> {
    let len = png
        .len()
        .map_err(|e| format!("cannot read the picture: {e}"))?;
    if len > DIRECT_LIMIT && !data_control() {
        return in_pieces(png);
    }
    let bytes = png
        .bytes()
        .map_err(|e| format!("cannot read the picture: {e}"))?;
    let rgba = image::load_from_memory(&bytes)
        .map_err(|e| format!("cannot read the picture: {e}"))?
        .to_rgba8();
    with_arboard(rgba.width(), rgba.height(), rgba.as_raw())
}

/// Puts RGBA pixels on the clipboard (giving back what the clipboard held before a picker
/// paste).
pub fn set_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    // A PNG is never much larger than its pixels, so small ones need not be encoded to know.
    if rgba.len() as u64 <= DIRECT_LIMIT || data_control() {
        return with_arboard(width, height, rgba);
    }
    let picture = RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or("the picture's size does not match its pixels")?;
    let mut png = Cursor::new(Vec::new());
    picture
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| format!("cannot encode the picture: {e}"))?;
    let png = png.into_inner();
    if png.len() as u64 <= DIRECT_LIMIT {
        return with_arboard(width, height, rgba);
    }
    in_pieces(&Png::Bytes(png.into()))
}
