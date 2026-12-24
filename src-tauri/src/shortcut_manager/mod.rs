//! Desktop keyboard shortcuts (Super+V, Super+. and the other picker keys): registering them in
//! whichever desktop is running, finding conflicting bindings, and the Setup Wizard's commands.
//!
//! Files of this folder:
//! - `mod.rs`: `register_global_shortcut` (called at start), the `ShortcutHandler` trait, picking
//!   the handler for this desktop (`detect_handler`), and the Tauri commands the wizard calls
//! - `entries.rs`: the shortcuts, the command line each runs, and the forms earlier releases wrote
//! - `util.rs`: errors and file/process helpers
//! - one file per desktop: `gsettings.rs` (GNOME, Budgie, Deepin, Cinnamon), `kde.rs`, `xfce.rs`,
//!   `mate.rs`, `cosmic.rs`, `lxqt.rs`, `lxde.rs`, `tiling.rs` (i3, Sway, Hyprland)
//! - `conflicts.rs`: other bindings on the same keys, and how to free them
//! - `instructions.rs`: manual setup steps and the shortcut tools check
//!
//! To support another desktop: add a file with a `ShortcutHandler`, return it from
//! `detect_handler`, add its conflicts to `detect_shortcut_conflicts` and its steps to
//! `get_manual_instructions`.

use crate::app_id::{
    APP_ID, COMMAND_NAME, DISPLAY_NAME, LEGACY_BINARY_NAME, LEGACY_COMMAND_NAME, UPSTREAM_APP_ID,
};
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

mod conflicts;
mod cosmic;
mod entries;
mod gsettings;
mod instructions;
mod kde;
mod lxde;
mod lxqt;
mod mate;
mod tiling;
mod util;
mod xfce;

#[cfg(test)]
mod app_id_tests;
#[cfg(test)]
mod tests;

// Every file of this folder sees the others' items through these globs and its own `use super::*`.
use conflicts::*;
pub use conflicts::{ConflictDetectionResult, ShortcutConflict};
use cosmic::*;
use entries::*;
use gsettings::*;
pub use instructions::{get_manual_instructions, ShortcutToolsStatus};
use kde::*;
use lxde::*;
use lxqt::*;
use mate::*;
use tiling::*;
use util::*;
use xfce::*;

// =============================================================================
// Public Registration API
// =============================================================================

