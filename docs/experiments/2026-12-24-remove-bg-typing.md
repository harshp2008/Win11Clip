# Emoji still closes on the real desktop, Send button out of the row, B29 setting removed

Work queue item `win11clip-remove-bg-typing`, attempt 1. Follows
[2026-12-24-emoji-clipsync.md](2026-12-24-emoji-clipsync.md) after Harsh tried its build on his
own session (24 Dec 17:16 to 17:22 IST).

| | |
|---|---|
| Date | 2026-12-24 |
| Time (IST) | 17:42 to 18:30 |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB (MemTotal 24008104 kB) |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0, Wayland |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-emoji` |
| Branch | `feat/emoji-clipsync` (draft PR #19, never merged), base `b351048`; the release binary is built from `1b43a27` (later commits are docs only) |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3 |
| Load | 16.5 at the start (other runs busy), 2.4 to 4.3 during the full test runs; 19 `claude` processes. No timing was measured, so no QUIET window was taken |

## What Harsh reported

1. "remove the option as it does nothing" (the "Close on Background Typing" setting, B29).
2. "this send buttton takes space and i don't like that" (the paper-plane button squeezes the
   item text on hover).
3. "clicking on emoji still closes the window".

## Part 1: emoji still closes (diagnosis, before any build)

Read only: his running Win11Clip (pid 1529071, `/usr/bin/win11clip-bin`, sha256 `a6124c8a…`,
the same file as this worktree's release build, started 17:18:01), the journal, the
window-calls extension, his settings file. Nothing of his was changed or restarted.

| Check | Found |
|---|---|
| Session | Wayland (`XDG_SESSION_TYPE=wayland` in the process environment) |
| App output | stdout and stderr are `/dev/null` (started with `setsid -f`), so its `[KeepOpen]` lines are lost |
| Journal | every paste (`clipsync ignore-next armed`) is followed 2 to 3 s later by a new show (`[ClipboardBridge] ... Elevating and pinning` four times): the popup closed and was opened again |
| Settings | no `keep_open_after_picker_paste` key; serde default is `true` (tested); `close_on_typing_when_unfocused` is read nowhere (grep), so it is not involved |
| `window-calls` `List` on his desktop (read-only call) | 4 windows; one of them, pid 9100 (`/home/harsh/.local/bin/evdi_helper`, UScreen's virtual display, running since 10:07), has **`"wm_class": null, "title": null`** (an override-redirect X window) |
| Win11Clip's parser (`focus_manager.rs`, `WcWindow`) | `wm_class: String` and `title: String` with `#[serde(default)]`: serde fills a *missing* field, not a `null` one, so the whole list fails to parse |

**Root cause.** On his desktop every window-calls `List` call fails to parse, because UScreen's
`evdi_helper` window reports `null` for its class and title and Win11Clip expects strings. With
no window list, the keep-open paste cannot find the popup or the saved target, returns "not
possible", and falls back to the ordinary paste, which hides the popup.

