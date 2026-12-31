# Plan: a new settings page

Status: **plan only, nothing built.** Written 2026-12-31 against `cleanup/2026-12`
(the bugs below were also checked on `fix/small-bugs-ci`). Size: **large, 3 runs**.

## The problem

Settings is one long page called "Personalization", about five screens in a 480×520 window that
cannot be resized. Some things on it do not do what they say, and some can lose data. Real
examples, seen on the built app in a test desktop:

- History holds 12 items. You click "Maximum History Size", select the `50` and type `200`.
  After the first key, `2`, ten items are **already deleted**; finishing `200` does not bring
  them back.
- You switch "Always on Top" off. The popup still sits above every window.
- You move a slider with the arrow keys. It moves, and nothing is saved.

The bugs behind this page are B65 to B72 in [STATUS](../experiments/STATUS.md).

## What you see

A resizable window (640×560), groups on the left, one line of explanation under each setting.
Changes apply at once; anything that removes something offers **Undo**.

```
+------------------------------------------------------------------+
|  Settings                                                        |
|  > General      |  History                                       |
|    History      |                                                |
|    Pickers      |  Keep at most            [ 50 ] items          |
|    clipsync     |  Oldest unpinned items go first.               |
|    Appearance   |                                                |
|    Advanced     |  Delete old items        [ Never          v ]  |
|                 |  Pinned items are never deleted.               |
|                 |                                                |
|                 |  Smart actions                            [on] |
|                 |  "Open link", colour chips and similar.        |
|                 |------------------------------------------------|
|                 |  Removed 38 older items.               [Undo]  |
+------------------------------------------------------------------+
```

| Group | Setting | One line under it | Default |
|---|---|---|---|
| General | Start at login | Win11Clip waits in the background after you sign in. | on |
| General | Keyboard shortcuts | Super+V, Super+. and Ctrl+Alt+V, and whether each is registered. | - |
| History | Keep at most | Oldest unpinned items go first. | 50 |
| History | Delete old items | Never, 1 hour, 1 day, 1 week, 1 month, or your own. Pinned stay. | Never |
| History | Smart actions | Buttons for links, colours and similar. | on |
| History | Keep formatting when pasting | Bold, links and tables survive the paste. | on |
| Pickers | Keep the popup open | Pick several emojis in a row (Wayland only; hidden on X11). | on |
| Pickers | My kaomoji | Add or remove your own. | none |
| Pickers | GIFs, Klipy key, content filter | See the [GIF plan](gif-picker-klipy.md). | off |
| clipsync | Connection, two switches | See below. | not linked |
| Appearance | Theme | Follow the system, light or dark. More in the [theming plan](theming.md). | system |
| Appearance | Background opacity | How much of the desktop shows through the popup. | 96 % |
| Appearance | Zoom | Size of text and items inside the popup. | 100 % |
| Appearance | Tray icon | Colour, light or dark. | colour |
| Advanced | clipsync command | Only if `clipsync` is installed somewhere unusual. | empty (found itself) |
| Advanced | Keep spawn-at up to date | Checks GitHub for a new spawn-at at each login and installs it. | see question 4 |
| Advanced | Run setup again, open data folder, reset to defaults | | - |

## Every current setting, traced in the code

"Seen" means reproduced on the built app (or a browser with a stubbed backend) during this run;
"code" means read but not reproduced.

