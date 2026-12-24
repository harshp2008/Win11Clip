//! LXDE: Openbox's `lxde-rc.xml` key bindings.

use super::*;

// --- LXDE (Openbox) ---

pub(super) struct LxdeHandler;
impl ShortcutHandler for LxdeHandler {
    fn name(&self) -> &str {
        "LXDE/Openbox"
    }

    fn older_entries(&self) -> OlderEntries {
        OlderEntries::FoundByCommand
    }

    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;

        let path = PathBuf::from(&home).join(".config/openbox/lxde-rc.xml");
        let path = if path.exists() {
            path
        } else {
            PathBuf::from(&home).join(".config/openbox/rc.xml")
        };

        if !path.exists() {
            return Err(ShortcutError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                "Openbox config not found",
            )));
        }

        let full_cmd = s.full_command();
        let escaped_binding = escape_xml(s.lxde_binding);
        let escaped_cmd = escape_xml(&full_cmd);
        let keybind = format!(
            r#"    <keybind key="{}">
      <action name="Execute">
        <command>{}</command>
      </action>
    </keybind>"#,
            escaped_binding, escaped_cmd
        );

        Utils::modify_file_atomic(&path, |content| {
            if content.contains(&format!("<command>{}</command>", escaped_cmd)) {
                return Ok(None); // Already exists
            }

            if let Some(pos) = content.find("</keyboard>") {
                let mut new_content = content.to_string();
                new_content.insert_str(pos, &format!("{}\n  ", keybind));
                let _ = Utils::run("openbox", &["--reconfigure"]);
                return Ok(Some(new_content));
            }

            Err(ShortcutError::ParseError(
                "Could not find </keyboard> in Openbox config".into(),
            ))
        })?;
        Ok(())
    }

    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        let home = env::var("HOME")
            .map_err(|_| ShortcutError::UnsupportedEnvironment("HOME not set".into()))?;

        let path = PathBuf::from(&home).join(".config/openbox/lxde-rc.xml");
        let path = if path.exists() {
            path
        } else {
            PathBuf::from(&home).join(".config/openbox/rc.xml")
        };

        if !path.exists() {
            return Ok(());
        }

        let full_cmd = s.full_command();
        let escaped_binding = escape_xml(s.lxde_binding);
        let escaped_cmd = escape_xml(&full_cmd);

        Utils::modify_file_atomic(&path, |content| {
            if !content.contains(&format!("<command>{}</command>", escaped_cmd)) {
                return Ok(None);
            }

            let pattern = format!(
                r#"    <keybind key="{}">
      <action name="Execute">
        <command>{}</command>
      </action>
    </keybind>"#,
                escaped_binding, escaped_cmd
            );

            let new_content = content.replace(&pattern, "");
            let _ = Utils::run("openbox", &["--reconfigure"]);
            Ok(Some(new_content))
        })?;
        Ok(())
    }
}
