//! The clipboard history: items (text, rich text, images), pins, the history file, and reading
//! and writing the system clipboard. The paste keystroke itself is `input_simulator`'s job.
//!
//! The history file holds no pictures: each is a PNG file in `images/` beside it
//! (image_store.rs), so neither memory nor the messages to the popup carry them (Win11Clip
//! B59). History files from before are moved over when loaded, after a backup.

use crate::image_store::{self, Png, Store};
use crate::tile_order::{self, TileKey};
use arboard::{Clipboard, ImageData};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

// --- Constants ---

/// History length when the settings do not say.
pub const DEFAULT_MAX_HISTORY_SIZE: usize = 50;
const PREVIEW_TEXT_MAX_LEN: usize = 100;
/// Where downloaded GIFs are cached. History items saved before the rename still point into the old
/// folder (it is kept), so both names mark a cache file.
const GIF_CACHE_MARKERS: [&str; 2] = [
    concat!(crate::command_name!(), "/gifs/"),
    "win11-clipboard-history/gifs/",
];
const FILE_URI_PREFIX: &str = "file://";
/// Added to the history file's name for the copy made before pictures were moved to files.
const BACKUP_SUFFIX: &str = ".before-images";
/// How long that copy is kept. "Clear all" removes it at once.
const BACKUP_KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// How many such copies there can be (one per time an older build wrote pictures inline again).
const MAX_BACKUPS: u32 = 5;

// --- Helper Functions ---

// Simple FNV-1a implementation for stable hashing across restarts
// This avoids the randomization of DefaultHasher which causes duplicates on restart
const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

struct FnvHasher(u64);

impl Default for FnvHasher {
    fn default() -> Self {
        FnvHasher(FNV_OFFSET_BASIS)
    }
}

impl Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= byte as u64;
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }
}

/// Calculates a stable hash for any hashable data.
pub fn calculate_hash<T: Hash>(t: &T) -> u64 {
    let mut s = FnvHasher::default();
    t.hash(&mut s);
    s.finish()
}

/// Helper to get a fresh clipboard instance.
fn get_system_clipboard() -> Result<Clipboard, String> {
    Clipboard::new().map_err(|e| e.to_string())
}

// --- Data Structures ---

/// Content type for clipboard items
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "data")]
pub enum ClipboardContent {
    /// Plain text content
    Text(String),
    /// Rich text with HTML formatting (plain text + optional HTML)
    RichText { plain: String, html: String },
    /// An image: a PNG in the image store (`file`), with its list thumbnail (`thumb_file`)
    Image {
        /// Empty, except for an item of an older history file that could not be moved to a
        /// file. Always written: an older build needs the key to read the history at all.
        #[serde(default)]
        base64: String,
        width: u32,
        height: u32,
        /// The picture's file name in the store (image_store.rs).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// The base64 thumbnail of an older history file; moved to `thumb_file` on load.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thumb: Option<String>,
        /// A small copy for the list (thumbnail.rs); absent when the picture is small already
        /// (the list then shows the picture) and until the backfill made one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thumb_file: Option<String>,
        /// Any pixel not fully opaque: the row shows the surface colour behind it, not a blur.
        #[serde(default)]
        has_alpha: bool,
        /// The copied picture's size, when it was too large to keep and was scaled down.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shrunk_from: Option<[u32; 2]>,
    },
}

/// A single clipboard history item
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardItem {
    /// Unique identifier
    pub id: String,
    /// The content
    pub content: ClipboardContent,
    /// When it was copied
    pub timestamp: DateTime<Utc>,
    /// Whether this item is pinned
    pub pinned: bool,
    /// Preview text (for display)
    pub preview: String,
    /// The device it came from, when clipsync said so (see clipsync_feed.rs). Absent in older
    /// history files and for local copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::clipsync_feed::ItemSource>,
    /// The incoming-image tile this item took the place of (tile_order.rs): later tiles sort
    /// against it by the sender's order. Absent for everything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<crate::tile_order::TileKey>,
}

impl ClipboardItem {
    /// A plain-text item.
    pub fn new_text(text: String) -> Self {
        let preview = if text.chars().count() > PREVIEW_TEXT_MAX_LEN {
            format!(
                "{}...",
                text.chars().take(PREVIEW_TEXT_MAX_LEN).collect::<String>()
            )
        } else {
            text.clone()
        };

        Self::create(ClipboardContent::Text(text), preview)
    }

    /// A rich-text item: the HTML and its plain-text version.
    pub fn new_rich_text(plain: String, html: String) -> Self {
        let preview = if plain.chars().count() > PREVIEW_TEXT_MAX_LEN {
            format!(
                "{}...",
                plain.chars().take(PREVIEW_TEXT_MAX_LEN).collect::<String>()
            )
        } else {
            plain.clone()
        };

        Self::create(ClipboardContent::RichText { plain, html }, preview)
    }

