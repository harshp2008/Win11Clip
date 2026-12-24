//! Errors of this module and `Utils`, the small file and process helpers every handler uses.

use super::*;

// =============================================================================
// Error Handling
// =============================================================================

/// Why registering a shortcut failed.
#[derive(Debug)]
pub enum ShortcutError {
    Io(io::Error),
    CommandFailed(String),
    DependencyMissing(String),
    UnsupportedEnvironment(String),
    ParseError(String),
}

impl From<io::Error> for ShortcutError {
    fn from(err: io::Error) -> Self {
        ShortcutError::Io(err)
    }
}

impl std::fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShortcutError::Io(e) => write!(f, "I/O error: {}", e),
            ShortcutError::CommandFailed(msg) => write!(f, "Command failed: {}", msg),
            ShortcutError::DependencyMissing(dep) => write!(f, "Required tool missing: {}", dep),
            ShortcutError::UnsupportedEnvironment(env) => {
                write!(f, "Unsupported environment: {}", env)
            }
            ShortcutError::ParseError(msg) => write!(f, "Parse error: {}", msg),
        }
    }
}

impl std::error::Error for ShortcutError {}

pub(super) type Result<T> = std::result::Result<T, ShortcutError>;

// =============================================================================
// Utilities
// =============================================================================

pub(super) struct Utils;

impl Utils {
    pub(super) fn command_exists(cmd: &str) -> bool {
        Command::new("which")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub(super) fn run(cmd: &str, args: &[&str]) -> Result<String> {
        let output = Command::new(cmd).args(args).output()?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            Err(ShortcutError::CommandFailed(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ))
        }
    }

    /// Atomically modifies a file using a temporary file and rename.
    ///
    /// Preserves file permissions and creates a backup of the original file.
    /// Returns `Ok(true)` if the file was modified, `Ok(false)` if no changes were needed,
    /// or an error if the operation failed.
    pub(super) fn modify_file_atomic<F>(path: &Path, modify_fn: F) -> Result<bool>
    where
        F: FnOnce(&str) -> Result<Option<String>>,
    {
        // 1. Ensure parent directory exists
        if let Some(parent) = path.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent)?;
            }
        }

        // 2. Read existing content or default to empty
        let (content, original_permissions) = if path.exists() {
            let content = fs::read_to_string(path)?;
            let perms = fs::metadata(path).ok().map(|m| m.permissions());
            (content, perms)
        } else {
            (String::new(), None)
        };

        // 3. Apply modification
        let new_content = match modify_fn(&content)? {
            Some(c) => c,
            None => return Ok(false), // No changes needed
        };

        // Don't write if content hasn't changed
        if new_content == content {
            return Ok(false);
        }

        let parent = path.parent().unwrap_or_else(|| Path::new("."));

        // 4. Create backup of existing file
        if path.exists() {
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let backup_path = parent.join(format!(
                ".{}.backup.{}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                timestamp
            ));
            // Best-effort backup - don't fail if we can't create it, but log warning
            if let Err(e) = fs::copy(path, &backup_path) {
                eprintln!("[ShortcutManager] Warning: Failed to create backup: {}", e);
            }
        }

        // 5. Write to temporary file in the same directory (required for atomic rename)
        let temp_file_name = format!(
            ".{}.tmp.{}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            Uuid::new_v4()
        );
        let temp_path = parent.join(&temp_file_name);

        // Write content and ensure it's flushed to disk
        {
            let mut file = fs::File::create(&temp_path)?;
            file.write_all(new_content.as_bytes())?;
            file.sync_all()?;
        }

        // 6. Restore original permissions if they existed, or set safe defaults (0644)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Some(perms) = original_permissions {
                let _ = fs::set_permissions(&temp_path, perms);
            } else {
                // Default to user read/write, group/others read (0644)
                let _ = fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o644));
            }
        }

        // 7. Atomic rename
        if let Err(e) = fs::rename(&temp_path, path) {
            // Clean up temp file on failure
            let _ = fs::remove_file(&temp_path);
            return Err(ShortcutError::Io(e));
        }

        Ok(true)
    }
}