Why the nested shell passed: it has no window without a class. The same failure also breaks,
while UScreen runs: saving the target window (B24's fix), the B30 click-away check, `MakeAbove`
through window-calls and the focus steal on show. Ordinary pastes still work because hiding the
popup returns focus to the window underneath anyway.

### Fix (`f5c8c3b`)

`WcWindow`'s fields read `null` as their default (`null_as_default`), and `parse_window_list`
reads the list window by window, so one window it still cannot read is skipped (logged) instead
of hiding all the others. Nothing else changed: the keep-open sequence was right, it just never
got a window list.

### Proof: fails before, passes after, on a path like his session

| Test | On `a6124c8a` (the build he tried) | After the fix |
|---|---|---|
| unit `a_window_without_class_or_title_does_not_hide_the_others` (his List, titles shortened) | FAILED: `invalid type: null, expected a string` | ok |
| unit `one_unreadable_window_is_skipped_not_the_whole_list` | FAILED | ok |
| nested shell `emoji_multi_classless` (class-less override-redirect window from `classless.py`, a copy of his settings file) | FAIL: emoji 1 arrives, then the popup hides; app log `[KeepOpen] NotPossible("no saved target window")` after `JSON parse error` | PASS 11/11 checks |
| nested shell `click_away_classless` | FAIL: click on another window leaves the popup open (B30 again) | PASS |
| `emoji_multi` (no class-less window) | PASS (why the first run missed it) | PASS |
| the two scenarios plus `emoji_keyboard` with **all 24 of his enabled extensions** loaded in the nested shell (`W11C_EXTRA_EXTENSIONS=enabled`) | | 3/3 PASS |

In the nested window list the class-less window looks exactly like his: `frame_type 7`,
`window_type 15`, `wm_class null`, `title null`.

Runtime check of the setting: with his settings file (no `keep_open_after_picker_paste` key)
the app took the keep-open path (the popup stayed open, three `ignore-next` for three emojis),
so the key defaults to on at runtime too.

What the scenario cannot cover: the real Super+. binding and spawn-at's placement (the harness
sends `--emoji` itself), and real mouse hardware. The cause sits below both: every List call.

## Part 2: Send button out of the row (`f57b6e2`, pictures `3ca0f71`)

Checked first (grep; gortex has no text search on this worktree): Ctrl+click was bound nowhere;
Ctrl+Enter only by the item itself (Send to devices); `Ctrl+F` (search) and `Ctrl+Home/End`
(picker grids) are unrelated. A keyboard selection already existed: arrow keys move a ringed
focus (`useHistoryKeyboardNavigation`), Enter pastes it, and since B28 the first item is selected
when the clipboard tab opens. So nothing had to be added for (d).

What the before pictures showed: the hover buttons sat in a flex column with `opacity-0`, so
**every** row kept room for them, hovered or not; item text wrapped at about 240 of 360 px.

Built as settled on 24 Dec 17:29: no paper-plane button; the hover controls (smart actions and
"…") are laid over the item's top right corner on a small card-coloured background; "…" opens
Pin/Unpin, Send to devices (hint "Ctrl+click", only while clipsync runs) and Delete; right-click
opens the same menu at the pointer; plain click pastes, Shift+click pastes into a terminal,
Ctrl+click sends; arrows select, Enter pastes, Ctrl+Enter sends the selection. No sending pane.

Pictures (nested shell, `shots.py`, fake clipsync): `docs/img/rowhover/`, shown in
[../design/ui-ideas-2026-12.md](../design/ui-ideas-2026-12.md).

| Scenario (fake clipsync control socket in the harness) | Result |
|---|---|
| `text_click` (plain click pastes), `terminal_shift` (Shift+click), `text_enter` (Enter) | unchanged, in the full run below |
| `ctrl_click_sends` | PASS 4/4 |
| `ctrl_enter_sends_selected` | PASS 4/4 |
| `ctrl_click_without_clipsync_pastes` | PASS 2/2 |
| `menu_actions` | first run FAIL: my scenario pinned first, the "Pinned"/"Recent" headers moved the rows, so its next click hit an item (it pasted the image); reordered (Pin last), PASS 9/9 |
| `menu_without_clipsync` | PASS 2/2 |
| `right_click_menu` | PASS 5/5 |

### Choices, and how to undo each