| Setting today | What the code does | Works? | Proposal |
|---|---|---|---|
| Theme (`theme_mode`) | page class; "system" asks the portal | yes | keep |
| Dark and light transparency (two sliders) | set the gradient's alpha | **barely (seen): a solid 85 % background class sits under the gradient, so the sliders only move between 85 % and 100 % opaque** | fix, and merge into one slider |
| Dynamic Tray Icon (`enable_dynamic_tray_icon`) | dark system: light icon; light system: dark icon | does switch, but the dark icon is nearly invisible on a dark top bar, which GNOME keeps in light mode (code and icon file; not seen live) | replace the switch with "Tray icon: colour / light / dark" |
| Always on Top (`always_on_top`) | `window.rs` calls `set_always_on_top(true)`, the GNOME bridge's force-pin and `set_keep_above(true)` without looking at it | **no on GNOME Wayland (seen)**; X11 not tried | **remove**: the popup closes when it loses focus anyway |
| Keep the picker open (`keep_open_after_picker_paste`) | Wayland keep-open paste | yes, Wayland only | keep, show on Wayland only |
| Start at login (`start_at_login`) | autostart file | yes | keep |
| Tell clipsync not to sync pastes (`tell_clipsync_about_pastes`) | `clipsync ignore-next` before a paste | yes | keep, under clipsync |
| clipsync command (`clipsync_command`) | path used for `ignore-next` only; the rest uses the socket | yes, narrow | move to Advanced, say what it is for |
| Show clipsync activity (`show_clipsync_activity`) | follows clipsync's status feed | yes | keep, under clipsync |
| Auto-delete interval and unit | removes unpinned items by age, every ~30 s and on open | yes, but no question first: changing "days" to "minutes" can empty history at once | one list; ask before it deletes |
| Smart Actions (`enable_smart_actions`) | action buttons on items | yes | keep |
| UI Polish (`enable_ui_polish`) | only allows the compact view; the compact button stays and does nothing when off. The label promises animations | **not what it says (code)** | **remove**; the compact button always works |
| Maximum History Size (`max_history_size`) | saved and trimmed on every keystroke | **deletes data (seen)** | keep; save on Enter or leaving the box |
| UI Scale (`ui_scale`) | webview zoom; the window does not grow | yes, but the text says it resizes the window (code) | keep as "Zoom" |
| Sliders in general | save on mouse-up and touch-end only | **keyboard changes lost (seen)** | save on change, after a short pause |
| Custom Kaomoji | list in the settings file | yes; removing one has no Undo | keep, add Undo |
| Reset to defaults | writes defaults | **deletes your kaomoji without asking, can trim history to 50, and the "show setup wizard" signal it sends has no listener** (code) | see "Undo and reset" |

Also: UI text such as "Register Shortkeys" and "Window Transparency" gets plain names
(found by the UX audit, `docs/ux-audit-2026-12-24.md` on PR #18).

Outside the settings file: compact view is remembered in the webview's local storage (leave
it), and Win11Clip writes a login entry that **updates spawn-at from GitHub without telling
you** (`autostart_manager.rs`, `ensure_spawn_at_autoupdate`). The new page shows it.

## clipsync: an optional extra

Harsh, 25 Dec: Win11Clip must work without clipsync, and linking to a running one (or setting
one up) should be easy. So: **not linked by default**; while not linked, Win11Clip does not
connect to clipsync, runs no `clipsync` command, and shows nothing of it in the popup.

The queued run `win11clip-incoming-tiles` builds the first version of this flow. It had not run
when this was written: read what it built first, and only fill the gaps.

| State | How it is known | The clipsync group shows |
|---|---|---|
| Not linked, not found | no socket, no command, no service | "clipsync syncs your clipboard between your devices. Win11Clip works without it." **[How to set it up]** |
| Not linked, installed, stopped | command or `clipsync-daemon.service` exists, socket does not answer | "clipsync is installed but not running." **[Start and connect]** (asks first, then `systemctl --user start`) |
| Not linked, running | socket answers `status` | "clipsync is running on this computer." **[Connect]** (one click) |
| Linked, running | the feed delivers a snapshot | "Connected. 3 devices, 2 online.", the two switches, **[Unlink]** |
| Linked, not running | socket does not answer | "clipsync is not running. Nothing is sent." **[Start]** **[Unlink]** |
| Linked, too old for activity | `subscribe` not understood | "Pastes are not synced. Update clipsync to see devices." **[Unlink]** |

Unlink is one click, changes only Win11Clip's own setting, and can be undone. It never stops,
uninstalls or reconfigures clipsync.

"How to set it up" opens a short guide (a relay, a group key, pairing) that points to
clipsync's README. Win11Clip itself does not install anything or handle clipsync's keys. When
clipsync grows its own setup command, the button can run that.

## Undo and reset

