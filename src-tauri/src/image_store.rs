//! The pictures of the history, kept as PNG files in `images/` beside `history.json`
//! (Win11Clip B59: they used to be base64 inside the history, in memory and on disk).
//!
//! A picture is `<uuid>.png`, its list thumbnail `<uuid>.thumb.png`. Only names of that shape
//! are ever read, served or deleted, so a damaged or edited history file cannot point outside
//! the folder. Files are written whole (a temporary file, then a rename) and readable by their
//! owner only.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use image::{imageops::FilterType, ImageFormat, RgbaImage};
use std::borrow::Cow;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

/// The folder's name, beside the history file.
pub const DIR_NAME: &str = "images";

/// The largest PNG the history keeps. A bigger picture is stored scaled down.
pub const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
/// The most the pictures of unpinned items may take together; the oldest go first.
pub const MAX_UNPINNED_BYTES: u64 = 512 * 1024 * 1024;

const PICTURE_SUFFIX: &str = ".png";
const THUMB_SUFFIX: &str = ".thumb.png";
const TEMP_SUFFIX: &str = ".tmp";

/// A picture's PNG: a file of the store, or bytes in memory.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Png {
    File(PathBuf),
    Bytes(Arc<[u8]>),
}

impl Png {
    /// The bytes (read from the file when it is one).
    pub fn bytes(&self) -> io::Result<Cow<'_, [u8]>> {
        match self {
            Png::File(path) => fs::read(path).map(Cow::Owned),
            Png::Bytes(bytes) => Ok(Cow::Borrowed(bytes)),
        }
    }

    /// How many bytes, without reading them.
    pub fn len(&self) -> io::Result<u64> {
        match self {
            Png::File(path) => fs::metadata(path).map(|m| m.len()),
            Png::Bytes(bytes) => Ok(bytes.len() as u64),
        }
    }

    /// Whether there are no bytes (or no file).
    pub fn is_empty(&self) -> bool {
        self.len().map_or(true, |len| len == 0)
    }
}

/// The name of an item's picture.
pub fn picture_name(id: &str) -> String {
    format!("{id}{PICTURE_SUFFIX}")
}

/// The name of an item's thumbnail.
pub fn thumb_name(id: &str) -> String {
    format!("{id}{THUMB_SUFFIX}")
}

/// Whether `name` is a picture or thumbnail name: a hyphenated UUID and the suffix, nothing else.
pub fn is_store_name(name: &str) -> bool {
    let Some(stem) = name
        .strip_suffix(THUMB_SUFFIX)
        .or_else(|| name.strip_suffix(PICTURE_SUFFIX))
    else {
        return false;
    };
    stem.len() == 36 && Uuid::try_parse(stem).is_ok()
}

/// The `images/` folder of one history.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

/// Where a saved picture ended up.
#[derive(Debug, PartialEq, Eq)]
pub struct Saved {
    pub width: u32,
    pub height: u32,
    /// The pixels stored, when they are not the ones given (scaled down to fit).
    pub scaled: Option<RgbaImage>,
}

impl Store {
    /// The store beside `history_path`.
    pub fn beside(history_path: &Path) -> Self {
        Self {
            dir: history_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(DIR_NAME),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The path of `name`, or `None` when it is not a store name.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        is_store_name(name).then(|| self.dir.join(name))
    }

    /// Whether `name` is a store name with a file behind it.
    pub fn exists(&self, name: &str) -> bool {
        self.path(name).is_some_and(|p| p.is_file())
    }

    /// The size of `name`'s file (0 when there is none).
    pub fn size(&self, name: &str) -> u64 {
        self.path(name)
            .and_then(|p| fs::metadata(p).ok())
            .map_or(0, |m| m.len())
    }

    /// The bytes of `name`'s file.
    pub fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        let path = self
            .path(name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a picture name"))?;
        fs::read(path)
    }

    /// Writes `name` in one step: `fill` writes a temporary file that is then renamed over it.
    fn write_with(
        &self,
        name: &str,
        fill: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
    ) -> io::Result<u64> {
        let path = self
            .path(name)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a picture name"))?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.dir)?;
        write_private(&path, fill)
    }

    /// Writes PNG bytes as `name`.
    pub fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write_with(name, |file| file.write_all(bytes))
            .map(|_| ())
    }

