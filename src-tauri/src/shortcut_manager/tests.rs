//! Unit tests for shortcut commands, handlers and conflict parsing.

#[test]
fn shortcut_command_uses_given_spawn_at_and_app_path() {
    let t = "spawn-at spawn --anchor cursor -o -15 -15 -m 10 win11clip";
    assert_eq!(super::build_shortcut_command(t, "win11clip", "spawn-at"), t);
    assert_eq!(
        super::build_shortcut_command(t, "/usr/bin/app", "/home/u/.local/bin/spawn-at"),
        "/home/u/.local/bin/spawn-at spawn --anchor cursor -o -15 -15 -m 10 /usr/bin/app"
    );
    assert_eq!(
        super::build_shortcut_command(t, "win11clip", "\"/h/a b/spawn-at\""),
        "\"/h/a b/spawn-at\" spawn --anchor cursor -o -15 -15 -m 10 win11clip"
    );
    // a template that does not start with spawn-at gets the app but not the spawn-at command
    assert_eq!(
        super::build_shortcut_command("other x", "a", "/p/spawn-at"),
        "other a"
    );
}

#[test]
fn the_app_path_replaces_only_the_command_not_the_app_id() {
    // The app id contains the command name; only the last word may be replaced.
    let t = "spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c io.github.harshp2008.win11clip win11clip";
    assert_eq!(
        super::build_shortcut_command(t, "/opt/x/win11clip-bin", "spawn-at"),
        "spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c io.github.harshp2008.win11clip /opt/x/win11clip-bin"
    );
}

use super::*;

#[test]
fn test_escape_xml() {
    assert_eq!(escape_xml("test"), "test");
    assert_eq!(escape_xml("a & b"), "a &amp; b");
    assert_eq!(escape_xml("<tag>"), "&lt;tag&gt;");
    assert_eq!(escape_xml("\"quotes'"), "&quot;quotes&apos;");
}

#[test]
fn test_cosmic_escape_ron_string() {
    assert_eq!(CosmicHandler::escape_ron_string("normal"), "normal");
    assert_eq!(
        CosmicHandler::escape_ron_string("with \"quotes\""),
        "with \\\"quotes\\\""
    );
    assert_eq!(
        CosmicHandler::escape_ron_string("with \\backslashes\\"),
        "with \\\\backslashes\\\\"
    );
}

#[test]
fn test_cosmic_format_modifiers() {
    let single = CosmicHandler::format_modifiers("Super");
    assert!(single.contains("Super,"));

    let multi = CosmicHandler::format_modifiers("Ctrl, Alt");
    assert!(multi.contains("Ctrl,"));
    assert!(multi.contains("Alt,"));
}

#[test]
fn test_cosmic_build_entry() {
    let shortcut = ShortcutConfig {
        id: "test",
        name: "Test App",
        command: "test-cmd",
        args: "",
        gnome_binding: "<Super>t",
        kde_binding: "Meta+T",
        xfce_binding: "<Super>t",
        cosmic_mods: "Super",
        cosmic_key: "t",
        i3_binding: "$mod+t",
        sway_binding: "$mod+t",
        hyprland_binding: "SUPER, T",
        lxde_binding: "W-t",
    };

    let entry = CosmicHandler::build_entry(&shortcut);
    assert!(entry.contains("modifiers: ["));
    assert!(entry.contains("Super,"));
    assert!(entry.contains("key: \"t\""));
    assert!(entry.contains("description: Some(\"Test App\")"));
    assert!(entry.contains("Spawn(\"test-cmd\")"));
}

#[test]
fn test_has_mod_v_binding() {
    assert!(has_mod_v_binding("bindsym $mod+v exec something"));
    assert!(has_mod_v_binding("bindsym $mod+v"));
    assert!(has_mod_v_binding("bindsym $mod+v\t"));
    assert!(has_mod_v_binding("bindsym $mod+v# comment"));
    assert!(has_mod_v_binding("bindsym $mod+v; something"));
    assert!(has_mod_v_binding("bindsym mod4+v exec something"));

    assert!(!has_mod_v_binding("bindsym $mod+v_other exec something"));
    assert!(!has_mod_v_binding("bindsym $mod+volume_up exec something"));
    assert!(!has_mod_v_binding("bindsym $mod+v1 exec something"));
    assert!(!has_mod_v_binding("bindsym $mod+a exec something"));
}

#[test]
fn test_detect_conflicts_runs() {
    let _result = detect_shortcut_conflicts();
}
