//! The shortcuts Win11Clip registers (Super+V, Super+. ...), the command line each one runs,
//! the commands earlier releases wrote, and the helpers that find and edit Win11Clip's own
//! lines in desktop config files (markers, INI fields, key bindings).

use super::*;

// Characters that need encoding in INI section names: / \ [ ] = ; # and control chars
pub(super) const INI_SECTION_ENCODE: &AsciiSet = &CONTROLS
    .add(b'/')
    .add(b'\\')
    .add(b'[')
    .add(b']')
    .add(b'=')
    .add(b';')
    .add(b'#')
    .add(b' ');

/// Escape special XML characters to prevent XML injection
pub(super) fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

// =============================================================================
// Configuration
// =============================================================================

/// One desktop shortcut: its stable id, shown name, key binding and command.
#[derive(Debug, Clone)]
pub struct ShortcutConfig {
    pub id: &'static str,
    pub name: &'static str,
    pub command: &'static str,
    pub args: &'static str, // Command line arguments (e.g., "--emoji")
    pub gnome_binding: &'static str,
    pub kde_binding: &'static str,
    pub xfce_binding: &'static str,
    pub cosmic_mods: &'static str,
    pub cosmic_key: &'static str,
    // Tiling WM bindings
    pub i3_binding: &'static str,
    pub sway_binding: &'static str,
    pub hyprland_binding: &'static str,
    pub lxde_binding: &'static str,
}

impl ShortcutConfig {
    /// Returns the full command string including any arguments
    pub fn full_command(&self) -> String {
        if self.args.is_empty() {
            self.command.to_string()
        } else {
            format!("{} {}", self.command, self.args)
        }
    }
}

pub(super) fn get_command_path() -> &'static str {
    // First, check if binary is in PATH (production install)
    if Utils::command_exists(COMMAND_NAME) {
        return COMMAND_NAME;
    }

    // Try to find the current executable path (for development)
    if let Ok(exe_path) = env::current_exe() {
        let path_str = exe_path.to_string_lossy().to_string();
        // Leak the string to get a 'static lifetime
        // This is acceptable since this is called once at startup
        return Box::leak(path_str.into_boxed_str());
    }

    // Fallback to just the name
    COMMAND_NAME
}

/// The command string a shortcut runs: `template` (which starts with the bare `spawn-at` and ends
/// with the app's command) with the app executable substituted and the spawn-at command decided by
/// `spawn_at_path` (full path of `~/.local/bin/spawn-at` when present, as scripts/install.sh does).
///
/// Only the last word is replaced: the app id earlier in the template contains the command name too.
pub(super) fn build_shortcut_command(template: &str, app_path: &str, spawn_at: &str) -> String {
    let replaced = match template.rsplit_once(' ') {
        Some((head, _app)) => format!("{head} {app_path}"),
        None => app_path.to_string(),
    };
    match replaced.strip_prefix(crate::spawn_at_path::SPAWN_AT_NAME) {
        Some(rest) if rest.starts_with(' ') => format!("{spawn_at}{rest}"),
        _ => replaced,
    }
}

/// How every shortcut starts: spawn-at places the window the app opens at the cursor.
macro_rules! spawn_head {
    () => {
        "spawn-at spawn --anchor cursor -o -15 -15 -m 10"
    };
}

/// What every shortcut runs, up to the app's own arguments. `-c` tells spawn-at which window is the
/// popup: the app's Wayland app id (X11 class). Without it spawn-at cannot recognise the window and
/// the popup is not placed at the cursor.
pub(super) const SPAWN_TEMPLATE: &str = concat!(
    spawn_head!(),
    " -c ",
    crate::app_id!(),
    " ",
    crate::command_name!()
);

/// The Super+V command as written in instructions and hints, before spawn-at and the app path are
/// substituted.
pub(super) const CLIPBOARD_COMMAND: &str = concat!(
    spawn_head!(),
    " -c ",
    crate::app_id!(),
    " ",
    crate::command_name!(),
    " --clipboard"
);

