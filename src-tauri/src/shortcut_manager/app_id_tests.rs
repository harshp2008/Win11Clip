//! Tests that every handler writes the app id and the `-c` class, and finds entries
//! earlier releases wrote.

use super::*;
use crate::app_id::{APP_ID, BINARY_NAME, LEGACY_APP_IDS};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const CLASS_FLAG: &str = concat!("-m 10 -c ", crate::app_id!(), " win11clip");

/// The three keys the desktops store the shortcuts under (see the comment above SHORTCUTS).
const CB: &str = "win11-clipboard-history";
const ALT: &str = "win11-clipboard-history-alt";
const EMOJI: &str = "win11-clipboard-history-emoji";

/// The command each earlier release wrote, for `args`.
fn v075(args: &str) -> String {
    format!("spawn-at spawn --anchor cursor -o -15 -15 -m 10 win11-clipboard-history {args}")
}
fn upstream_class(args: &str) -> String {
    format!("/h/.local/bin/spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c dev.gustavosett.clipboard-history win11-clipboard-history {args}")
}
fn own_class_old_command(args: &str) -> String {
    format!("/h/.local/bin/spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11-clipboard-history {args}")
}
fn current(args: &str) -> String {
    format!("/h/.local/bin/spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11clip {args}")
}

fn shortcut(id: &str) -> ShortcutConfig {
    SHORTCUTS.iter().find(|s| s.id == id).unwrap().clone()
}

/// A shortcut whose command went through the same substitution `register_global_shortcut` does.
fn resolved(id: &str, spawn_at: &str) -> ShortcutConfig {
    let mut config = shortcut(id);
    let cmd = build_shortcut_command(config.command, COMMAND_NAME, spawn_at);
    config.command = Box::leak(cmd.into_boxed_str());
    config
}

#[test]
fn every_shortcut_command_passes_the_class_to_spawn_at_and_runs_the_new_command() {
    assert_eq!(SHORTCUTS.len(), 3);
    for s in SHORTCUTS {
        assert!(s.command.contains(CLASS_FLAG), "{}: {}", s.id, s.command);
        assert!(s.command.contains(&format!("-c {APP_ID} ")));
        assert!(s.command.ends_with(" win11clip"), "{}", s.command);
        assert!(!s.command.contains(LEGACY_COMMAND_NAME));
        assert!(s.full_command().ends_with(s.args));
    }
}

#[test]
fn the_shortcuts_are_shown_as_win11clip() {
    let names: Vec<&str> = SHORTCUTS.iter().map(|s| s.name).collect();
    assert_eq!(
        names,
        ["Win11Clip", "Win11Clip (Alt)", "Win11Clip Emoji Picker"]
    );
    for s in SHORTCUTS {
        assert!(s.name.starts_with(DISPLAY_NAME));
        assert!(!s.name.contains("Clipboard History"));
    }
}

#[test]
fn substituting_spawn_at_and_the_app_path_keeps_the_class() {
    let t = shortcut(CB);
    let cmd = build_shortcut_command(t.command, "/usr/bin/win11clip", "/h/.local/bin/spawn-at");
    assert_eq!(
        cmd,
        format!("/h/.local/bin/spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} /usr/bin/win11clip")
    );
}

#[test]
fn clipboard_command_text_matches_the_super_v_shortcut() {
    assert_eq!(CLIPBOARD_COMMAND, format!("{} --clipboard", SPAWN_TEMPLATE));
    assert_eq!(CLIPBOARD_COMMAND, shortcut(CB).full_command());
}

#[test]
fn manual_instructions_and_conflict_hints_all_pass_the_class() {
    let des = [
        "GNOME",
        "Pop!_OS",
        "KDE Plasma",
        "Cinnamon",
        "XFCE",
        "MATE",
        "LXQt",
        "LXDE",
        "COSMIC",
        "i3",
        "Sway",
        "Hyprland",
        "anything else",
    ];
    for de in des {
        let text = get_manual_instructions(de);
        let with_command: Vec<&str> = text.lines().filter(|l| l.contains("spawn-at")).collect();
        assert!(!with_command.is_empty(), "{de} shows no command");
        for line in with_command {
            assert!(
                line.contains(&format!("-c {APP_ID} win11clip ")),
                "{de}: {line}"
            );
        }
        assert!(!text.contains("@CLIPBOARD_COMMAND@"));
        assert!(
            !text.contains("Clipboard History"),
            "{de} still shows the old name"
        );
    }
    // the sway / i3 / Hyprland lines users are told to add
    for text in [
        get_manual_instructions("i3"),
        get_manual_instructions("Sway"),
        i3_conflict_steps(Path::new("/h/i3/config")),
        sway_conflict_steps(Path::new("/h/sway/config")),
        hyprland_conflict_steps(Path::new("/h/hypr/hyprland.conf")),
    ] {
        let binds: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("bindsym ") || l.starts_with("bind = "))
            .collect();
        assert!(!binds.is_empty());
        for line in binds {
            assert!(line.contains(&format!("exec spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11clip --clipboard"))
                || line.contains(&format!("exec, spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11clip --clipboard")), "{line}");
        }
    }
}