    /// The files of this item in the image store.
    fn files(&self) -> impl Iterator<Item = &String> {
        let (file, thumb_file) = match &self.content {
            ClipboardContent::Image {
                file, thumb_file, ..
            } => (file.as_ref(), thumb_file.as_ref()),
            _ => (None, None),
        };
        file.into_iter().chain(thumb_file)
    }

    fn create(content: ClipboardContent, preview: String) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            content,
            timestamp: Utc::now(),
            pinned: false,
            preview,
            source: None,
            slot: None,
        }
    }

    /// Attempts to extract the image hash from the preview string.
    /// Returns None if content is not an image or hash is missing.
    pub fn extract_image_hash(&self) -> Option<u64> {
        if !matches!(self.content, ClipboardContent::Image { .. }) {
            return None;
        }
        self.preview
            .split('#')
            .nth(1)
            .and_then(|h| h.parse::<u64>().ok())
    }
}

// --- Manager Logic ---

/// Manages clipboard operations and history
pub struct ClipboardManager {
    history: Vec<ClipboardItem>,
    /// Track the last pasted content to avoid re-adding it to history
    last_pasted_text: Option<String>,
    last_pasted_image_hash: Option<u64>,
    /// Track last added text hash to prevent duplicates from rapid copies
    last_added_text_hash: Option<u64>,
    /// Path to save the history file
    persistence_path: PathBuf,
    /// The pictures, beside the history file.
    images: Store,
    /// The picture files the history file on disk refers to: what a save no longer refers to
    /// is deleted after it.
    saved_files: HashSet<String>,
    /// The history file exists but could not be read: it is not written over.
    read_only: bool,
    /// See [`image_store::MAX_IMAGE_BYTES`] and [`image_store::MAX_UNPINNED_BYTES`].
    max_image_bytes: u64,
    max_unpinned_bytes: u64,
    /// Maximum number of history items to keep
    max_history_size: usize,
    /// See [`ClipboardManager::set_next_source`].
    next_source: Option<crate::clipsync_feed::ItemSource>,
    /// The tile the next added item replaces ([`Self::set_next_slot`]).
    next_slot: Option<TileKey>,
    /// The "Keep formatting when pasting" setting.
    keep_formatting: bool,
}

impl ClipboardManager {
    fn clamp_max_history_size(size: usize) -> usize {
        match size {
            0 => DEFAULT_MAX_HISTORY_SIZE,
            1..=100_000 => size,
            _ => 100_000,
        }
    }

    /// Loads the history file (or starts empty) with the given length limit.
    pub fn new(persistence_path: PathBuf, max_history_size: usize) -> Self {
        let mut manager = Self::unloaded(persistence_path, max_history_size);
        manager.load();
        manager
    }

    /// An empty manager that has not touched the disk yet: call [`Self::load`]. For the app,
    /// whose helper processes (every Super+V) must not read, move or delete anything.
    pub fn unloaded(persistence_path: PathBuf, max_history_size: usize) -> Self {
        // Normalize the requested max size and avoid huge allocations
        let max_size = Self::clamp_max_history_size(max_history_size);
        Self {
            history: Vec::new(),
            last_pasted_text: None,
            last_pasted_image_hash: None,
            last_added_text_hash: None,
            images: Store::beside(&persistence_path),
            persistence_path,
            saved_files: HashSet::new(),
            read_only: false,
            max_image_bytes: image_store::MAX_IMAGE_BYTES,
            max_unpinned_bytes: image_store::MAX_UNPINNED_BYTES,
            max_history_size: max_size,
            next_source: None,
            next_slot: None,
            keep_formatting: true,
        }
    }

    /// Other size limits for pictures: the largest one kept, and the most that unpinned ones
    /// take together.
    pub fn set_image_limits(&mut self, max_image_bytes: u64, max_unpinned_bytes: u64) {
        self.max_image_bytes = max_image_bytes;
        self.max_unpinned_bytes = max_unpinned_bytes;
    }

    /// The pictures' folder.
    pub fn images(&self) -> &Store {
        &self.images
    }

    /// Whether rich text items are written with their HTML (the default) or as plain text.
    pub fn set_keep_formatting(&mut self, keep: bool) {
        self.keep_formatting = keep;
    }

    /// Updates the maximum history size and enforces the new limit
    pub fn set_max_history_size(&mut self, new_size: usize) {
        let mut clamped = Self::clamp_max_history_size(new_size);
        // Do not set max less than number of pinned items; we won't delete pins automatically
        let pinned_count = self.history.iter().filter(|i| i.pinned).count();
        if clamped < pinned_count {
            eprintln!(
                "clipboard_manager: requested max history size ({}) is less than the number of pinned items ({}); increasing limit to preserve pinned items.",
                clamped,
                pinned_count
            );
            clamped = pinned_count;
        }
        self.max_history_size = clamped;
        let trimmed = self.enforce_history_limit();
        if trimmed {
            self.save_history();
        }
    }