/// The templates earlier releases wrote. All of them run the command of the old name: v0.7.5 passed
/// no class, the build after it passed the upstream class, and the one after that the app's own id.
pub(super) fn older_templates() -> [String; 3] {
    [
        format!("{} {LEGACY_COMMAND_NAME}", spawn_head!()),
        format!(
            "{} -c {UPSTREAM_APP_ID} {LEGACY_COMMAND_NAME}",
            spawn_head!()
        ),
        format!("{} -c {APP_ID} {LEGACY_COMMAND_NAME}", spawn_head!()),
    ]
}

/// How an earlier release may have written the app in a shortcut: the bare command, or the path its
/// packages put it at (the wrapper, the binary, or the binary in the library folder).
pub(super) const OLDER_APP_COMMANDS: [&str; 6] = [
    "win11-clipboard-history",
    "/usr/bin/win11-clipboard-history",
    "/usr/local/bin/win11-clipboard-history",
    "/usr/bin/win11-clipboard-history-bin",
    "/usr/lib/win11-clipboard-history/win11-clipboard-history-bin",
    "/usr/local/lib/win11-clipboard-history/win11-clipboard-history-bin",
];

/// Copies of `shortcut` carrying each command an earlier release may have written for it (bare or
/// full-path spawn-at, any way of naming the app), apart from the current one. Earlier releases ran
/// the command of the old name, so `app_path` (the current one) only decides what "current" is.
pub(super) fn older_configs(
    shortcut: &ShortcutConfig,
    app_path: &str,
    spawn_at: &str,
) -> Vec<ShortcutConfig> {
    let current = build_shortcut_command(shortcut.command, app_path, spawn_at);
    let mut commands: Vec<String> = Vec::new();
    for template in older_templates() {
        for sa in [spawn_at, crate::spawn_at_path::SPAWN_AT_NAME] {
            for app in OLDER_APP_COMMANDS {
                let cmd = build_shortcut_command(&template, app, sa);
                if cmd != current && !commands.contains(&cmd) {
                    commands.push(cmd);
                }
            }
        }
    }
    commands
        .into_iter()
        .map(|cmd| {
            let mut older = shortcut.clone();
            older.command = Box::leak(cmd.into_boxed_str());
            older
        })
        .collect()
}

