//! The clipboard history: items (text, rich text, images), pins, the history file, and reading
//! and writing the system clipboard. The paste keystroke itself is `input_simulator`'s job.

use arboard::{Clipboard, ImageData};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::{DateTime, Utc};
use image::{DynamicImage, ImageFormat};
use serde::{Deserialize, Serialize};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::PathBuf;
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
    /// Image as base64 encoded PNG
    Image {
        base64: String,
        width: u32,
        height: u32,
        /// A small copy for the list (thumbnail.rs), base64 PNG; absent when the picture is
        /// small already (the list then shows `base64`) and in history files from before B43.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thumb: Option<String>,
        /// Any pixel not fully opaque: the row shows the surface colour behind it, not a blur.
        #[serde(default)]
        has_alpha: bool,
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

    /// An image item: base64 data and size; the content hash is kept in its preview text.
    pub fn new_image(
        base64: String,
        width: u32,
        height: u32,
        hash: u64,
        thumb: Option<String>,
        has_alpha: bool,
    ) -> Self {
        // We store the hash in the preview string to persist it across sessions
        // without breaking the serialization schema of existing data.
        let preview = format!("Image ({}x{}) #{}", width, height, hash);

        Self::create(
            ClipboardContent::Image {
                base64,
                width,
                height,
                thumb,
                has_alpha,
            },
            preview,
        )
    }

    fn create(content: ClipboardContent, preview: String) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            content,
            timestamp: Utc::now(),
            pinned: false,
            preview,
            source: None,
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
    /// Maximum number of history items to keep
    max_history_size: usize,
    /// See [`ClipboardManager::set_next_source`].
    next_source: Option<crate::clipsync_feed::ItemSource>,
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
        // Normalize the requested max size and avoid huge allocations
        let max_size = Self::clamp_max_history_size(max_history_size);
        let mut manager = Self {
            history: Vec::with_capacity(max_size),
            last_pasted_text: None,
            last_pasted_image_hash: None,
            last_added_text_hash: None,
            persistence_path,
            max_history_size: max_size,
            next_source: None,
        };
        manager.load_history();
        manager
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

    fn load_history(&mut self) {
        if !self.persistence_path.exists() {
            return;
        }

        match fs::read_to_string(&self.persistence_path) {
            Ok(content) => {
                match serde_json::from_str::<Vec<ClipboardItem>>(&content) {
                    Ok(items) => {
                        // Reorder items so pinned come first while preserving order within each group
                        let mut pinned_items = Vec::new();
                        let mut unpinned_items = Vec::new();

                        for item in items {
                            if item.pinned {
                                pinned_items.push(item);
                            } else {
                                unpinned_items.push(item);
                            }
                        }

                        pinned_items.extend(unpinned_items);
                        self.history = pinned_items;
                        // Ensure loaded history respects configured limit immediately
                        let history_trimmed = self.enforce_history_limit();
                        // If the loaded history was trimmed, persist it so disk stays in sync.
                        // Avoid saving when nothing changed.
                        if history_trimmed {
                            self.save_history();
                        }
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
                                ClipboardContent::Image { .. } => {
                                    if let Some(_hash) = first.extract_image_hash() {
                                        // We don't have a separate last_added_image_hash,
                                        // but we can at least avoid text hash collision
                                        self.last_added_text_hash = None;
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => eprintln!("Failed to parse history: {}", e),
                }
            }
            Err(e) => eprintln!("Failed to read history file: {}", e),
        }
    }

    /// Writes the history file.
    pub fn save_history(&self) {
        match serde_json::to_string_pretty(&self.history) {
            Ok(content) => {
                if let Some(parent) = self.persistence_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Err(e) = fs::write(&self.persistence_path, content) {
                    eprintln!("Failed to save history: {}", e);
                }
            }
            Err(e) => eprintln!("Failed to serialize history: {}", e),
        }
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

    /// Add text content to history, with optional HTML for rich text
    pub fn add_text(&mut self, text: String, html: Option<String>) -> Option<ClipboardItem> {
        let source = self.next_source.take();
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
        self.insert_item(item.clone());

        self.last_added_text_hash = Some(text_hash);

        Some(item)
    }

    /// Adds an image to the history unless it is the one just pasted or already the newest.
    pub fn add_image(&mut self, image_data: ImageData<'_>, hash: u64) -> Option<ClipboardItem> {
        let source = self.next_source.take();
        if self.should_skip_image(hash) {
            return None;
        }

        let (base64_image, thumb, has_alpha) = self.convert_image_to_base64(&image_data)?;

        let mut item = ClipboardItem::new_image(
            base64_image,
            image_data.width as u32,
            image_data.height as u32,
            hash,
            thumb,
            has_alpha,
        );
        item.source = source;

        self.insert_item(item.clone());
        Some(item)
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

    /// The picture as a base64 PNG, its thumbnail (thumbnail.rs) and whether it has
    /// transparency.
    fn convert_image_to_base64(
        &self,
        image_data: &ImageData<'_>,
    ) -> Option<(String, Option<String>, bool)> {
        let rgba = image::RgbaImage::from_raw(
            image_data.width as u32,
            image_data.height as u32,
            image_data.bytes.to_vec(),
        )?; // Returns None if dimensions don't match bytes
        let thumb = crate::thumbnail::thumbnail(&rgba);
        let has_alpha = crate::thumbnail::has_alpha(rgba.as_raw());

        let mut buffer = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(rgba)
            .write_to(&mut buffer, ImageFormat::Png)
            .ok()?;
        Some((BASE64.encode(buffer.get_ref()), thumb, has_alpha))
    }

    fn insert_item(&mut self, item: ClipboardItem) {
        // Insert after pinned items (first non-pinned slot)
        // If all items are pinned, insert at the end to preserve pinned ordering
        let insert_pos = self
            .history
            .iter()
            .position(|i| !i.pinned)
            .unwrap_or(self.history.len());
        self.history.insert(insert_pos, item);

        // Trim history
        self.enforce_history_limit();
        self.save_history();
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

    // --- Accessors ---

    /// All items, pinned first, each group newest first.
    pub fn get_history(&self) -> Vec<ClipboardItem> {
        self.history.clone()
    }

    /// Image items with no thumbnail yet (history files from before B43, and small pictures,
    /// which never get one): their id and base64 PNG, for [`crate::thumbnail::for_stored`] off
    /// the UI thread.
    pub fn images_without_thumbs(&self) -> Vec<(String, String)> {
        self.history
            .iter()
            .filter_map(|item| match &item.content {
                ClipboardContent::Image {
                    base64,
                    thumb: None,
                    ..
                } => Some((item.id.clone(), base64.clone())),
                _ => None,
            })
            .collect()
    }

    /// Stores what [`crate::thumbnail::for_stored`] found for an image item. Returns whether
    /// anything changed (then save and tell the list).
    pub fn set_thumb(&mut self, id: &str, new_thumb: Option<String>, alpha: bool) -> bool {
        let Some(item) = self.history.iter_mut().find(|item| item.id == id) else {
            return false;
        };
        let ClipboardContent::Image {
            thumb, has_alpha, ..
        } = &mut item.content
        else {
            return false;
        };
        if *thumb == new_thumb && *has_alpha == alpha {
            return false;
        }
        *thumb = new_thumb;
        *has_alpha = alpha;
        true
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

    /// Removes every item that is not pinned.
    pub fn clear(&mut self) {
        self.history.retain(|item| item.pinned);
        self.save_history();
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
                // Set HTML with plain text as fallback - this preserves formatting
                self.set_html_robust(html, plain)?;
            }
            ClipboardContent::Image {
                base64,
                width,
                height,
                ..
            } => {
                self.set_image_robust(base64, *width, *height)?;
            }
        }
        Ok(())
    }

    fn set_image_robust(&self, base64_str: &str, width: u32, height: u32) -> Result<(), String> {
        let bytes = BASE64
            .decode(base64_str)
            .map_err(|e| format!("Base64 decode failed: {}", e))?;

        let mut clipboard = get_system_clipboard()?;
        let img =
            image::load_from_memory(&bytes).map_err(|e| format!("Image load failed: {}", e))?;
        let rgba = img.to_rgba8();
        let expected_bytes = rgba.into_raw();

        let image_data = ImageData {
            width: width as usize,
            height: height as usize,
            bytes: expected_bytes.into(),
        };

        clipboard.set_image(image_data).map_err(|e| e.to_string())?;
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
