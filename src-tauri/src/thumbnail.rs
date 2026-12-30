//! Small pictures for the list's image rows (Win11Clip B43, layout spec 2026-12, part 3).
//!
//! Every image row used to put the full PNG in a data URL, so a history of large screenshots
//! decoded every one of them at full size. An image item now also keeps a thumbnail that fits
//! [`MAX_WIDTH`] × [`MAX_HEIGHT`] (twice the row's picture frame, sharp at scale 2) and whether it
//! has transparency (the row then shows the surface colour behind it, not a blur). Paste, Send
//! to devices and clipsync still use the full picture.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::{imageops::FilterType, DynamicImage, ImageFormat, RgbaImage};
use std::io::Cursor;

/// The box a thumbnail fits in: 2× the row's frame (274 × 96 at most; layout spec).
pub const MAX_WIDTH: u32 = 548;
pub const MAX_HEIGHT: u32 = 192;

/// Whether any pixel of an RGBA buffer is not fully opaque.
pub fn has_alpha(rgba: &[u8]) -> bool {
    rgba.chunks_exact(4).any(|pixel| pixel[3] < 255)
}

/// The size a `width` × `height` picture gets as a thumbnail: scaled to fit the box at the same
/// aspect, never up, at least 1 × 1. `None` when it already fits (the row uses the picture).
pub fn thumb_size(width: u32, height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 || (width <= MAX_WIDTH && height <= MAX_HEIGHT) {
        return None;
    }
    let scale = (MAX_WIDTH as f64 / width as f64).min(MAX_HEIGHT as f64 / height as f64);
    let w = ((width as f64 * scale).round() as u32).clamp(1, MAX_WIDTH);
    let h = ((height as f64 * scale).round() as u32).clamp(1, MAX_HEIGHT);
    Some((w, h))
}

/// A thumbnail of `image` as a base64 PNG, or `None` when it already fits the box.
pub fn thumbnail(image: &RgbaImage) -> Option<String> {
    let (w, h) = thumb_size(image.width(), image.height())?;
    let small = image::imageops::resize(image, w, h, FilterType::Triangle);
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(small)
        .write_to(&mut png, ImageFormat::Png)
        .ok()?;
    Some(BASE64.encode(png.get_ref()))
}

/// For an item saved before thumbnails (an old history file): its thumbnail and whether it has
/// transparency, from its base64 PNG. `None` when the PNG cannot be read.
pub fn for_stored(base64_png: &str) -> Option<(Option<String>, bool)> {
    let bytes = BASE64.decode(base64_png).ok()?;
    let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
    Some((thumbnail(&image), has_alpha(image.as_raw())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(base64_png: &str) -> RgbaImage {
        image::load_from_memory(&BASE64.decode(base64_png).unwrap())
            .unwrap()
            .to_rgba8()
    }

    #[test]
    fn a_large_picture_gets_a_thumbnail_in_the_box_at_its_aspect() {
        let picture = RgbaImage::from_pixel(4000, 3000, image::Rgba([10, 20, 30, 255]));
        let thumb = decode(&thumbnail(&picture).unwrap());
        assert!(thumb.width() <= MAX_WIDTH && thumb.height() <= MAX_HEIGHT);
        assert_eq!((thumb.width(), thumb.height()), (256, 192));
        let aspect = |w: u32, h: u32| w as f64 / h as f64;
        assert!((aspect(thumb.width(), thumb.height()) - aspect(4000, 3000)).abs() < 0.01);
    }

    #[test]
    fn wide_and_tall_pictures_fit_on_their_long_side() {
        assert_eq!(thumb_size(1920, 1080), Some((341, 192)));
        assert_eq!(thumb_size(5000, 100), Some((548, 11)));
        assert_eq!(thumb_size(100, 5000), Some((4, 192)));
        assert_eq!(thumb_size(100_000, 1), Some((548, 1)));
    }

    #[test]
    fn a_small_picture_gets_none() {
        assert_eq!(thumb_size(16, 16), None);
        assert_eq!(thumb_size(548, 192), None);
        assert_eq!(thumb_size(0, 10), None);
        let tiny = RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 255]));
        assert_eq!(thumbnail(&tiny), None);
    }

    #[test]
    fn alpha_is_found_on_one_transparent_pixel_only() {
        let mut picture = RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        assert!(!has_alpha(picture.as_raw()));
        picture.put_pixel(7, 7, image::Rgba([1, 2, 3, 254]));
        assert!(has_alpha(picture.as_raw()));
    }

    #[test]
    fn a_stored_item_gets_its_thumbnail_and_alpha() {
        let mut picture = RgbaImage::from_pixel(1000, 400, image::Rgba([200, 0, 0, 255]));
        picture.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        let mut png = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(picture)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let (thumb, alpha) = for_stored(&BASE64.encode(png.get_ref())).unwrap();
        assert!(alpha);
        let thumb = decode(&thumb.unwrap());
        assert_eq!((thumb.width(), thumb.height()), (480, 192));
        assert_eq!(for_stored("not base64 at all!"), None);
    }
}