    /// Encodes `picture` as `name`. A PNG over `max_bytes` is scaled down until it fits.
    pub fn save_picture(
        &self,
        name: &str,
        picture: &RgbaImage,
        max_bytes: u64,
    ) -> Result<Saved, String> {
        let mut scaled: Option<RgbaImage> = None;
        loop {
            let current = scaled.as_ref().unwrap_or(picture);
            let size = self
                .write_with(name, |file| {
                    current
                        .write_to(file, ImageFormat::Png)
                        .map_err(io::Error::other)
                })
                .map_err(|e| format!("could not write the picture: {e}"))?;
            let (width, height) = current.dimensions();
            if size <= max_bytes || width.max(height) <= 1 {
                return Ok(Saved {
                    width,
                    height,
                    scaled,
                });
            }
            // PNG size goes roughly with the pixel count; a little under, so one step is enough.
            let factor = (max_bytes as f64 / size as f64).sqrt() * 0.95;
            let side = |v: u32| ((v as f64 * factor) as u32).clamp(1, v.max(2) - 1);
            let smaller =
                image::imageops::resize(picture, side(width), side(height), FilterType::Triangle);
            scaled = Some(smaller);
        }
    }

    /// Deletes `name` (a missing file is fine).
    pub fn remove(&self, name: &str) {
        if let Some(path) = self.path(name) {
            if let Err(e) = fs::remove_file(&path) {
                if e.kind() != io::ErrorKind::NotFound {
                    eprintln!("[images] could not delete {}: {e}", path.display());
                }
            }
        }
    }