#[test]
fn own_command_is_recognised_in_every_form_a_release_wrote_and_in_the_new_one() {
    let forms = [
        v075("--clipboard"),
        upstream_class("--clipboard"),
        own_class_old_command("--clipboard"),
        current("--clipboard"),
        "\"/h/a b/spawn-at\" spawn --anchor cursor -o -15 -15 -m 10 -c dev.gustavosett.clipboard-history /usr/bin/win11-clipboard-history --clipboard".to_string(),
        format!("spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} /usr/bin/{BINARY_NAME} --clipboard"),
        format!("spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} /usr/lib/win11-clipboard-history/win11-clipboard-history-bin --clipboard"),
    ];
    for f in &forms {
        assert_eq!(own_command_args(f), Some("--clipboard"), "{f}");
    }
    assert_eq!(own_command_args(&v075("--emoji")), Some("--emoji"));
    assert_eq!(own_command_args(&current("--emoji")), Some("--emoji"));
    // not ours
    assert_eq!(own_command_args("gnome-terminal"), None);
    assert_eq!(
        own_command_args("spawn-at spawn --anchor cursor firefox"),
        None
    );
    assert_eq!(
        own_command_args("xdotool spawn --anchor cursor win11clip --clipboard"),
        None
    );
    // the class after -c is not the program: another app run with our class is not ours
    assert_eq!(
        own_command_args(&format!(
            "spawn-at spawn --anchor cursor -c {APP_ID} firefox --clipboard"
        )),
        None
    );
}

#[test]
fn older_commands_are_listed_without_the_current_one() {
    let s = shortcut(EMOJI);
    let older = older_configs(&s, COMMAND_NAME, "/h/.local/bin/spawn-at");
    let cmds: Vec<String> = older.iter().map(|o| o.full_command()).collect();
    let now = resolved(EMOJI, "/h/.local/bin/spawn-at").full_command();
    assert_eq!(now, current("--emoji"));
    assert!(!cmds.contains(&now));
    // all three forms of the old command, with a bare and with a full-path spawn-at
    assert!(cmds.contains(&v075("--emoji")));
    assert!(cmds.contains(
        &"/h/.local/bin/spawn-at spawn --anchor cursor -o -15 -15 -m 10 win11-clipboard-history --emoji"
            .to_string()
    ));
    assert!(cmds.contains(&upstream_class("--emoji")));
    assert!(cmds.contains(&own_class_old_command("--emoji")));
    // every one runs the old command
    assert!(cmds.iter().all(|c| !c.contains(" win11clip ")));
    let mut unique = cmds.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), cmds.len());
    // the app executable as a full path is covered too
    assert!(cmds
        .iter()
        .any(|c| c.ends_with(" /usr/bin/win11-clipboard-history --emoji")));
    assert!(cmds.iter().any(|c| c
        .ends_with(" /usr/local/lib/win11-clipboard-history/win11-clipboard-history-bin --emoji")));
}

// ---- gsettings (GNOME) with an injected runner --------------------------------------------

type Store = Rc<RefCell<HashMap<(String, String), String>>>;

struct FakeGsettings(Store);

impl GsettingsRunner for FakeGsettings {
    fn available(&self) -> bool {
        true
    }

    fn run(&self, args: &[&str]) -> Result<String> {
        let mut store = self.0.borrow_mut();
        let key = (args[1].to_string(), args[2].to_string());
        match args[0] {
            "get" => Ok(store.get(&key).cloned().unwrap_or_else(|| {
                if args[2] == "custom-keybindings" {
                    "@as []"
                } else {
                    "''"
                }
                .to_string()
            })),
            "set" => {
                store.insert(key, args[3].to_string());
                Ok(String::new())
            }
            "reset" => {
                store.remove(&key);
                Ok(String::new())
            }
            other => panic!("unexpected gsettings call {other}"),
        }
    }
}