    /// Gets the current maximum history size
    pub fn get_max_history_size(&self) -> usize {
        self.max_history_size
    }

    /// Reads the history file, moves pictures of an older one into files (after a backup) and
    /// deletes picture files nothing refers to.
    pub fn load(&mut self) {
        self.history.clear();
        self.read_only = false;
        self.remove_old_backups(BACKUP_KEEP);

        let content = match fs::read_to_string(&self.persistence_path) {
            Ok(content) => content,
            // No sweep: without a history nothing says which pictures are orphans, and one
            // that was moved aside can still be put back.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                eprintln!("Failed to read history file: {}", e);
                self.set_aside_unreadable();
                return;
            }
            Err(e) => {
                eprintln!("Failed to read history file (it is left alone): {}", e);
                self.read_only = true;
                return;
            }
        };
        let mut items = match serde_json::from_str::<Vec<ClipboardItem>>(&content) {
            Ok(items) => items,
            Err(e) => {
                eprintln!("Failed to parse history: {}", e);
                self.set_aside_unreadable();
                return;
            }
        };
        drop(content);

        let repaired = self.repair_images(&mut items);
        let migrated = self.migrate_inline_images(&mut items);

        // Reorder items so pinned come first while preserving order within each group
        let (mut pinned_items, unpinned_items): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|item| item.pinned);
        pinned_items.extend(unpinned_items);
        self.history = pinned_items;
        self.saved_files = self.referenced_files();

        // Ensure loaded history respects configured limit immediately
        let trimmed = self.enforce_history_limit();
        // Persist only when something changed, so disk stays in sync.
        if repaired || migrated || trimmed {
            self.save_history();
        }
        self.images.sweep(&self.referenced_files());

        // Initialize last_added_text_hash from the most recent item (even if pinned)
        // This prevents duplication on startup if the clipboard content matches the top item
        if let Some(first) = self.history.first() {
            match &first.content {
                ClipboardContent::Text(text) => {
                    self.last_added_text_hash = Some(calculate_hash(text));
                }
                ClipboardContent::RichText { plain, .. } => {
                    self.last_added_text_hash = Some(calculate_hash(plain));
                }
                ClipboardContent::Image { .. } => {}
            }
        }
    }

    /// Every picture file an item refers to.
    fn referenced_files(&self) -> HashSet<String> {
        self.history
            .iter()
            .flat_map(ClipboardItem::files)
            .cloned()
            .collect()
    }

    /// The history file is damaged: it and the pictures are renamed, never deleted, so that
    /// nothing is written over them.
    fn set_aside_unreadable(&mut self) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let aside = |path: &Path| {
            let mut name = path.as_os_str().to_owned();
            name.push(format!(".unreadable-{stamp}"));
            PathBuf::from(name)
        };
        let to = aside(&self.persistence_path);
        if let Err(e) = fs::rename(&self.persistence_path, &to) {
            eprintln!("Could not set the damaged history aside (it is left alone): {e}");
            self.read_only = true;
            return;
        }
        eprintln!("The damaged history is kept as {}", to.display());
        if self.images.dir().is_dir() {
            let _ = fs::rename(self.images.dir(), aside(self.images.dir()));
        }
    }

    /// Drops picture items whose file is gone, and takes back the file of an item that lost its
    /// name (an older build wrote the history in between). Returns whether anything changed.
    fn repair_images(&self, items: &mut Vec<ClipboardItem>) -> bool {
        // Without the folder nothing can be said about the files: keep the items.
        let folder = self.images.dir().is_dir();
        let images = &self.images;
        let mut changed = false;
        items.retain_mut(|item| {
            let ClipboardContent::Image {
                base64,
                file,
                thumb_file,
                ..
            } = &mut item.content
            else {
                return true;
            };
            if !base64.is_empty() {
                return true;
            }
            if let Some(name) = file.as_deref() {
                if !image_store::is_store_name(name) || (folder && !images.exists(name)) {
                    changed = true;
                    return false;
                }
            } else {
                let name = image_store::picture_name(&item.id);
                if !images.exists(&name) {
                    changed = true;
                    return false;
                }
                *file = Some(name);
                let thumb = image_store::thumb_name(&item.id);
                if images.exists(&thumb) {
                    *thumb_file = Some(thumb);
                }
                changed = true;
            }
            if let Some(name) = thumb_file.as_deref() {
                if folder && !images.exists(name) {
                    *thumb_file = None;
                    changed = true;
                }
            }
            true
        });
        changed
    }

    /// Moves the base64 pictures of an older history file into files. The history file is
    /// copied first; without that copy nothing is moved. A picture that cannot be written stays
    /// inline. Returns whether anything moved.
    fn migrate_inline_images(&self, items: &mut [ClipboardItem]) -> bool {
        let inline = items.iter().any(|item| {
            matches!(&item.content,
                ClipboardContent::Image { base64, file: None, .. } if !base64.is_empty())
        });
        if !inline {
            return false;
        }
        match self.back_up() {
            Ok(to) => println!(
                "[images] moving the history's pictures into files; the old history is kept as {}",
                to.display()
            ),
            Err(e) => {
                eprintln!("[images] could not back up the history, pictures stay inline: {e}");
                return false;
            }
        }
        let mut moved = false;
        for item in items {
            let ClipboardContent::Image {
                base64,
                file,
                thumb,
                thumb_file,
                ..
            } = &mut item.content
            else {
                continue;
            };
            if file.is_some() {
                continue;
            }
            let Some(bytes) = image_store::decode_base64(base64) else {
                continue;
            };
            let stem = if image_store::is_store_name(&image_store::picture_name(&item.id)) {
                item.id.clone()
            } else {
                Uuid::new_v4().to_string()
            };
            let name = image_store::picture_name(&stem);
            if let Err(e) = self.images.write(&name, &bytes) {
                eprintln!("[images] could not write a picture, it stays inline: {e}");
                continue;
            }
            *file = Some(name);
            *base64 = String::new();
            moved = true;
            if let Some(small) = thumb.as_deref().and_then(image_store::decode_base64) {
                let name = image_store::thumb_name(&stem);
                if self.images.write(&name, &small).is_ok() {
                    *thumb_file = Some(name);
                    *thumb = None;
                }
            }
        }
        moved
    }

    fn backup_path(&self, number: u32) -> PathBuf {
        let mut name = self.persistence_path.as_os_str().to_owned();
        name.push(BACKUP_SUFFIX);
        if number > 0 {
            name.push(format!(".{number}"));
        }
        PathBuf::from(name)
    }

    /// Copies the history file to the first free backup name.
    fn back_up(&self) -> io::Result<PathBuf> {
        let to = (0..MAX_BACKUPS)
            .map(|n| self.backup_path(n))
            .find(|path| !path.exists())
            .unwrap_or_else(|| self.backup_path(MAX_BACKUPS - 1));
        let mut from = fs::File::open(&self.persistence_path)?;
        image_store::write_private(&to, |file| io::copy(&mut from, file).map(|_| ()))?;
        Ok(to)
    }

    /// Deletes backups of at least this age.
    fn remove_old_backups(&self, age: Duration) {
        for path in (0..MAX_BACKUPS).map(|n| self.backup_path(n)) {
            let old = fs::metadata(&path)
                .and_then(|m| m.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|elapsed| elapsed >= age));
            if old {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Writes the history file in one step, then deletes the pictures it no longer refers to.
    pub fn save_history(&mut self) {
        if self.read_only {
            eprintln!("Not saving: the history file could not be read at start");
            return;
        }
        if let Some(parent) = self.persistence_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        // Writing through a symlink keeps the link.
        let path = fs::canonicalize(&self.persistence_path)
            .unwrap_or_else(|_| self.persistence_path.clone());
        let written = image_store::write_private(&path, |file| {
            serde_json::to_writer_pretty(&mut *file, &self.history)?;
            file.flush()
        });
        if let Err(e) = written {
            eprintln!("Failed to save history: {}", e);
            return;
        }
        let now = self.referenced_files();
        for gone in self.saved_files.difference(&now) {
            self.images.remove(gone);
        }
        self.saved_files = now;
    }

    // --- Monitoring / Reading ---

    /// The text on the system clipboard now.
    pub fn get_current_text(&mut self) -> Result<String, arboard::Error> {
        // Returns arboard's own error: the clipboard watcher (app/watchers.rs) expects it.
        Clipboard::new()?.get_text()
    }

    /// Try to get HTML content from clipboard. Returns None if not available.
    pub fn get_current_html(&self) -> Option<String> {
        let mut clipboard = get_system_clipboard().ok()?;
        clipboard.get().html().ok()
    }

    /// The image on the system clipboard now, with its hash, if there is one.
    pub fn get_current_image(
        &mut self,
    ) -> Result<Option<(ImageData<'static>, u64)>, arboard::Error> {
        let mut clipboard = Clipboard::new()?;

        match clipboard.get_image() {
            Ok(image) => {
                let hash = calculate_hash(&image.bytes);
                let owned = ImageData {
                    width: image.width,
                    height: image.height,
                    bytes: image.bytes.into_owned().into(),
                };
                Ok(Some((owned, hash)))
            }
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(e) => Err(e),
        }
    }

    // --- Adding Items ---

    /// The device the next added item comes from (clipsync said so), or `None` for a local
    /// copy. Used up by the next `add_text` or `add_image`, whether it adds an item or not.
    pub fn set_next_source(&mut self, source: Option<crate::clipsync_feed::ItemSource>) {
        self.next_source = source;
    }

    /// The incoming-image tile the next added item replaces, if any: the item goes where the
    /// tile was (tile_order.rs), not to the top. Used up like [`Self::set_next_source`].
    pub fn set_next_slot(&mut self, slot: Option<crate::tile_order::TileKey>) {
        self.next_slot = slot;
    }

    /// Add text content to history, with optional HTML for rich text
    pub fn add_text(&mut self, text: String, html: Option<String>) -> Option<ClipboardItem> {
        let source = self.next_source.take();
        let slot = self.next_slot.take();
        if self.should_skip_text(&text) {
            return None;
        }

        let text_hash = calculate_hash(&text);

        // Rapid copy detection
        if Some(text_hash) == self.last_added_text_hash {
            return None;
        }

        // Check if this exact text is already the most recent non-pinned item
        // If so, skip entirely - no need to add or move
        if self.is_duplicate_text(&text) {
            self.last_added_text_hash = Some(text_hash);
            return None;
        }

        // Check if this text exists elsewhere in history (not at top)
        // If so, remove the old entry so we can add fresh at top
        self.remove_duplicate_text_from_history(&text);

        // Create new item - use RichText if HTML is available, otherwise plain Text
        let mut item = match html {
            Some(html_content) if !html_content.trim().is_empty() => {
                ClipboardItem::new_rich_text(text, html_content)
            }
            _ => ClipboardItem::new_text(text),
        };
        item.source = source;
        let item = self.insert_item(item, slot);

        self.last_added_text_hash = Some(text_hash);

        Some(item)
    }

    /// Adds an image to the history unless it is the one just pasted or already the newest. The
    /// picture goes into a file; one over the size limit is stored scaled down.
    pub fn add_image(&mut self, image_data: ImageData<'_>, hash: u64) -> Option<ClipboardItem> {
        let source = self.next_source.take();
        let slot = self.next_slot.take();
        if self.should_skip_image(hash) {
            return None;
        }

        let (width, height) = (image_data.width as u32, image_data.height as u32);
        // Takes the pixels over without copying them (None if the size does not match).
        let rgba = image::RgbaImage::from_raw(width, height, image_data.bytes.into_owned())?;
        let id = Uuid::new_v4().to_string();
        let name = image_store::picture_name(&id);
        let saved = self
            .images
            .save_picture(&name, &rgba, self.max_image_bytes)
            .map_err(|e| eprintln!("[images] {e}"))
            .ok()?;

        // A scaled picture is what a paste will write: its hash is the one to recognise.
        let (stored, hash, shrunk_from) = match &saved.scaled {
            Some(small) => (
                small,
                calculate_hash(&small.as_raw().as_slice()),
                Some([width, height]),
            ),
            None => (&rgba, hash, None),
        };
        let thumb_file = crate::thumbnail::thumbnail(stored).and_then(|png| {
            let name = image_store::thumb_name(&id);
            self.images.write(&name, &png).ok().map(|()| name)
        });
        let content = ClipboardContent::Image {
            base64: String::new(),
            width: saved.width,
            height: saved.height,
            file: Some(name),
            thumb: None,
            thumb_file,
            has_alpha: crate::thumbnail::has_alpha(stored.as_raw()),
            shrunk_from,
        };
        // The hash is kept in the preview string: it persists across sessions without a field
        // of its own, as older history files have it.
        let preview = format!("Image ({}x{}) #{}", saved.width, saved.height, hash);
        let mut item = ClipboardItem::create(content, preview);
        item.id = id;
        item.source = source;

        Some(self.insert_item(item, slot))
    }

    // --- State Management Helpers ---

    fn should_skip_text(&mut self, text: &str) -> bool {
        if text.trim().is_empty() {
            return true;
        }

        // Skip internal GIF cache URIs
        if text.contains(FILE_URI_PREFIX) && GIF_CACHE_MARKERS.iter().any(|m| text.contains(m)) {
            eprintln!("[ClipboardManager] Skipping GIF cache URI");
            return true;
        }

        // Skip self-pasted content
        if let Some(ref pasted) = self.last_pasted_text {
            if pasted == text {
                self.last_pasted_text = None;
                return true;
            }
            // Clipboard has changed to something else; the paste echo window has passed.
            self.last_pasted_text = None;
        }

        false
    }

    fn should_skip_image(&mut self, hash: u64) -> bool {
        // Check if just pasted
        if let Some(pasted_hash) = self.last_pasted_image_hash {
            if pasted_hash == hash {
                self.last_pasted_image_hash = None;
                return true;
            }
        }

        // Check if it's the exact same image as the most recent non-pinned item
        if let Some(item) = self.history.iter().find(|item| !item.pinned) {
            if let Some(item_hash) = item.extract_image_hash() {
                if item_hash == hash {
                    return true;
                }
            }
        }

        false
    }

    fn is_duplicate_text(&self, text: &str) -> bool {
        // Check only the very first non-pinned item for exact match logic
        // used in rapid detection
        if let Some(item) = self.history.iter().find(|item| !item.pinned) {
            match &item.content {
                ClipboardContent::Text(t) if t == text => return true,
                ClipboardContent::RichText { plain, .. } if plain == text => return true,
                _ => {}
            }
        }
        false
    }

    fn remove_duplicate_text_from_history(&mut self, text: &str) {
        if let Some(pos) = self.history.iter().position(|item| {
            if item.pinned {
                return false;
            }
            match &item.content {
                ClipboardContent::Text(t) => t == text,
                ClipboardContent::RichText { plain, .. } => plain == text,
                _ => false,
            }
        }) {
            self.history.remove(pos);
        }
    }

    /// Puts a new item at the top of the unpinned items, or, when it replaces an incoming-image
    /// tile (`slot`), where that tile was (tile_order.rs). Returns the item as stored.
    fn insert_item(&mut self, mut item: ClipboardItem, slot: Option<TileKey>) -> ClipboardItem {
        // Insert after pinned items (first non-pinned slot)
        // If all items are pinned, insert at the end to preserve pinned ordering
        let first_unpinned = self
            .history
            .iter()
            .position(|i| !i.pinned)
            .unwrap_or(self.history.len());
        let insert_pos = match &slot {
            Some(key) => {
                let unpinned = self.history[first_unpinned..]
                    .iter()
                    .map(|i| (i.timestamp.timestamp_millis(), i.slot.as_ref()));
                let at = first_unpinned + tile_order::position(unpinned, key);
                // Its time stays between its neighbours', so a list sorted by time (unpin does
                // that) keeps the order.
                let newest = (at > first_unpinned).then(|| self.history[at - 1].timestamp);
                let oldest = self.history.get(at).map(|i| i.timestamp);
                if let Some(newest) = newest {
                    item.timestamp = item.timestamp.min(newest);
                }
                if let Some(oldest) = oldest {
                    item.timestamp = item.timestamp.max(oldest);
                }
                at
            }
            None => first_unpinned,
        };
        item.slot = slot;
        self.history.insert(insert_pos, item.clone());

        // Trim history
        self.enforce_history_limit();
        self.enforce_image_budget();
        self.save_history();
        item
    }

    /// Enforce the configured history size. Returns true if trimming occurred.
    fn enforce_history_limit(&mut self) -> bool {
        let before = self.history.len();
        while self.history.len() > self.max_history_size {
            // Remove from the end, skipping pinned items if possible
            if let Some(pos) = self.history.iter().rposition(|i| !i.pinned) {
                self.history.remove(pos);
            } else {
                // All items are pinned. We stopped removing to avoid deleting pins.
                break;
            }
        }
        self.history.len() != before
    }

    /// Keeps the pictures of unpinned items within their total: the newest one always stays,
    /// older ones that do not fit leave the history.
    fn enforce_image_budget(&mut self) {
        let images = &self.images;
        let budget = self.max_unpinned_bytes;
        let mut used = 0u64;
        let mut kept = false;
        self.history.retain(|item| {
            if item.pinned {
                return true;
            }
            let size: u64 = item.files().map(|name| images.size(name)).sum();
            if size == 0 {
                return true;
            }
            if kept && used + size > budget {
                return false;
            }
            used += size;
            kept = true;
            true
        });
    }

    // --- Accessors ---

    /// All items, pinned first, each group newest first.
    pub fn get_history(&self) -> Vec<ClipboardItem> {
        self.history.clone()
    }

    /// The picture of an image item.
    pub fn image_png(&self, item: &ClipboardItem) -> Result<Png, String> {
        let ClipboardContent::Image { base64, file, .. } = &item.content else {
            return Err("that item is not a picture".to_string());
        };
        if let Some(name) = file {
            return self
                .images
                .path(name)
                .filter(|path| path.is_file())
                .map(Png::File)
                .ok_or_else(|| "the picture's file is missing".to_string());
        }
        image_store::decode_base64(base64)
            .map(|bytes| Png::Bytes(bytes.into()))
            .ok_or_else(|| "the picture cannot be read".to_string())
    }

    /// Image items with no thumbnail yet (history files from before B43, and small pictures,
    /// which never get one): their id and picture, for [`crate::thumbnail::for_stored`] off the
    /// UI thread.
    pub fn images_without_thumbs(&self) -> Vec<(String, Png)> {
        self.history
            .iter()
            .filter(|item| {
                matches!(
                    &item.content,
                    ClipboardContent::Image {
                        thumb: None,
                        thumb_file: None,
                        ..
                    }
                )
            })
            .filter_map(|item| Some((item.id.clone(), self.image_png(item).ok()?)))
            .collect()
    }

    /// Stores what [`crate::thumbnail::for_stored`] found for an image item. Returns whether
    /// anything changed (then save and tell the list).
    pub fn set_thumb(&mut self, id: &str, small: Option<Vec<u8>>, alpha: bool) -> bool {
        let Some(item) = self.history.iter_mut().find(|item| item.id == id) else {
            return false;
        };
        let ClipboardContent::Image {
            file,
            thumb_file,
            has_alpha,
            ..
        } = &mut item.content
        else {
            return false;
        };
        let mut changed = *has_alpha != alpha;
        *has_alpha = alpha;
        // Only a picture in the store gets a thumbnail file, named after it.
        let stem = file.as_deref().and_then(|name| name.strip_suffix(".png"));
        if let (Some(small), Some(stem), None) = (small, stem, thumb_file.as_ref()) {
            let name = image_store::thumb_name(stem);
            if self.images.write(&name, &small).is_ok() {
                *thumb_file = Some(name);
                changed = true;
            }
        }
        changed
    }

    /// Records which device an item came from (clipsync said so after the item was added).
    /// False when the item is gone or already has a source.
    pub fn set_source(&mut self, id: &str, source: crate::clipsync_feed::ItemSource) -> bool {
        match self.history.iter_mut().find(|item| item.id == id) {
            Some(item) if item.source.is_none() => {
                item.source = Some(source);
                self.save_history();
                true
            }
            _ => false,
        }
    }

    /// The item with this id.
    pub fn get_item(&self, id: &str) -> Option<&ClipboardItem> {
        self.history.iter().find(|item| item.id == id)
    }

    /// Removes every item that is not pinned, and the backup of an older history.
    pub fn clear(&mut self) {
        self.history.retain(|item| item.pinned);
        self.save_history();
        self.remove_old_backups(Duration::ZERO);
    }

    /// Removes the item with this id.
    pub fn remove_item(&mut self, id: &str) {
        self.history.retain(|item| item.id != id);
        self.save_history();
    }

    /// Pins or unpins an item; returns it as it is now.
    pub fn toggle_pin(&mut self, id: &str) -> Option<ClipboardItem> {
        // Find the item and toggle its pin status
        let pos = self.history.iter().position(|i| i.id == id)?;
        self.history[pos].pinned = !self.history[pos].pinned;

        // Reposition the item so the invariant
        let item = self.history.remove(pos);
        let insert_pos = self
            .history
            .iter()
            .position(|i| !i.pinned)
            .unwrap_or(self.history.len());
        self.history.insert(insert_pos, item);

        let item_clone = self.history[insert_pos].clone();
        self.save_history();
        Some(item_clone)
    }

    /// Move an item to the top of the history (respecting pinned items)
    /// If the item is pinned, it moves to the top of pinned items
    /// If not pinned, it moves to the first non-pinned position
    pub fn move_item_to_top(&mut self, id: &str) -> bool {
        // Find the item's current position
        let current_pos = match self.history.iter().position(|i| i.id == id) {
            Some(pos) => pos,
            None => return false, // Item not found
        };
        // Determine where we *would* insert based on pinned status, without mutating yet
        let item_pinned = self.history[current_pos].pinned;
        let insert_pos = if item_pinned {
            // Move to top of pinned items (position 0)
            0
        } else {
            // Move to first non-pinned position (right after all pinned items)
            self.history
                .iter()
                .position(|i| !i.pinned)
                .unwrap_or(self.history.len())
        };
        // If the item is already at the correct position, avoid unnecessary mutation and I/O
        if insert_pos == current_pos {
            return true;
        }
        // Now actually move the item
        let item = self.history.remove(current_pos);
        self.history.insert(insert_pos, item);
        self.save_history();
        true
    }

    /// The auto-delete setting: removes unpinned items older than the interval; true if any went.
    pub fn cleanup_old_items(&mut self, interval_minutes: u64) -> bool {
        if interval_minutes == 0 {
            return false;
        }

        let now = Utc::now();
        let mut changed = false;

        // Use a more robust time comparison
        self.history.retain(|item| {
            if item.pinned {
                return true;
            }

            let age_seconds = now.signed_duration_since(item.timestamp).num_seconds();
            let interval_seconds = (interval_minutes * 60) as i64;
            let keep = age_seconds < interval_seconds;

            if !keep {
                changed = true;
                println!(
                    "[ClipboardManager] Auto-deleting old item: {} (age: {}s, limit: {}s)",
                    item.id, age_seconds, interval_seconds
                );
            }
            keep
        });

        if changed {
            self.save_history();
        }

        changed
    }

    // --- Paste Logic ---

    /// Remembers what Win11Clip is about to put on the clipboard, so the watcher does not add it
    /// again as a new copy.
    pub fn mark_as_pasted(&mut self, item: &ClipboardItem) {
        match &item.content {
            ClipboardContent::Text(text) => {
                self.last_pasted_text = Some(text.clone());
                self.last_pasted_image_hash = None;
            }
            ClipboardContent::RichText { plain, html: _ } => {
                self.last_pasted_text = Some(plain.clone());
                self.last_pasted_image_hash = None;
            }
            ClipboardContent::Image { .. } => {
                if let Some(hash) = item.extract_image_hash() {
                    self.last_pasted_image_hash = Some(hash);
                }
                self.last_pasted_text = None;
            }
        }
    }

    /// Remembers an image (RGBA bytes, hashed as the watcher hashes them) that Win11Clip is about
    /// to put back on the clipboard, so the watcher does not add it as a new copy.
    pub fn mark_image_bytes_as_pasted(&mut self, rgba: &[u8]) {
        self.last_pasted_image_hash = Some(calculate_hash(&rgba));
        self.last_pasted_text = None;
    }

    /// The watcher knows the clipboard holds the image Win11Clip wrote and does not read it: the
    /// mark left for that read is used up, so a later copy of the same picture counts.
    pub fn forget_pasted_image(&mut self) {
        self.last_pasted_image_hash = None;
    }

    /// Puts a pick (emoji, symbol, kaomoji) on the CLIPBOARD selection only. Unlike
    /// [`Self::set_text_robust`] it leaves the PRIMARY selection (what is selected, for
    /// middle-click) alone: a pick is only on its way to the target, it is not a copy.
    pub fn set_pick_text(&self, text: &str) -> Result<(), String> {
        get_system_clipboard()?
            .set_text(text)
            .map_err(|e| e.to_string())
    }

    /// Mark a specific text as pasted (to prevent it from appearing in history)
    /// Used for emojis/special insertions
    pub fn mark_text_as_pasted(&mut self, text: &str) {
        self.last_pasted_text = Some(text.to_string());
        self.last_added_text_hash = Some(calculate_hash(&text));
    }

    /// Puts an item on the system clipboard for a paste (marked as pasted first).
    pub fn prepare_item_for_paste(&mut self, item: &ClipboardItem) -> Result<(), String> {
        self.put_item_on_clipboard(item)?;

        // 3. Move item to top of history so it's easily accessible for repeated use
        self.move_item_to_top(&item.id);

        Ok(())
    }

    /// Writes `item` to the system clipboard without moving it in the history (Send to
    /// devices: the popup stays open, and a row that jumped to the top would move every row
    /// under the pointer). Marked as pasted first, so the monitor does not add it again.
    pub fn put_item_on_clipboard(&mut self, item: &ClipboardItem) -> Result<(), String> {
        // 1. Prevent loop: Mark as pasted before OS action
        self.mark_as_pasted(item);

        // 2. Write content to OS clipboard
        match &item.content {
            ClipboardContent::Text(text) => {
                self.set_text_robust(text)?;
            }
            ClipboardContent::RichText { plain, html } => {
                if self.keep_formatting {
                    // HTML with the plain text as fallback. It stays on offer because the app
                    // holds a clipboard handle for its whole life (main.rs, Win11Clip B22).
                    self.set_html_robust(html, plain)?;
                } else {
                    self.set_text_robust(plain)?;
                }
            }
            ClipboardContent::Image { .. } => {
                let written = self
                    .image_png(item)
                    .and_then(|png| crate::clipboard_image::set_png(&png));
                if let Err(e) = written {
                    self.forget_pasted_image();
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    /// Robustly set text to clipboard using in-memory clipboard.
    pub fn set_text_robust(&self, text: &str) -> Result<(), String> {
        let mut clipboard = get_system_clipboard()?;
        clipboard.set_text(text).map_err(|e| e.to_string())?;

        // On Linux, we also populate the Primary selection.
        // GTK4 applications on Wayland often rely on the Primary selection for
        // middle-click pastes and sometimes fallback text insertion.
        #[cfg(target_os = "linux")]
        {
            use arboard::{LinuxClipboardKind, SetExtLinux};
            let _ = clipboard
                .set()
                .clipboard(LinuxClipboardKind::Primary)
                .text(text);
        }

        Ok(())
    }

    /// Robustly set HTML to clipboard using in-memory clipboard.
    pub fn set_html_robust(&self, html: &str, plain: &str) -> Result<(), String> {
        let mut clipboard = get_system_clipboard()?;
        clipboard
            .set_html(html, Some(plain))
            .map_err(|e| e.to_string())?;

        // Also write the plain fallback to Primary selection for robust native GTK4 pasting.
        #[cfg(target_os = "linux")]
        {
            use arboard::{LinuxClipboardKind, SetExtLinux};
            let _ = clipboard
                .set()
                .clipboard(LinuxClipboardKind::Primary)
                .text(plain);
        }

        Ok(())
    }
}