    /// Deletes pictures no item refers to and temporary files left by an interrupted write.
    /// Other files are left alone. Returns how many went.
    pub fn sweep(&self, referenced: &HashSet<String>) -> usize {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let leftover = name.strip_suffix(TEMP_SUFFIX).is_some_and(is_store_name);
            let orphan = is_store_name(&name) && !referenced.contains(&name);
            if (leftover || orphan) && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

/// Writes `path` in one step, readable by the owner only: `fill` writes `path.tmp`, which is then
/// renamed over `path`. Returns the size. A failure leaves `path` as it was.
pub fn write_private(
    path: &Path,
    fill: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<u64> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(TEMP_SUFFIX);
    let temp = PathBuf::from(temp);
    let written = (|| {
        // A leftover of an interrupted write may have any mode: start fresh.
        let _ = fs::remove_file(&temp);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        let mut writer = BufWriter::new(file);
        fill(&mut writer)?;
        let file = writer.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        let size = file.metadata()?.len();
        fs::rename(&temp, path)?;
        Ok(size)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

/// Decodes a base64 PNG of an old history file.
pub fn decode_base64(base64_png: &str) -> Option<Vec<u8>> {
    BASE64.decode(base64_png).ok().filter(|b| !b.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("w11c-store-test-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn store(&self) -> Store {
            Store::beside(&self.0.join("history.json"))
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn noise(width: u32, height: u32) -> RgbaImage {
        let mut state = 0x9E37_79B9_u32;
        RgbaImage::from_fn(width, height, |_, _| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let [r, g, b, _] = state.to_le_bytes();
            image::Rgba([r, g, b, 255])
        })
    }

    #[test]
    fn only_uuid_png_names_are_store_names() {
        let id = Uuid::new_v4().to_string();
        assert!(is_store_name(&picture_name(&id)));
        assert!(is_store_name(&thumb_name(&id)));
        for bad in [
            "",
            "history.json",
            "../history.json",
            "a.png",
            &format!("../{id}.png"),
            &format!("{id}.png/.."),
            &format!("{id}.jpg"),
            &format!("{id}.png.tmp"),
            &format!("{}.png", id.replace('-', "")),
            &format!("{{{id}}}.png"),
        ] {
            assert!(!is_store_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_bad_name_is_never_read_written_or_deleted() {
        let dir = TempDir::new();
        let store = dir.store();
        let outside = dir.0.join("history.json");
        fs::write(&outside, "keep").unwrap();
        assert!(store.write("../history.json", b"x").is_err());
        assert!(store.read("../history.json").is_err());
        store.remove("../history.json");
        assert_eq!(fs::read_to_string(outside).unwrap(), "keep");
    }

    #[test]
    fn files_are_private_and_written_whole() {
        let dir = TempDir::new();
        let store = dir.store();
        let name = picture_name(&Uuid::new_v4().to_string());
        store.write(&name, b"png bytes").unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&store.path(&name).unwrap()), 0o600);
        assert_eq!(mode(store.dir()), 0o700);
        assert_eq!(store.read(&name).unwrap(), b"png bytes");
        // A failing write leaves the old bytes and no temporary file.
        let failed = write_private(&store.path(&name).unwrap(), |file| {
            file.write_all(b"half")?;
            Err(io::Error::other("disk full"))
        });
        assert!(failed.is_err());
        assert_eq!(store.read(&name).unwrap(), b"png bytes");
        assert_eq!(fs::read_dir(store.dir()).unwrap().count(), 1);
    }

    #[test]
    fn a_picture_within_the_limit_is_kept_pixel_for_pixel() {
        let dir = TempDir::new();
        let store = dir.store();
        let name = picture_name(&Uuid::new_v4().to_string());
        let picture = noise(64, 48);
        let saved = store.save_picture(&name, &picture, 1 << 20).unwrap();
        assert_eq!((saved.width, saved.height, &saved.scaled), (64, 48, &None));
        let back = image::load_from_memory(&store.read(&name).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(back, picture);
    }

    #[test]
    fn a_picture_over_the_limit_is_scaled_down_until_it_fits() {
        let dir = TempDir::new();
        let store = dir.store();
        let name = picture_name(&Uuid::new_v4().to_string());
        let picture = noise(400, 300);
        let max = 100 * 1024;
        let saved = store.save_picture(&name, &picture, max).unwrap();
        assert!(store.size(&name) <= max, "{}", store.size(&name));
        assert!(saved.width < 400 && saved.height < 300);
        let aspect = saved.width as f64 / saved.height as f64;
        assert!((aspect - 4.0 / 3.0).abs() < 0.05, "{aspect}");
        let back = image::load_from_memory(&store.read(&name).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(Some(back), saved.scaled);
    }

    #[test]
    fn an_impossible_limit_ends_at_one_pixel() {
        let dir = TempDir::new();
        let store = dir.store();
        let name = picture_name(&Uuid::new_v4().to_string());
        let saved = store.save_picture(&name, &noise(40, 3), 1).unwrap();
        assert_eq!((saved.width, saved.height), (1, 1));
    }

    #[test]
    fn sweep_takes_orphans_and_leftovers_only() {
        let dir = TempDir::new();
        let store = dir.store();
        let kept = picture_name(&Uuid::new_v4().to_string());
        let orphan = thumb_name(&Uuid::new_v4().to_string());
        store.write(&kept, b"k").unwrap();
        store.write(&orphan, b"o").unwrap();
        let leftover = store.dir().join(format!("{}{TEMP_SUFFIX}", kept));
        fs::write(&leftover, b"half").unwrap();
        let foreign = store.dir().join("notes.txt");
        fs::write(&foreign, b"mine").unwrap();
        let referenced = HashSet::from([kept.clone()]);
        assert_eq!(store.sweep(&referenced), 2);
        assert!(store.exists(&kept) && foreign.exists());
        assert!(!store.exists(&orphan) && !leftover.exists());
    }
}