| Choice | Undo |
|---|---|
| Hover controls laid over the corner (they cover the end of the first line while the pointer is on the item, as in Windows 11) | revert `f57b6e2` (back to the paper-plane row) |
| The "…" does not show for a keyboard-selected item, only on hover or while its menu is open (else it would always cover the first item's text) | add `group-focus-within:opacity-100` to the overlay in `HistoryItem/index.tsx` |
| Menu entry is called "Delete" (the old button's tooltip and Windows 11's word) rather than "Remove" | `label` in `menuActions` |
| A click outside an open menu only closes it (the click is swallowed), as in Windows | `away` in `_ItemMenu.tsx` |
| Menu key and Shift+F10 also open the menu (keyboard users) | `onKeyDown` in `HistoryItem/index.tsx` |
| Footer hint "· Ctrl+click sends to devices" while clipsync runs (the ideas doc asked for a visible hint) | `ClipboardTab.tsx` footer |
| clipsync's answer stays under the item for 2.5 s; "Sending to devices…" while busy | `SendState` in `HistoryItem/index.tsx` |
| Without clipsync, Ctrl+click pastes like a plain click | `handleClick` |

## Part 3: "Close on Background Typing" removed (`e5f6f15`)

Gortex (`UserSettings.close_on_typing_when_unfocused`: one result, the field itself) and grep
agree: only declared, saved and shown, never read. So it was not part of part 1's cause.
Removed: the toggle in `SettingsApp.tsx`, the key in `types/clipboard.ts` and both frontend
defaults, the backend field and its default. A test loads Harsh's exact file (key present, set
to `false` to make sure it is really read and ignored), checks his values arrive, and that the
next save drops the key. B29 closed: removed at Harsh's request. The GUI harness keeps the key
in its copy of his settings on purpose (an old file).

Undo: `git revert e5f6f15`. Installed 0.7.6 reading a file without the key uses its default.

## Part 4: `SingleMainWindow=true` (`d4cfb37`)

Added to the repo's menu entry (`bundle/linux/io.github.harshp2008.win11clip.desktop`), the
AppImage template (`appimage.desktop`) and the AppImage entry `install.sh` writes. Not to the
hidden entry or the autostart entry (not launchers). `desktop-file-validate` passes;
`tests/naming.rs` checks the key. Installed entries are not touched; they get it with the next
package. Undo: `git revert d4cfb37`.

## Part 5: install script through the gateway (`6ca18f1`)

Backup and restart as harsh; the one root step uses `sudo -n` when that works, otherwise the
script stops after the backup and prints the exact root command and the restart command.
`--root-step DIR` only copies (sha256 recorded by the backup step, checked before and after the
copy, owner and mode of the installed file kept, atomic rename; refuses if the folder is not
writable). `--restart` refuses when the installed file is not the recorded build. `revert.sh`
has the same three modes. `scripts/test-install-test-build.sh`: 28/28 against a fake install
with a `sudo` that always refuses. Documented in
[../install-test-build.md](../install-test-build.md) ("Installing through the gateway").
Undo: `git revert 6ca18f1` (back to the sudo-only script).

## Part 6: full checks

| Suite | Result | Time |
|---|---|---|
| `scripts/cargo-test-sandboxed.sh --no-fail-fast` | **179 passed, 1 failed (B27, known, machine-dependent), 1 ignored** (live clipsync test, needs a group); lib 137 + 1 failed, bin 4, clipsync_feed 5, clipsync_notify 14, ipc_args 1, naming 18 | 11 s warm |
| `cargo fmt --check`, `cargo clippy --tests --locked -- -D warnings` | clean | |
| `npm run lint` (tsc + eslint, 0 warnings) | clean | |
| `prettier --check` | my one slip in `SettingsApp.tsx` fixed (`1b43a27`); `ClipsyncPendingTile.tsx`, `SetupWizard.tsx`, `symbolService.ts` were already unformatted at the base, left alone | |
| GUI harness, all 25 scenarios, final binary `87294193…` | run 1: 24/25 (`emoji_single`: the click landed on the first history item, see Bugs); run 2: **25/25** | 218 s, 198 s |
| `emoji_single` repeated | 5/5 and 10/10 on the final binary; 10/10 on `a6124c8a` | |
| new real-path scenarios on `a6124c8a` / final | `emoji_multi_classless` FAIL / PASS, `click_away_classless` FAIL / PASS | |
| with all 24 of Harsh's extensions (`W11C_EXTRA_EXTENSIONS=enabled`) | 3/3 | 28 s |
| `scripts/test-install-test-build.sh` | 28/28 (twice) | 3 s |

