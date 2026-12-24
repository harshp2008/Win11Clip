//! GNOME-family desktops (GNOME, Budgie, Deepin, Cinnamon): custom keybindings through
//! `gsettings`.

use super::*;

// =============================================================================
// GSettings Implementation (GNOME, Budgie, Deepin, Cinnamon)
// =============================================================================

/// Runs gsettings; a trait so that tests can stand in a fake.
pub(super) trait GsettingsRunner {
    fn available(&self) -> bool;
    fn run(&self, args: &[&str]) -> Result<String>;
}

pub(super) struct SystemGsettings;

impl GsettingsRunner for SystemGsettings {
    fn available(&self) -> bool {
        Utils::command_exists("gsettings")
    }

    fn run(&self, args: &[&str]) -> Result<String> {
        Utils::run("gsettings", args)
    }
}

pub(super) struct GSettings {
    schema: &'static str,
    list_key: &'static str,
    path_prefix: &'static str,
    binding_schema: &'static str,
    runner: Box<dyn GsettingsRunner>,
}

impl GSettings {
    pub(super) fn new_gnome() -> Self {
        Self {
            schema: "org.gnome.settings-daemon.plugins.media-keys",
            list_key: "custom-keybindings",
            path_prefix: "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings",
            binding_schema: "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding",
            runner: Box::new(SystemGsettings),
        }
    }

    pub(super) fn new_cinnamon() -> Self {
        Self {
            schema: "org.cinnamon.desktop.keybindings",
            list_key: "custom-list",
            path_prefix: "/org/cinnamon/desktop/keybindings/custom-keybindings",
            binding_schema: "org.cinnamon.desktop.keybindings.custom-keybinding",
            runner: Box::new(SystemGsettings),
        }
    }

    #[cfg(test)]
    pub(super) fn with_runner(mut self, runner: Box<dyn GsettingsRunner>) -> Self {
        self.runner = runner;
        self
    }

    /// `schema:path` for the list entry `entry` (a full path on GNOME, a bare id on Cinnamon).
    pub(super) fn entry_schema_path(&self, entry: &str) -> String {
        if self.path_prefix.contains("cinnamon") {
            format!("{}:{}/{}/", self.binding_schema, self.path_prefix, entry)
        } else {
            format!("{}:{}", self.binding_schema, entry)
        }
    }

    /// Drops the list entries, other than `keep`, that an earlier release created for `shortcut` at
    /// a path of their own (a spawn-at command that opens this app, on the same key binding), so
    /// that `register` leaves one shortcut, not two. Returns the list without them.
    pub(super) fn remove_older_copies(
        &self,
        list: Vec<String>,
        keep: &str,
        shortcut: &ShortcutConfig,
    ) -> Vec<String> {
        let mut kept = Vec::with_capacity(list.len());
        for entry in list {
            if entry != keep {
                let schema_path = self.entry_schema_path(&entry);
                let cmd = self
                    .runner
                    .run(&["get", &schema_path, "command"])
                    .unwrap_or_default();
                let binding = self
                    .runner
                    .run(&["get", &schema_path, "binding"])
                    .unwrap_or_default();
                let cmd = cmd.trim().trim_matches('\'');
                if own_command_args(cmd) == Some(shortcut.args)
                    && binding.contains(shortcut.gnome_binding)
                {
                    for key in ["name", "command", "binding"] {
                        let _ = self.runner.run(&["reset", &schema_path, key]);
                    }
                    continue;
                }
            }
            kept.push(entry);
        }
        kept
    }

    pub(super) fn get_list(&self) -> Result<Vec<String>> {
        let output = self.runner.run(&["get", self.schema, self.list_key])?;
        let trimmed = output.trim();
        if trimmed == "@as []" || trimmed == "[]" {
            return Ok(Vec::new());
        }

        // Clean formatting: remove brackets and single quotes
        let clean = trimmed.trim_start_matches('[').trim_end_matches(']');
        let items: Vec<String> = clean
            .split(',')
            .map(|s| s.trim().trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Ok(items)
    }

    pub(super) fn set_list(&self, list: &[String]) -> Result<()> {
        let formatted_items: Vec<String> = list.iter().map(|s| format!("'{}'", s)).collect();
        let formatted_list = format!("[{}]", formatted_items.join(", "));

        self.runner
            .run(&["set", self.schema, self.list_key, &formatted_list])
            .map(|_| ())
    }

    pub(super) fn register(
        &self,
        shortcut: &ShortcutConfig,
        use_array_for_binding: bool,
    ) -> Result<()> {
        if !self.runner.available() {
            return Err(ShortcutError::DependencyMissing("gsettings".into()));
        }

        let mut list = self.get_list()?;

        let expected_path = format!("{}/{}/", self.path_prefix, shortcut.id);
        let schema_path = format!("{}:{}", self.binding_schema, expected_path);

        let entry_check = if self.path_prefix.contains("cinnamon") {
            expected_path
                .split('/')
                .rfind(|s| !s.is_empty())
                .unwrap_or("")
                .to_string()
        } else {
            expected_path.clone()
        };

        // An older release (or the installer) may have left this shortcut at a path of its own.
        let before = list.len();
        list = self.remove_older_copies(list, &entry_check, shortcut);
        if list.len() != before {
            self.set_list(&list)?;
        }

        let full_cmd = shortcut.full_command();
        let full_cmd_val = format!("'{}'", full_cmd);
        let name_val = format!("'{}'", shortcut.name);

        self.runner.run(&["set", &schema_path, "name", &name_val])?;
        self.runner
            .run(&["set", &schema_path, "command", &full_cmd_val])?;

        let binding_val = if use_array_for_binding {
            format!("['{}']", shortcut.gnome_binding)
        } else {
            format!("'{}'", shortcut.gnome_binding)
        };
        self.runner
            .run(&["set", &schema_path, "binding", &binding_val])?;

        if !list.contains(&entry_check) {
            list.push(entry_check);
            self.set_list(&list)?;
        }

        Ok(())
    }

    pub(super) fn unregister(&self, shortcut: &ShortcutConfig) -> Result<()> {
        if !self.runner.available() {
            return Ok(());
        }

        let path = format!("{}/{}/", self.path_prefix, shortcut.id);
        let schema_path = format!("{}:{}", self.binding_schema, path);

        let _ = self.runner.run(&["reset", &schema_path, "name"]);
        let _ = self.runner.run(&["reset", &schema_path, "command"]);
        let _ = self.runner.run(&["reset", &schema_path, "binding"]);

        let mut list = self.get_list()?;
        let initial_len = list.len();
        let entry_check = if self.path_prefix.contains("cinnamon") {
            shortcut.id
        } else {
            &path
        };

        list.retain(|x| !x.contains(entry_check));

        if list.len() != initial_len {
            self.set_list(&list)?;
        }
        Ok(())
    }
}

// Wrappers
pub(super) struct GnomeHandler;
impl ShortcutHandler for GnomeHandler {
    fn name(&self) -> &str {
        "GNOME/Unity"
    }
    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        GSettings::new_gnome().register(s, false)
    }
    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        GSettings::new_gnome().unregister(s)
    }
}

pub(super) struct CinnamonHandler;
impl ShortcutHandler for CinnamonHandler {
    fn name(&self) -> &str {
        "Cinnamon"
    }
    fn register(&self, s: &ShortcutConfig) -> Result<()> {
        GSettings::new_cinnamon().register(s, true)
    }
    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        GSettings::new_cinnamon().unregister(s)
    }
}