pub fn register_global_shortcut() {
    let handler = detect_handler();
    println!("[ShortcutManager] Detected Environment: {}", handler.name());

    let command_path = get_command_path();
    let spawn_at = crate::spawn_at_path::shell_command();
    println!(
        "[ShortcutManager] Using command path: {} (spawn-at: {})",
        command_path, spawn_at
    );

    for shortcut in SHORTCUTS {
        // Create a new config with the correct command path
        let mut config = shortcut.clone();
        // Overwrite the base executable name but keep the spawn-at wrapper
        let replaced_cmd = build_shortcut_command(config.command, command_path, &spawn_at);
        config.command = Box::leak(replaced_cmd.into_boxed_str());

        remove_older_entries(handler.as_ref(), shortcut, command_path, &spawn_at, true);

        match handler.register(&config) {
            Ok(_) => {
                println!("[ShortcutManager] \u{2713} Registered '{}'", config.name);

                // IBus binds <Super>period to its own emoji picker by default,
                // which would shadow ours; drop that entry after registering.
                if config.id == "win11-clipboard-history-emoji" {
                    crate::ibus_hotkey::ensure_super_period_removed_for_current_user();
                }
            }
            Err(e) => eprintln!("[ShortcutManager] \u{2717} Failed '{}': {}", config.name, e),
        }

        // Add a delay to prevent gsettings async race conditions where reading the
        // custom-keybindings array too quickly returns stale data, overwriting previous additions.
        if handler.name().contains("GNOME") || handler.name().contains("Cinnamon") {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}

// =============================================================================
// Traits & Abstractions
// =============================================================================

trait ShortcutHandler {
    fn name(&self) -> &str;
    fn register(&self, shortcut: &ShortcutConfig) -> Result<()>;
    fn unregister(&self, shortcut: &ShortcutConfig) -> Result<()>;
    /// How this handler deals with entries an earlier release wrote with another command.
    fn older_entries(&self) -> OlderEntries {
        OlderEntries::Overwritten
    }
}

/// What a handler does with an entry written by an earlier release (no `-c`, or the upstream class).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OlderEntries {
    /// The entry is found by its id or key binding and overwritten by `register` (GNOME, Cinnamon,
    /// KDE, XFCE, LXQt, MATE).
    Overwritten,
    /// `register` rewrites the old line in place, but `unregister` only finds it by its command text
    /// (i3, Sway, Hyprland).
    RewrittenOnRegister,
    /// Entries are found by their command text only, so the old ones have to be removed before the
    /// new one is added (COSMIC, LXDE).
    FoundByCommand,
}

/// Removes the entries earlier releases wrote for `shortcut`, so that registering the current
/// command replaces them instead of leaving a second shortcut next to them.
fn remove_older_entries(
    handler: &dyn ShortcutHandler,
    shortcut: &ShortcutConfig,
    app_path: &str,
    spawn_at: &str,
    before_register: bool,
) {
    match handler.older_entries() {
        OlderEntries::Overwritten => return,
        OlderEntries::RewrittenOnRegister if before_register => return,
        _ => {}
    }
    for older in older_configs(shortcut, app_path, spawn_at) {
        if let Err(e) = handler.unregister(&older) {
            eprintln!(
                "[ShortcutManager] Could not remove the older '{}' entry: {}",
                older.name, e
            );
        }
    }
}

fn detect_handler() -> Box<dyn ShortcutHandler> {
    let xdg_current = env_var("XDG_CURRENT_DESKTOP").to_lowercase();
    let xdg_session = env_var("XDG_SESSION_DESKTOP").to_lowercase();
    let combined = format!("{} {}", xdg_current, xdg_session);

    if combined.contains("gnome") || combined.contains("unity") || combined.contains("pantheon") {
        return Box::new(GnomeHandler);
    }
    if combined.contains("cinnamon") {
        return Box::new(CinnamonHandler);
    }
    // KDE Plasma 5 or 6
    if combined.contains("kde") || combined.contains("plasma") {
        return Box::new(KdeHandler);
    }
    if combined.contains("xfce") {
        return Box::new(XfceHandler);
    }
    if combined.contains("mate") {
        return Box::new(MateHandler);
    }
    if combined.contains("cosmic") {
        return Box::new(CosmicHandler);
    }
    if combined.contains("lxqt") {
        return Box::new(LxqtHandler);
    }
    if combined.contains("lxde") {
        return Box::new(LxdeHandler);
    }
    if combined.contains("budgie") {
        return Box::new(GnomeHandler); // Budgie uses gsettings like GNOME
    }
    if combined.contains("deepin") {
        return Box::new(GnomeHandler); // Deepin uses gsettings like GNOME
    }
    // Tiling Window Managers
    if combined.contains("i3") {
        return Box::new(I3Handler);
    }
    if combined.contains("sway") {
        return Box::new(SwayHandler);
    }
    if combined.contains("hyprland") {
        return Box::new(HyprlandHandler);
    }

    // Heuristic Fallback - check running processes for tiling WMs
    if is_process_running("i3") {
        return Box::new(I3Handler);
    }
    if is_process_running("sway") {
        return Box::new(SwayHandler);
    }
    if is_process_running("hyprland") || is_process_running("Hyprland") {
        return Box::new(HyprlandHandler);
    }

    // Heuristic Fallback for traditional DEs
    if Utils::command_exists("kwriteconfig5") || Utils::command_exists("kwriteconfig6") {
        return Box::new(KdeHandler);
    }
    if Utils::command_exists("xfconf-query") {
        return Box::new(XfceHandler);
    }

    // Default fallback
    Box::new(GnomeHandler)
}

fn is_process_running(name: &str) -> bool {
    Command::new("pgrep")
        .arg("-x")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn env_var(key: &str) -> String {
    env::var(key).unwrap_or_default()
}

/// Check if a line contains a $mod+v or mod4+v binding with proper word boundaries.
/// This ensures we match "bindsym $mod+v" even at end of line or followed by comments.
fn has_mod_v_binding(trimmed_line: &str) -> bool {
    for pattern in &["$mod+v", "mod4+v"] {
        if let Some(idx) = trimmed_line.find(pattern) {
            // Check what follows the pattern
            let after = trimmed_line[idx + pattern.len()..].chars().next();
            // Valid word boundaries: end of string, space, tab, comment, semicolon
            if matches!(after, None | Some(' ') | Some('\t') | Some('#') | Some(';')) {
                return true;
            }
        }
    }
    false
}

// =============================================================================
// Tauri Commands (Frontend IPC Interface)
// =============================================================================

/// Get the current desktop environment name
pub fn get_desktop_environment() -> String {
    let xdg_current = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let xdg_session = env::var("XDG_SESSION_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let combined = format!("{} {}", xdg_current, xdg_session);

    if combined.contains("pop") {
        return "Pop!_OS".to_string();
    }
    if combined.contains("gnome") || combined.contains("unity") || combined.contains("pantheon") {
        "GNOME".to_string()
    } else if combined.contains("cinnamon") {
        "Cinnamon".to_string()
    } else if combined.contains("kde") || combined.contains("plasma") {
        "KDE Plasma".to_string()
    } else if combined.contains("xfce") {
        "XFCE".to_string()
    } else if combined.contains("mate") {
        "MATE".to_string()
    } else if combined.contains("lxde") {
        "LXDE".to_string()
    } else if combined.contains("lxqt") {
        "LXQt".to_string()
    } else if combined.contains("cosmic") {
        "COSMIC".to_string()
    } else if combined.contains("budgie") {
        "Budgie".to_string()
    } else if combined.contains("deepin") {
        "Deepin".to_string()
    } else if combined.contains("i3") {
        "i3".to_string()
    } else if combined.contains("sway") {
        "Sway".to_string()
    } else if combined.contains("hyprland") {
        "Hyprland".to_string()
    } else if is_process_running("i3") {
        "i3".to_string()
    } else if is_process_running("sway") {
        "Sway".to_string()
    } else if is_process_running("hyprland") || is_process_running("Hyprland") {
        "Hyprland".to_string()
    } else {
        xdg_current.to_uppercase()
    }
}

/// Detect shortcut conflicts for Super+V
#[tauri::command]
pub fn detect_conflicts() -> ConflictDetectionResult {
    detect_shortcut_conflicts()
}

/// Automatically resolve detected conflicts
#[tauri::command]
pub fn resolve_conflicts() -> std::result::Result<Vec<String>, String> {
    auto_resolve_conflicts()
}

/// Register the global shortcuts with the desktop environment
/// Invoked by the onboarding Setup Wizard ("Register Automatically") and Settings app
#[tauri::command]
pub fn register_de_shortcut() -> std::result::Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        register_global_shortcut();
        let _ = tx.send(());
    });

    match rx.recv() {
        Ok(()) => {
            Ok("Shortcut registration completed. Check the app logs for details.".to_string())
        }
        Err(_) => Err("Shortcut registration thread failed unexpectedly.".to_string()),
    }
}