const BASE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings";
const BSCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";

fn get(store: &Store, leaf: &str, key: &str) -> String {
    store
        .borrow()
        .get(&(format!("{BSCHEMA}:{BASE}/{leaf}/"), key.to_string()))
        .cloned()
        .unwrap_or_default()
}

fn list(store: &Store) -> Vec<String> {
    let raw = store
        .borrow()
        .get(&(LIST_SCHEMA.to_string(), "custom-keybindings".to_string()))
        .cloned()
        .unwrap_or_default();
    raw.split('\'')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_string())
        .collect()
}

fn seed(store: &Store, leaf: &str, cmd: &str, binding: &str) {
    let schema = format!("{BSCHEMA}:{BASE}/{leaf}/");
    let mut st = store.borrow_mut();
    st.insert(
        (schema.clone(), "name".into()),
        "'Clipboard History'".into(),
    );
    st.insert((schema.clone(), "command".into()), format!("'{cmd}'"));
    st.insert((schema, "binding".into()), format!("'{binding}'"));
}

fn set_list(store: &Store, leaves: &[&str]) {
    let items: Vec<String> = leaves.iter().map(|l| format!("'{BASE}/{l}/'")).collect();
    store.borrow_mut().insert(
        (LIST_SCHEMA.to_string(), "custom-keybindings".to_string()),
        format!("[{}]", items.join(", ")),
    );
}

fn gnome(store: &Store) -> GSettings {
    GSettings::new_gnome().with_runner(Box::new(FakeGsettings(store.clone())))
}

#[test]
fn old_form_gnome_shortcuts_are_replaced_by_the_new_form_not_duplicated() {
    let store: Store = Rc::default();
    // v0.7.5 (bare spawn-at, no class) at a custom path, the unreleased build with the upstream
    // class at another, the build with the app's own id but the old command at a third, one at
    // the canonical path, and an unrelated shortcut.
    seed(&store, "custom0", &v075("--clipboard"), "<Super>v");
    seed(
        &store,
        "custom1",
        &upstream_class("--emoji"),
        "<Super>period",
    );
    seed(
        &store,
        "custom3",
        &own_class_old_command("--clipboard"),
        "<Ctrl><Alt>v",
    );
    seed(&store, ALT, &v075("--clipboard"), "<Ctrl><Alt>v");
    seed(&store, "custom2", "gnome-terminal", "<Super>t");
    set_list(&store, &["custom0", "custom1", "custom3", ALT, "custom2"]);

    let gs = gnome(&store);
    for id in [CB, ALT, EMOJI] {
        gs.register(&resolved(id, "/h/.local/bin/spawn-at"), false)
            .unwrap();
    }

    // exactly the three canonical entries plus the user's own
    let mut got = list(&store);
    got.sort();
    let mut want: Vec<String> = ["custom2", CB, ALT, EMOJI]
        .iter()
        .map(|l| format!("{BASE}/{l}/"))
        .collect();
    want.sort();
    assert_eq!(got, want);

    for (leaf, args, binding, name) in [
        (CB, "--clipboard", "<Super>v", "Win11Clip"),
        (ALT, "--clipboard", "<Ctrl><Alt>v", "Win11Clip (Alt)"),
        (EMOJI, "--emoji", "<Super>period", "Win11Clip Emoji Picker"),
    ] {
        assert_eq!(get(&store, leaf, "command"), format!("'{}'", current(args)));
        assert_eq!(get(&store, leaf, "binding"), format!("'{binding}'"));
        assert_eq!(get(&store, leaf, "name"), format!("'{name}'"));
    }
    // the old custom paths were cleared, the user's shortcut was not touched
    for old in ["custom0", "custom1", "custom3"] {
        assert_eq!(get(&store, old, "command"), "", "{old}");
    }
    assert_eq!(get(&store, "custom2", "command"), "'gnome-terminal'");
    assert_eq!(get(&store, "custom2", "binding"), "'<Super>t'");

    // registering again changes nothing
    let before = (list(&store), get(&store, CB, "command"));
    for id in [CB, ALT, EMOJI] {
        gs.register(&resolved(id, "/h/.local/bin/spawn-at"), false)
            .unwrap();
    }
    assert_eq!((list(&store), get(&store, CB, "command")), before);
}