Counts: Rust 179 (176 before this run, +2 window-list tests, +1 settings test); GUI 25 scenarios
(17 before, +2 class-less window, +6 item menu and Ctrl paths); install script 28 checks (new).

## Part 7: release binary

`npm run build`, then `cargo build --release --locked` in `src-tauri`, from `1b43a27`:
`src-tauri/target/release/win11clip-bin`, sha256
`87294193aeb1d23b1eb7ab6c0698b1e63df9de767937882c8374bf044c0a208c`. Not installed (Duet does
that with a backup, see the report). The build Harsh tried (`a6124c8a…`) was kept for the
before runs in this session's scratch folder only.

## Bugs

| # | State | Bug |
|---|---|---|
| Win11Clip B32 | fixed `f5c8c3b` | window-calls `List` with a `null` class or title (UScreen's `evdi_helper`) failed to parse: keep-open fell back to paste-and-close; also broke saving the target, B30's click-away and MakeAbove through window-calls |
| Win11Clip B29 | closed `e5f6f15`: removed at Harsh's request | "Close on Background Typing" did nothing |
| B27 | open, known | `test_is_adaptive_dock_installed` depends on the machine |
| observation (no number) | seen once, not reproduced | `emoji_single` in the first full run: the click meant for the first emoji pasted the first history item, so the popup was showing the clipboard tab. 1 of 17 runs on the final binary, 0 of 10 on `a6124c8a`; that path (`show_tab`, the show gate) was not changed in this run. If it comes back: keep the sandbox (`--keep`) and look at `emoji_single-*-open1-emoji.png` |
| test-only | fixed in the scenario | `menu_actions` pinned first; the new "Pinned" headers moved the rows (not an app bug) |

## Choices, and how to undo each (summary)

| Choice | Undo |
|---|---|
| B32: `null` reads as default, an unreadable window is skipped | revert `f5c8c3b` |
| GUI harness: class-less window, Harsh's settings copy, `W11C_EXTRA_EXTENSIONS`, fake clipsync socket, `shots.py` | test-only; revert the `scripts/gui-test/` hunks |
| Item menu, Ctrl+click, overlay (details in part 2) | revert `f57b6e2` |
| "Close on Background Typing" removed | revert `e5f6f15` |
| `SingleMainWindow=true` | revert `d4cfb37` |
| Install script: sudo -n or print the root step; `--root-step`, `--restart` | revert `6ca18f1` |

**Revert this run:** `git revert --no-edit b351048..HEAD` on the branch (or do not merge PR
#19). Nothing on this laptop was changed: Harsh's running Win11Clip (pid 1529071), its settings,
history, extensions and clipsync were only read (one read-only `List` call to window-calls).
Every `/tmp/w11c-sandbox.*` this run made was removed; two that were not this run's were left.

## NEEDS_HARSH

- Try the new build after Duet installs it (commands in the report, and
  [../install-test-build.md](../install-test-build.md)): several emojis in a row with UScreen
  running; hover an item ("…" over the corner, text full width); "…" and right-click menus;
  Ctrl+click and Ctrl+Enter with clipsync.
- Nothing in this run waits on a decision.

## Running status

### Done

- [x] Part 1 diagnosis (above)
- [x] Part 1 fix, unit tests, nested-shell scenarios with a class-less window (`f5c8c3b`)
- [x] Part 2 Send button out of the row, "…" menu, Ctrl+click, right-click; 6 new scenarios; before/after pictures (`f57b6e2`, `3ca0f71`, docs `95db411`)
- [x] Part 3 "Close on Background Typing" removed (`e5f6f15`), B29 closed
- [x] Part 4 `SingleMainWindow=true` (`d4cfb37`)
- [x] Part 5 install script through the gateway (`6ca18f1`)
- [x] Part 6 full checks; part 7 release binary `87294193…`; part 8 docs, STATUS, PR description

### To do

- [ ] Harsh tries the installed build (NEEDS_HARSH)

### Bugs

See "Bugs" above.

## Tracker entry

Written to `~/Documents/project-tracker.md` on this laptop (main, hostname `harsh`).
