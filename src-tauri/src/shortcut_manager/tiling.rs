//! Tiling window managers: i3, Sway and Hyprland config files.

use super::*;

// --- i3 Window Manager ---

pub(super) struct I3Handler;
impl I3Handler {
    pub(super) fn get_config_path() -> Result<PathBuf> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;

        let paths = vec![
            PathBuf::from(&home).join(".config/i3/config"),
            PathBuf::from(&home).join(".i3/config"),
        ];

        for path in paths {
            if path.exists() {
                return Ok(path);
            }
        }

        Ok(PathBuf::from(&home).join(".config/i3/config"))
    }

    pub(super) fn reload_i3() {
        let _ = Utils::run("i3-msg", &["reload"]);
    }
}

impl ShortcutHandler for I3Handler {
    fn name(&self) -> &str {
        "i3"
    }

    fn older_entries(&self) -> OlderEntries {
        OlderEntries::RewrittenOnRegister
    }

    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        let path = Self::get_config_path()?;

        let full_cmd = s.full_command();
        let binding_line = format!("bindsym {} exec {}", s.i3_binding, full_cmd);

        let modified = Utils::modify_file_atomic(&path, |content| {
            if content.contains(&full_cmd) {
                return Ok(None);
            }

            let mut lines: Vec<String> = content.lines().map(String::from).collect();
            let updated_existing =
                rewrite_own_binding(&mut lines, "bindsym", s.i3_binding, &binding_line);

            if updated_existing {
                return Ok(Some(lines.join("\n")));
            }

            let mut had_existing = false;

            for line in lines.iter_mut() {
                let trimmed = line.trim().to_lowercase();
                if trimmed.starts_with('#') {
                    continue;
                }
                if trimmed.starts_with("bindsym") && has_mod_v_binding(&trimmed) {
                    *line = park_line(line);
                    had_existing = true;
                }
            }

            lines.push(format!("\n{ADDED_MARKER}"));
            lines.push(binding_line.clone());

            if had_existing {
                println!("[i3Handler] Commented out existing $mod+v binding(s)");
            }

            Ok(Some(lines.join("\n")))
        })?;

        if modified {
            Self::reload_i3();
        }
        Ok(())
    }

    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        let path = Self::get_config_path()?;

        if !path.exists() {
            return Ok(());
        }

        let full_cmd = s.full_command();
        let modified = Utils::modify_file_atomic(&path, |content| {
            if !content.contains(&full_cmd) {
                return Ok(None);
            }

            let lines: Vec<&str> = content.lines().collect();
            let mut new_lines: Vec<String> = Vec::new();
            let mut skip_comment = false;

            for line in lines {
                if is_added_marker(line) {
                    skip_comment = true;
                    continue;
                }
                if skip_comment && line.contains(&full_cmd) {
                    skip_comment = false;
                    continue;
                }
                skip_comment = false;

                new_lines.push(restore_parked_line(line));
            }

            Ok(Some(new_lines.join("\n")))
        })?;

        if modified {
            Self::reload_i3();
        }
        Ok(())
    }
}

// --- Sway ---

pub(super) struct SwayHandler;
impl SwayHandler {
    pub(super) fn get_config_path() -> Result<PathBuf> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;

        let paths = vec![
            PathBuf::from(&home).join(".config/sway/config"),
            PathBuf::from(&home).join(".sway/config"),
        ];

        for path in paths {
            if path.exists() {
                return Ok(path);
            }
        }

        Ok(PathBuf::from(&home).join(".config/sway/config"))
    }

    pub(super) fn reload_sway() {
        let _ = Utils::run("swaymsg", &["reload"]);
    }
}

impl ShortcutHandler for SwayHandler {
    fn name(&self) -> &str {
        "Sway"
    }

    fn older_entries(&self) -> OlderEntries {
        OlderEntries::RewrittenOnRegister
    }

    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        let path = Self::get_config_path()?;

        let full_cmd = s.full_command();
        let binding_line = format!("bindsym {} exec {}", s.sway_binding, full_cmd);