#[test]
fn a_fresh_gnome_install_gets_the_new_form() {
    let store: Store = Rc::default();
    gnome(&store)
        .register(&resolved(EMOJI, "spawn-at"), false)
        .unwrap();
    assert_eq!(list(&store), vec![format!("{BASE}/{EMOJI}/")]);
    assert!(get(&store, EMOJI, "command").contains(&format!("-c {APP_ID} win11clip ")));
}

// ---- which handlers clean up older entries, and with which commands -----------------------

struct Recorder {
    kind: OlderEntries,
    removed: RefCell<Vec<String>>,
}

impl ShortcutHandler for Recorder {
    fn name(&self) -> &str {
        "recorder"
    }
    fn register(&self, _: &ShortcutConfig) -> Result<()> {
        Ok(())
    }
    fn unregister(&self, s: &ShortcutConfig) -> Result<()> {
        self.removed.borrow_mut().push(s.full_command());
        Ok(())
    }
    fn older_entries(&self) -> OlderEntries {
        self.kind
    }
}

#[test]
fn handlers_that_find_entries_by_command_drop_the_old_ones_before_registering() {
    let s = shortcut(CB);
    for (kind, before_register, expect_calls) in [
        (OlderEntries::Overwritten, true, false),
        (OlderEntries::Overwritten, false, false),
        (OlderEntries::RewrittenOnRegister, true, false),
        (OlderEntries::RewrittenOnRegister, false, true),
        (OlderEntries::FoundByCommand, true, true),
        (OlderEntries::FoundByCommand, false, true),
    ] {
        let h = Recorder {
            kind,
            removed: RefCell::new(Vec::new()),
        };
        remove_older_entries(&h, &s, COMMAND_NAME, "spawn-at", before_register);
        let removed = h.removed.borrow();
        assert_eq!(
            !removed.is_empty(),
            expect_calls,
            "{kind:?} before_register={before_register}"
        );
        assert!(
            removed.iter().all(|c| !c.contains(" win11clip ")),
            "the new command is never removed"
        );
        if expect_calls {
            // all three older forms of the command are among the removed
            for form in ["spawn-at spawn --anchor cursor -o -15 -15 -m 10 win11-clipboard-history --clipboard",
                &format!("spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {UPSTREAM_APP_ID} win11-clipboard-history --clipboard"),
                &format!("spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11-clipboard-history --clipboard")] {
                assert!(removed.iter().any(|c| c == form), "{form}");
            }
        }
    }
}

#[test]
fn the_real_handlers_declare_how_they_treat_older_entries() {
    assert_eq!(GnomeHandler.older_entries(), OlderEntries::Overwritten);
    assert_eq!(KdeHandler.older_entries(), OlderEntries::Overwritten);
    assert_eq!(CosmicHandler.older_entries(), OlderEntries::FoundByCommand);
    assert_eq!(LxdeHandler.older_entries(), OlderEntries::FoundByCommand);
    assert_eq!(I3Handler.older_entries(), OlderEntries::RewrittenOnRegister);
    assert_eq!(
        SwayHandler.older_entries(),
        OlderEntries::RewrittenOnRegister
    );
    assert_eq!(
        HyprlandHandler.older_entries(),
        OlderEntries::RewrittenOnRegister
    );
}

// ---- sway / i3 / Hyprland rewrite the old line in place -----------------------------------

fn bindsym(binding: &str, command: &str) -> String {
    format!("bindsym {binding} exec {command}")
}

