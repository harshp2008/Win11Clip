//! What the Setup Wizard shows: which shortcut tools exist, and manual setup steps per
//! desktop.

use super::*;

// =============================================================================
// Manual Instructions & Setup Status
// =============================================================================

/// Which tools the shortcut setup needs are present (Setup Wizard).
#[derive(serde::Serialize)]
pub struct ShortcutToolsStatus {
    pub desktop_environment: String,
    pub gsettings_available: bool,
    pub kde_tools_available: bool,
    pub xfce_tools_available: bool,
    pub can_register_automatically: bool,
    pub manual_instructions: String,
    pub has_conflicts: bool,
    pub conflict_count: usize,
    pub can_auto_resolve_conflicts: bool,
}

/// Steps to add the shortcuts by hand on this desktop.
pub fn get_manual_instructions(de: &str) -> String {
    let text = match de {
        "GNOME" => r#"**GNOME Settings:**
1. Open Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts
2. Click "+" to add a new shortcut
3. Name: "Win11Clip"
4. Command: `@CLIPBOARD_COMMAND@`
5. Shortcut: Press Super+V

**⚠️ Note:** GNOME uses Super+V for the Notification Center by default.
To free up Super+V, run:
```
gsettings set org.gnome.shell.keybindings toggle-message-tray "['<Super><Shift>v']"
```"#
            .to_string(),

        "Pop!_OS" => r#"**Pop!_OS / Pop Shell:**
1. Open Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts
2. Add a new shortcut with command: `@CLIPBOARD_COMMAND@`
3. Set the shortcut to Super+V

**⚠️ Note:** Pop!_OS inherits GNOME's Super+V for Notification Center.
To free up Super+V, run:
```
gsettings set org.gnome.shell.keybindings toggle-message-tray "['<Super><Shift>v']"
```

If Pop Shell uses Super+V for tiling, change it in:
Settings → Keyboard → Customize Shortcuts → Pop Shell"#
            .to_string(),

        "KDE Plasma" => r#"**KDE System Settings:**
1. Open System Settings → Shortcuts → Custom Shortcuts
2. Click "Edit" → "New" → "Global Shortcut" → "Command/URL"
3. Name: "Win11Clip"
4. Trigger: Click and press Meta+V
5. Action: `@CLIPBOARD_COMMAND@`

**⚠️ Note:** If Klipper (KDE's clipboard) uses Meta+V:
1. Right-click Klipper in system tray → Configure
2. Change or disable its shortcut"#
            .to_string(),

        "Cinnamon" => r#"**Cinnamon Settings:**
1. Open System Settings → Keyboard → Shortcuts → Custom Shortcuts
2. Click "Add custom shortcut"
3. Name: "Win11Clip"
4. Command: `@CLIPBOARD_COMMAND@`
5. Click on the shortcut area and press Super+V"#
            .to_string(),

        "XFCE" => r#"**XFCE Settings:**
1. Open Settings → Keyboard → Application Shortcuts
2. Click "Add"
3. Command: `@CLIPBOARD_COMMAND@`
4. Press Super+V when prompted"#
            .to_string(),

        "MATE" => r#"**MATE Control Center:**
1. Open Control Center → Keyboard Shortcuts
2. Click "Add"
3. Name: "Win11Clip"
4. Command: `@CLIPBOARD_COMMAND@`
5. Click on the shortcut and press Super+V"#
            .to_string(),

        "LXQt" => r#"**LXQt Configuration:**
1. Open LXQt Configuration → Shortcut Keys
2. Click "Add"
3. Description: "Win11Clip"
4. Command: `@CLIPBOARD_COMMAND@`
5. Set shortcut to Meta+V"#
            .to_string(),

        "LXDE" => r#"**LXDE/Openbox:**
1. Edit ~/.config/openbox/lxde-rc.xml
2. Add in <keyboard> section:

<keybind key="Super_L+v">
  <action name="Execute">
    <command>@CLIPBOARD_COMMAND@</command>
  </action>
</keybind>

3. Run: openbox --reconfigure"#
            .to_string(),

        "COSMIC" => r#"**COSMIC Settings:**
1. Open Settings → Keyboard → Custom Shortcuts
2. Add new shortcut
3. Command: `@CLIPBOARD_COMMAND@`
4. Binding: Super+V

**Note:** If there's a conflict, check System shortcuts for Super+V bindings."#
            .to_string(),

        "i3" => r#"**i3 Configuration:**
1. Edit your i3 config: `~/.config/i3/config`
2. Comment out or remove any existing `bindsym $mod+v` line
3. Add this line:
```
bindsym $mod+v exec @CLIPBOARD_COMMAND@
```
4. Reload i3: Press $mod+Shift+r

**Alternative shortcut:**
```
bindsym Ctrl+Mod1+v exec @CLIPBOARD_COMMAND@
```"#
            .to_string(),

        "Sway" => r#"**Sway Configuration:**
1. Edit your Sway config: `~/.config/sway/config`
2. Comment out or remove any existing `bindsym $mod+v` line
3. Add this line:
```
bindsym $mod+v exec @CLIPBOARD_COMMAND@
```
4. Reload Sway: Press $mod+Shift+c

**Alternative shortcut:**
```
bindsym Ctrl+Mod1+v exec @CLIPBOARD_COMMAND@
```"#
            .to_string(),

        "Hyprland" => r#"**Hyprland Configuration:**
1. Edit your Hyprland config: `~/.config/hypr/hyprland.conf`
2. Comment out or remove any existing `bind = SUPER, V, ...` line
3. Add this line:
```
bind = SUPER, V, exec, @CLIPBOARD_COMMAND@
```
4. Config auto-reloads (or press Super+M to reload manually)

**Alternative shortcut:**
```
bind = CTRL ALT, V, exec, @CLIPBOARD_COMMAND@
```"#
            .to_string(),

        _ => r#"**Generic Instructions:**
1. Open your desktop environment's keyboard shortcuts settings
2. Add a new custom shortcut
3. Command: `@CLIPBOARD_COMMAND@`
4. Shortcut: Super+V (or your preferred combination)

**Alternative:** Use Ctrl+Alt+V if Super+V conflicts with your DE."#
            .to_string(),
    };
    text.replace("@CLIPBOARD_COMMAND@", CLIPBOARD_COMMAND)
}