        let modified = Utils::modify_file_atomic(&path, |content| {
            if content.contains(&full_cmd) {
                return Ok(None);
            }

            let mut lines: Vec<String> = content.lines().map(String::from).collect();
            let updated_existing =
                rewrite_own_binding(&mut lines, "bindsym", s.sway_binding, &binding_line);

            if updated_existing {
                return Ok(Some(lines.join("\n")));
            }

            let mut had_existing = false;

            for line in lines.iter_mut() {
                let trimmed = line.trim().to_lowercase();
                if trimmed.starts_with('#') {
                    continue;
                }
                if trimmed.starts_with("bindsym") && has_mod_v_binding(&trimmed) {
                    *line = park_line(line);
                    had_existing = true;
                }
            }

            lines.push(format!("\n{ADDED_MARKER}"));
            lines.push(binding_line.clone());

            if had_existing {
                println!("[SwayHandler] Commented out existing $mod+v binding(s)");
            }

            Ok(Some(lines.join("\n")))
        })?;

        if modified {
            Self::reload_sway();
        }
        Ok(())
    }

    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        let path = Self::get_config_path()?;

        if !path.exists() {
            return Ok(());
        }

        let full_cmd = s.full_command();
        let modified = Utils::modify_file_atomic(&path, |content| {
            if !content.contains(&full_cmd) {
                return Ok(None);
            }

            let lines: Vec<&str> = content.lines().collect();
            let mut new_lines: Vec<String> = Vec::new();
            let mut skip_comment = false;

            for line in lines {
                if is_added_marker(line) {
                    skip_comment = true;
                    continue;
                }
                if skip_comment && line.contains(&full_cmd) {
                    skip_comment = false;
                    continue;
                }
                skip_comment = false;

                new_lines.push(restore_parked_line(line));
            }

            Ok(Some(new_lines.join("\n")))
        })?;

        if modified {
            Self::reload_sway();
        }
        Ok(())
    }
}

// --- Hyprland ---

pub(super) struct HyprlandHandler;
impl HyprlandHandler {
    pub(super) fn get_config_path() -> Result<PathBuf> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;

        let xdg_config =
            env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{}/.config", home));

        let path = PathBuf::from(&xdg_config).join("hypr/hyprland.conf");
        Ok(path)
    }
}

impl ShortcutHandler for HyprlandHandler {
    fn name(&self) -> &str {
        "Hyprland"
    }

    fn older_entries(&self) -> OlderEntries {
        OlderEntries::RewrittenOnRegister
    }

    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        let path = Self::get_config_path()?;

        let full_cmd = s.full_command();
        let binding_line = format!("bind = {}, exec, {}", s.hyprland_binding, full_cmd);

        Utils::modify_file_atomic(&path, |content| {
            if content.contains(&full_cmd) {
                return Ok(None);
            }

            let mut lines: Vec<String> = content.lines().map(String::from).collect();
            let updated_existing =
                rewrite_own_binding(&mut lines, "bind", s.hyprland_binding, &binding_line);

            if updated_existing {
                return Ok(Some(lines.join("\n")));
            }

            let mut modified = false;

            for line in lines.iter_mut() {
                let trimmed = line.trim().to_lowercase();
                if trimmed.starts_with('#') {
                    continue;
                }
                if trimmed.starts_with("bind")
                    && trimmed.contains("super")
                    && (trimmed.contains(", v,") || trimmed.contains(",v,"))
                {
                    *line = park_line(line);
                    modified = true;
                }
            }

            lines.push(format!("\n{ADDED_MARKER}"));
            lines.push(binding_line.clone());

            if modified {
                println!("[HyprlandHandler] Commented out existing SUPER+V binding(s)");
            }

            Ok(Some(lines.join("\n")))
        })?;
        Ok(())
    }

    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        let path = Self::get_config_path()?;

        if !path.exists() {
            return Ok(());
        }

        let full_cmd = s.full_command();
        Utils::modify_file_atomic(&path, |content| {
            if !content.contains(&full_cmd) {
                return Ok(None);
            }

            let lines: Vec<&str> = content.lines().collect();
            let mut new_lines: Vec<String> = Vec::new();
            let mut skip_comment = false;

            for line in lines {
                if is_added_marker(line) {
                    skip_comment = true;
                    continue;
                }
                if skip_comment && line.contains(&full_cmd) {
                    skip_comment = false;
                    continue;
                }
                skip_comment = false;

                new_lines.push(restore_parked_line(line));
            }

            Ok(Some(new_lines.join("\n")))
        })?;
        Ok(())
    }
}