/// The arguments (`--clipboard` or `--emoji`) when `cmd` is a spawn-at command that opens this app,
/// in whatever form a release wrote it: with or without `-c`, any spawn-at path, and the command of
/// the old name or the new one.
pub(super) fn own_command_args(cmd: &str) -> Option<&str> {
    let (prefix, rest) = cmd.split_once(" spawn --anchor cursor")?;
    if !prefix
        .trim_end_matches(['"', '\''])
        .ends_with(crate::spawn_at_path::SPAWN_AT_NAME)
    {
        return None;
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    let opens_app = words.iter().enumerate().any(|(i, w)| {
        // The word after -c is the window class, not the program that is run.
        if i > 0 && words[i - 1] == "-c" {
            return false;
        }
        let w = w.trim_matches(['"', '\'']);
        [
            COMMAND_NAME,
            crate::app_id::BINARY_NAME,
            LEGACY_COMMAND_NAME,
            LEGACY_BINARY_NAME,
        ]
        .iter()
        .any(|name| w.ends_with(name))
    });
    let args = *words.last()?;
    (opens_app && matches!(args, "--clipboard" | "--emoji")).then_some(args)
}

/// Whether a config line was written for this app, under its current or its old name.
pub(super) fn names_this_app(line: &str) -> bool {
    line.contains(COMMAND_NAME) || line.contains(LEGACY_COMMAND_NAME)
}

/// The comment the tiling-WM handlers put above the binding they add, and the note they put on a
/// binding of the user's own they had to park. The old texts are still recognised.
pub(super) const ADDED_MARKER: &str = concat!(
    "# ",
    crate::display_name!(),
    " (added by ",
    crate::command_name!(),
    ")"
);
pub(super) const PARKED_MARKER: &str = concat!("# Commented by ", crate::command_name!());
pub(super) const OLD_ADDED_MARKER: &str = "# Clipboard History (added by win11-clipboard-history)";
pub(super) const OLD_PARKED_MARKER: &str = "# Commented by win11-clipboard-history";

/// Whether `line` is the comment above a binding this app added (either name).
pub(super) fn is_added_marker(line: &str) -> bool {
    line.contains(ADDED_MARKER) || line.contains(OLD_ADDED_MARKER)
}

/// `line` (a binding of the user's) parked as a comment.
pub(super) fn park_line(line: &str) -> String {
    format!("# {line} {PARKED_MARKER}")
}

/// The binding parked by [`park_line`] (under either name), back as it was; other lines unchanged.
pub(super) fn restore_parked_line(line: &str) -> String {
    for marker in [PARKED_MARKER, OLD_PARKED_MARKER] {
        if let Some(parked) = line.strip_suffix(&format!(" {marker}")) {
            let parked = parked.trim_start();
            return parked.strip_prefix("# ").unwrap_or(parked).to_string();
        }
    }
    line.to_string()
}

/// Rewrites the line an earlier release wrote for `binding` (a live `keyword` line that names this
/// app, under either name) to `new_line`; the marker comment above it, if it is the old one, is
/// brought up to date. Comment lines are left alone: the handlers park the user's own bindings
/// there. Returns whether a line was rewritten.
pub(super) fn rewrite_own_binding(
    lines: &mut [String],
    keyword: &str,
    binding: &str,
    new_line: &str,
) -> bool {
    let Some(i) = lines.iter().position(|line| {
        !line.trim_start().starts_with('#')
            && names_this_app(line)
            && line.contains(keyword)
            && line.contains(binding)
    }) else {
        return false;
    };
    lines[i] = new_line.to_string();
    if i > 0 && lines[i - 1].contains(OLD_ADDED_MARKER) {
        lines[i - 1] = ADDED_MARKER.to_string();
    }
    true
}

/// Sets `key=value` inside the top-level `[section]` of INI-style `lines`. Returns whether a line
/// changed. Used to bring the shown name of an existing shortcut up to date.
pub(super) fn set_ini_field(lines: &mut [String], section: &str, key: &str, value: &str) -> bool {
    let header = format!("[{section}]");
    let prefix = format!("{key}=");
    let mut in_section = false;
    let mut changed = false;
    for line in lines.iter_mut() {
        if line.trim() == header {
            in_section = true;
        } else if line.starts_with('[') {
            in_section = false;
        } else if in_section && line.starts_with(&prefix) {
            let expected = format!("{prefix}{value}");
            if *line != expected {
                *line = expected;
                changed = true;
            }
        }
    }
    changed
}

/// The ids below are the keys the desktops store a shortcut under (a dconf path, a KDE section, an
/// LXQt section). They are not shown anywhere and they stay as they were when the app had its old
/// name: an existing entry is then found by its key and overwritten in place, never duplicated.
pub(super) const SHORTCUTS: &[ShortcutConfig] = &[
    ShortcutConfig {
        id: "win11-clipboard-history",
        name: DISPLAY_NAME,
        command: SPAWN_TEMPLATE,
        args: "--clipboard",
        gnome_binding: "<Super>v",
        kde_binding: "Meta+V",
        xfce_binding: "<Super>v",
        cosmic_mods: "Super",
        cosmic_key: "v",
        i3_binding: "$mod+v",
        sway_binding: "$mod+v",
        hyprland_binding: "SUPER, V",
        lxde_binding: "W-v",
    },
    ShortcutConfig {
        id: "win11-clipboard-history-alt",
        name: concat!(crate::display_name!(), " (Alt)"),
        command: SPAWN_TEMPLATE,
        args: "--clipboard",
        gnome_binding: "<Ctrl><Alt>v",
        kde_binding: "Ctrl+Alt+V",
        xfce_binding: "<Primary><Alt>v",
        cosmic_mods: "Ctrl, Alt",
        cosmic_key: "v",
        i3_binding: "Ctrl+Mod1+v",
        sway_binding: "Ctrl+Mod1+v",
        hyprland_binding: "CTRL ALT, V",
        lxde_binding: "C-A-v",
    },
    ShortcutConfig {
        id: "win11-clipboard-history-emoji",
        name: concat!(crate::display_name!(), " Emoji Picker"),
        command: SPAWN_TEMPLATE,
        args: "--emoji",
        gnome_binding: "<Super>period",
        kde_binding: "Meta+.",
        xfce_binding: "<Super>period",
        cosmic_mods: "Super",
        cosmic_key: "period",
        i3_binding: "$mod+period",
        sway_binding: "$mod+period",
        hyprland_binding: "SUPER, period",
        lxde_binding: "W-period",
    },
];