#[test]
fn an_old_bindsym_line_is_rewritten_in_place_and_the_parked_original_is_left_alone() {
    let new_line = bindsym(
        "$mod+v",
        &format!(
            "spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11clip --clipboard"
        ),
    );
    let mut lines: Vec<String> = [
        "set $mod Mod4".to_string(),
        "# bindsym $mod+v exec rofi # Commented by win11-clipboard-history".to_string(),
        String::new(),
        "# Clipboard History (added by win11-clipboard-history)".to_string(),
        bindsym("$mod+v", &v075("--clipboard")),
        bindsym("$mod+period", &v075("--emoji")),
    ]
    .to_vec();

    assert!(rewrite_own_binding(
        &mut lines, "bindsym", "$mod+v", &new_line
    ));
    assert_eq!(
        lines[1],
        "# bindsym $mod+v exec rofi # Commented by win11-clipboard-history"
    );
    assert_eq!(lines[4], new_line);
    // the marker above the rewritten line is brought up to date
    assert_eq!(lines[3], ADDED_MARKER);
    assert!(
        lines[5].ends_with("win11-clipboard-history --emoji"),
        "other bindings are not touched"
    );
    let live: Vec<&String> = lines
        .iter()
        .filter(|l| l.starts_with("bindsym $mod+v"))
        .collect();
    assert_eq!(live.len(), 1, "no duplicate live binding");

    // nothing to rewrite for a binding we never wrote
    assert!(!rewrite_own_binding(
        &mut lines, "bindsym", "$mod+x", &new_line
    ));
    // a line of the new name is ours as well
    let mut now = vec![bindsym("$mod+v", &current("--clipboard"))];
    assert!(rewrite_own_binding(
        &mut now, "bindsym", "$mod+v", &new_line
    ));
}

#[test]
fn an_old_hyprland_line_is_rewritten_in_place() {
    let new_line = format!(
        "bind = SUPER, V, exec, spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c {APP_ID} win11clip --clipboard"
    );
    let mut lines = vec![format!("bind = SUPER, V, exec, {}", v075("--clipboard"))];
    assert!(rewrite_own_binding(
        &mut lines, "bind", "SUPER, V", &new_line
    ));
    assert_eq!(lines, vec![new_line]);
}

#[test]
fn parked_bindings_are_restored_whichever_name_parked_them() {
    // The text an earlier release wrote, and the text this one writes.
    assert_eq!(
        restore_parked_line("# bindsym $mod+v exec rofi # Commented by win11-clipboard-history"),
        "bindsym $mod+v exec rofi"
    );
    let parked = park_line("bindsym $mod+v exec rofi");
    assert_eq!(
        parked,
        "# bindsym $mod+v exec rofi # Commented by win11clip"
    );
    assert_eq!(restore_parked_line(&parked), "bindsym $mod+v exec rofi");
    // other lines are not touched
    assert_eq!(restore_parked_line("set $mod Mod4"), "set $mod Mod4");
    assert_eq!(
        restore_parked_line("# a plain comment"),
        "# a plain comment"
    );
}

#[test]
fn the_added_marker_is_recognised_under_both_names() {
    assert_eq!(ADDED_MARKER, "# Win11Clip (added by win11clip)");
    assert!(is_added_marker(ADDED_MARKER));
    assert!(is_added_marker(
        "# Clipboard History (added by win11-clipboard-history)"
    ));
    assert!(!is_added_marker("# something else"));
}

#[test]
fn lines_of_either_name_are_this_apps_own() {
    assert!(names_this_app(&current("--clipboard")));
    assert!(names_this_app(&v075("--clipboard")));
    assert!(!names_this_app("bindsym $mod+v exec rofi"));
}

// ---- KDE / LXQt: an existing entry gets the new shown name ---------------------------------

#[test]
fn set_ini_field_renames_only_inside_its_section() {
    let mut lines: Vec<String> = [
        "[Data_win11_clipboard_history]",
        "Comment=Clipboard History",
        "Name=Clipboard History",
        "",
        "[Data_other]",
        "Name=Clipboard History",
    ]
    .iter()
    .map(|l| l.to_string())
    .collect();
    assert!(set_ini_field(
        &mut lines,
        "Data_win11_clipboard_history",
        "Name",
        "Win11Clip"
    ));
    assert_eq!(lines[2], "Name=Win11Clip");
    assert_eq!(
        lines[5], "Name=Clipboard History",
        "another section is left alone"
    );
    // already current: no change reported
    assert!(!set_ini_field(
        &mut lines,
        "Data_win11_clipboard_history",
        "Name",
        "Win11Clip"
    ));
    assert!(!set_ini_field(&mut lines, "Missing", "Name", "x"));
}

// ---- command-keyed config files (i3-style) with an old-form entry ---------------------------

#[test]
fn the_legacy_ids_are_the_old_app_ids() {
    assert!(LEGACY_APP_IDS.contains(&LEGACY_COMMAND_NAME));
    assert_eq!(CB, LEGACY_COMMAND_NAME);
}