One rule for the whole window (Harsh's undo rule): what you did and what followed by itself
are separate steps.

| You do | First Undo | Second Undo |
|---|---|---|
| Lower the limit from 200 to 20 (38 items removed) | the 38 items come back; "The limit is still 20, so they go at your next copy." | limit back to 200 |
| Choose "delete after 1 day" (old items removed) | the items come back, with the same warning | setting back |
| Remove a kaomoji, Unlink, Reset to defaults | that action, in one step | - |

- Before a change that would delete items, the page says how many and asks.
- **Reset to defaults** never deletes anything: your kaomoji, Klipy key, clipsync link and
  theme files are not touched, and if the history holds more than 50 items the limit stays as
  it is, with a line saying so.
- Undo lasts while the settings window is open. It does not restore anything you deleted by
  hand in the popup.

## Design, fitted to the code

- `src/SettingsApp.tsx` (916 lines) becomes `src/settings/`: a shell with the group list, one
  file per group, and shared `SettingRow`, `Switch` (exists), `Slider`, `NumberField` (commits
  on Enter and blur), `Select`, `UndoBar`.
- `user_settings.rs`: add `settings_version`; save by writing a temporary file and renaming it;
  if the file cannot be read, **keep it** as `user_settings.json.unreadable-<date>` and show a
  notice (today it silently becomes defaults and is overwritten on the next save).
- One source for defaults: a `get_default_settings` command replaces
  `src/utils/defaultSettings.ts`.
- `app/commands.rs`: `preview_history_change(settings) -> count`, and history changes return
  the removed items for Undo; `clipsync_state`, `clipsync_link`, `clipsync_unlink`.
- `app/window.rs`: drop the `always_on_top` branch.
- `tauri.conf.json`: settings window 640×560, resizable, minimum 520×420.

## Old settings files

Migration runs once, when `settings_version` is missing, after copying the file to
`user_settings.v1.json` (to go back to an older Win11Clip, copy it back).

| Old | New |
|---|---|
| `dark_background_opacity`, `light_background_opacity` | `background_opacity = 0.85 + 0.15 × old` (light value if the theme is "light", else dark), so the popup looks about as it did before the fix |
| `enable_dynamic_tray_icon` (either value) | `tray_icon = "color"` |
| `always_on_top`, `enable_ui_polish` | dropped |
| `auto_delete_interval` + `auto_delete_unit` | unchanged; shown as a list entry or "your own" |
| `tell_clipsync_about_pastes`, `show_clipsync_activity`, `clipsync_command`, `keep_formatting_on_paste` | unchanged |
| (new) `clipsync_linked` | true if clipsync answers, or its command is found, at migration time and either switch is on; otherwise false. New installs: false |
| everything else | unchanged |

## Edge cases

- Settings window and popup open together: the popup updates live, as now.
- The file is changed by hand while the window is open: reload on focus.
- A value out of range in the file (`ui_scale: 9`): clamp, as now.
- Pinned items above the limit: the limit rises to their number, and the field says so.
- Transparency unavailable (NVIDIA, AppImage): the opacity row is greyed with the reason.
- Two clicks on "Connect", or clipsync dying mid-connect: one request, a clear failed state.
- 1.25 text scaling and a 520 px wide window: rows wrap, nothing is cut off.

## Test plan

- Rust: migration from today's file, a `small-bugs-ci` file, an unknown-key file and a broken
  file; atomic save; reset keeps kaomoji and history; each undo row in the table above.
- Frontend: number field commits only on Enter and blur; sliders save from the keyboard; every
  state of the clipsync group.
- GUI harness: one scenario per bug above (typing 200 keeps 12 items; arrow keys are saved;
  no clipsync process or socket use while not linked, with a fake socket).
- By hand: GNOME light and dark, 100 % and 125 % text.

## Build order

1. **Data safety first, on the old page** (run 1, small): history-size commit, ask before
   deleting, keyboard save, safe reset, opacity fix, keep unreadable files. These are worth
   shipping even if the new page waits.
2. New layout, removals, migration, Undo (run 2).
3. clipsync group on top of what `incoming-tiles` built (run 3).

## Open questions for Harsh

1. **Remove "Always on Top" and "UI Polish"?** Today both switches are close to empty: with
   Always on Top off the popup still covers your editor. **Recommended: remove both.** (The
   other choice, making Always on Top really work, lets a popup hide behind a window, where you
   cannot see it and it has lost focus.)
2. **After the update, should a running clipsync stay linked?** You update; clipsync is
   running; do image tiles and "Send to devices" just keep working? **Recommended: yes**;
   only new installs start unlinked.
3. **Should Win11Clip install clipsync for you?** For example a button that clones it, writes
   keys and starts the service. **Recommended: no, show the steps for now.** Keys and
   services belong to clipsync; give clipsync one `setup` command and call that later.
4. **The silent spawn-at updater: on or off?** Today every login downloads and installs a new
   spawn-at if there is one. **Recommended: a visible switch; stays on for existing installs,
   off for new ones.**
