//! LXQt: `globalkeyshortcuts.conf`.

use super::*;

// --- LXQt ---

pub(super) struct LxqtHandler;
impl ShortcutHandler for LxqtHandler {
    fn name(&self) -> &str {
        "LXQt"
    }

    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;
        let path = PathBuf::from(home).join(".config/lxqt/globalkeyshortcuts.conf");

        let full_cmd = s.full_command();
        let encoded_binding = utf8_percent_encode(s.kde_binding, INI_SECTION_ENCODE).to_string();
        let section = format!("{}/{}", encoded_binding, s.id);
        let entry = format!(
            "\n[{}]\nComment={}\nEnabled=true\nExec={}",
            section, s.name, full_cmd
        );

        Utils::modify_file_atomic(&path, |content| {
            if content.contains(&format!("[{}]", section)) {
                let mut lines: Vec<String> = content.lines().map(String::from).collect();
                let mut in_section = false;
                // The name an earlier release gave the entry is the one LXQt shows.
                let mut updated = set_ini_field(&mut lines, &section, "Comment", s.name);
                for line in lines.iter_mut() {
                    if line.trim() == format!("[{}]", section) {
                        in_section = true;
                    } else if line.starts_with('[') && in_section {
                        in_section = false;
                    } else if in_section && line.starts_with("Exec=") {
                        let expected = format!("Exec={}", full_cmd);
                        if line != &expected {
                            *line = expected;
                            updated = true;
                        }
                        break;
                    }
                }
                if updated {
                    return Ok(Some(lines.join("\n")));
                }
                return Ok(None); // Already exists
            }

            let mut new_content = content.to_string();
            new_content.push_str(&entry);
            Ok(Some(new_content))
        })?;
        Ok(())
    }

    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;
        let path = PathBuf::from(home).join(".config/lxqt/globalkeyshortcuts.conf");

        if !path.exists() {
            return Ok(());
        }

        let encoded_binding = utf8_percent_encode(s.kde_binding, INI_SECTION_ENCODE).to_string();
        let section = format!("{}/{}", encoded_binding, s.id);

        Utils::modify_file_atomic(&path, |content| {
            if !content.contains(&format!("[{}]", section)) {
                return Ok(None);
            }

            let lines: Vec<&str> = content.lines().collect();
            let mut new_lines = Vec::new();
            let mut skip_block = false;

            for line in lines {
                if line.trim() == format!("[{}]", section) {
                    skip_block = true;
                    continue;
                }
                if line.starts_with('[') && skip_block {
                    skip_block = false;
                }
                if !skip_block {
                    new_lines.push(line.to_string());
                }
            }
            Ok(Some(new_lines.join("\n")))
        })?;
        Ok(())
    }
}