/// Check if the DE shortcut manager has the tools needed
#[tauri::command]
pub fn check_shortcut_tools() -> ShortcutToolsStatus {
    let gsettings = Utils::command_exists("gsettings");
    let kwriteconfig5 = Utils::command_exists("kwriteconfig5");
    let kwriteconfig6 = Utils::command_exists("kwriteconfig6");
    let xfconf_query = Utils::command_exists("xfconf-query");
    let dconf = Utils::command_exists("dconf");

    let de = get_desktop_environment();

    let can_register = match de.as_str() {
        "GNOME" | "Pop!_OS" | "Cinnamon" | "MATE" | "Budgie" | "Deepin" => gsettings || dconf,
        "KDE Plasma" => kwriteconfig5 || kwriteconfig6,
        "XFCE" => xfconf_query,
        "LXQt" => true,
        "LXDE" => true,
        "COSMIC" => true,
        "i3" => true,
        "Sway" => true,
        "Hyprland" => true,
        _ => gsettings,
    };

    let conflicts = detect_shortcut_conflicts();

    ShortcutToolsStatus {
        desktop_environment: de.clone(),
        gsettings_available: gsettings,
        kde_tools_available: kwriteconfig5 || kwriteconfig6,
        xfce_tools_available: xfconf_query,
        can_register_automatically: can_register,
        manual_instructions: get_manual_instructions(&de),
        has_conflicts: !conflicts.conflicts.is_empty(),
        conflict_count: conflicts.conflicts.len(),
        can_auto_resolve_conflicts: conflicts.can_auto_resolve,
    }
}
