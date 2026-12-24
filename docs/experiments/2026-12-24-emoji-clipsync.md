# Emoji panel stays open, native clipsync integration, UI ideas

Work queue item `win11clip-emoji-clipsync`. Attempt 1 left only a build and an untracked
harness; attempt 2 did parts 1 and 2 and stopped at a usage limit; attempt 3 (a resume) did the
live clipsync check, its fixes, part 3 and the docs.

| | |
|---|---|
| Date | 2026-12-24 |
| Time (IST) | attempt 1 about 10:10 to 10:20 (no record); attempt 2 10:21 to about 11:45; attempt 3 13:15 to 14:05 |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh`, HP Laptop 15-fd1xxx |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads |
| RAM | 22 GiB (24008104 kB) |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0, Wayland |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-emoji` |
| Branch | `feat/emoji-clipsync`, from `origin/master` at `510798c`; head at the end of this record's commit |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3, Python 3.12.3, Pillow 10.2.0, bubblewrap 0.9.0, xclip 0.13, Xvfb (Ubuntu 24.04) |
| clipsync used for tests | `../clipsync-lab` at `a69a2ce` (2026-12-18), only read; run as a throwaway group |
| Installed app | win11clip 0.7.6 (deb), never changed; the live clipsync daemon and family-a never touched |

## Summary

- **The emoji panel closed after one pick because the backend ignored the frontend's "keep
  open" flag** and always ran the paste-and-close pipeline. Now, on Wayland, a picker paste
  moves focus to the target, sends the keys and gives focus back to the popup (setting "Keep
  the picker open", on). Four other popup bugs fixed on the way: Win11Clip B24, B25 (via B24),
  B28, B30.
- **clipsync integration**: Win11Clip follows clipsync's status feed: image placeholder with a
  failure state, the device each item came from, Send to devices (setting "Show clipsync
  activity", on). A live check against a real, throwaway clipsync found three bugs in the first
  version (all fixed, B31 among them) and one gap that needs a clipsync change (placeholders
  for confirming devices).
- **UI ideas**: [../design/ui-ideas-2026-12.md](../design/ui-ideas-2026-12.md), four mocks;
  nothing extra built beyond parts 1 and 2.
- Tests at the end: Rust 176 passed, 1 failed (B27, known), 1 ignored; GUI paste flows 17/17;
  clipsync live check 20/20; fake feed 3/3.

## Part 1: picking one emoji closes the window

### What had been tried, and why it failed

`git log` and the paste records: commit `b5d6e08` (2026-09-24) made the pickers send
`hideWindow: false` and changed their footer to "Click to paste • window stays open", but the
same commit left `paste_text` ignoring the argument (`_hide_window`, comment "Ignored: we
always do single-shot paste-and-close now"), and `PasteHelper::execute_paste_pipeline` always
hides the popup first so that the target gets focus for the keys. The same commit stopped
`set_focus`/`present` on Wayland because they make Mutter show "is ready" toasts (focus
stealing prevention); that is most likely why moving focus back to the popup was dropped. So
the attempt was frontend-only and the window always closed.

### Real cause, with evidence

- `paste_text` (main.rs) discarded `hide_window`; the pipeline hid the window, activated the
  saved target, waited 120 ms, sent Ctrl+V.
- The keys only need the target to have keyboard focus, not the popup to be hidden. The
  window-calls extension's `Activate` (already used by `position_and_show`) moves focus from the
  shell side and gives no toast (checked by counting notifications in the nested shell).
- On the Super+V path the target window was never saved (`show_tab` hidden branch), so the
  saved target was 0 (Win11Clip B24); emoji pastes into terminals got a raw `\x16` (B25) because
  the shift state never reached the backend either.
- Baseline GUI run on `510798c`: 9/15. `emoji_multi`: popup hidden after the first emoji;
  `emoji_terminal`: `\x16` in the terminal; `tab_switch`: Enter after Super+V from a picker did
  not paste (B28); `click_away`: clicking another window left the popup open after the pointer
  had been over it (B30, already broken before).

### The fix

`src-tauri/src/keep_open.rs`: activate the target, wait until the shell says it has focus (up to
400 ms, polling 10 ms), 60 ms, send the keys (Ctrl+V, Ctrl+Shift+V with Shift), 80 ms, activate
the popup again, 50 ms grace while a guard keeps the focus-out handler from hiding it. If the
target cannot get focus the popup is re-activated and the keys are never sent; any "not
possible" case falls back to the old pipeline. Only for picker pastes (`hideWindow: false`), only
on Wayland, only with the setting on. History items still paste and close. Nine unit tests with
a fake desktop.

- B24 (`ef49934`): the hidden branch of `show_tab` always saves the focused window (the popup is
  still hidden then, so it is never the one saved).
- B28 (`bb36abb`): switching to the clipboard tab by the shortcut sends a focus-first-item event.
- B30 (`c32934f`): on focus-out with the pointer inside, a 40 ms check asks the shell whether the
  popup still has focus; if not, it hides. First try used GTK's pointer state: fixed
  `click_away` but broke `drag_handle` (a compositor move grab also looks like focus-out and
  pointer-leave); the shell's focus window does not change during a drag, so that is used.
- Frontend: Shift state tracked globally (`utils/shiftState.ts`) and sent with every picker
  paste; recents refresh on `window-shown` instead of after each paste (no re-render under the
  pointer); footers say "window stays open" only when it does.

### GUI harness

`scripts/gui-test/` ([../testing/gui-tests.md](../testing/gui-tests.md)): headless nested GNOME
Shell in bwrap, private buses, tmpfs HOME, no network, uinput shim relaying keys into the
nested shell, GTK4/GTK3/VTE target windows, 17 scenarios. Fixes made to it on the way: pass
`XAUTHORITY` from the nested shell (Xwayland refused the app), a fake `/sys/class/input` node so
the uinput readiness check passes, one key socket per session.

| Build | Result | Time |
|---|---|---|
| baseline `510798c` | 9/15 (scenarios at the time) | |
| keep-open v1 | 14/15 | |
| v3 (final part 1 code) | 17/17 | 2 m 10 s |
| final part 1, 3 runs in a row | 17/17, 17/17, 17/17 | 2 m 30 s, 2 m 17 s, 2 m 33 s |
| final build with clipsync (`a6124c8a…`) | 17/17 | 2 m 27 s |

## Part 2: native clipsync integration

### What clipsync offers (read from clipsync-lab, not changed)

The control socket's `subscribe` streams JSON lines: `snapshot` (you, connected, paused, hub,
devices with id, name, kind, colour index 0 to 5, online), then `roster`, `flow`, `hub`,
`rules`, `lagged`. `flow` has `dir` in/out/arrived, `from`/`to`, `mime`, `bytes`, `time`, and
for confirming devices `clip` and `confirms`. No content, no hashes. At most 16 subscribers.
`send` sends what is on the clipboard; `ignore-next` arms suppression.

### What was built

Backend first (`d476a6d`), UI after (`f050c71`); see [../clipsync.md](../clipsync.md).

- `clipsync_feed.rs`: a pure `Feed` model (no sockets, no clock) plus a reader thread that
  subscribes, retries after 2, 5, 10, then 30 s, and is off when the setting is off.
- The clipboard watcher asks the feed which device a new item came from; the item stores it
  (`source`, absent for local copies and in older files).
- `send_item_to_devices`: `ignore-next` (skipped when the clipboard already holds the item,
  else the notice would swallow the next real copy, clipsync B23), write the item, `send`.
- UI: dashed placeholder tile, "from <device>" with its colour on the time line, Send button and
  Ctrl+Enter, clipsync's answer under the item for 2.5 s, a settings switch.

### Live check against a throwaway clipsync, and what it found

`scripts/clipsync-live/` ([../testing/clipsync-live.md](../testing/clipsync-live.md)): a relay
and two daemons on 127.0.0.1, group `w11c-live-test` with a random token and key, discovery off,
one Xvfb each; Win11Clip in bwrap without `/dev/uinput` and with an empty `/run/user/<uid>`.

| Build | Result | Found |
|---|---|---|
| feed v1 | 15/18 | Send to devices: clipsync answered "nothing to send" (B31) |
| v2 (B31 fixed) | 16/18 | image sometimes not credited |
| v3 (late credit) | 18/19 | second phone text never credited |
| v4 (newest item) | 19/20 | same; raw feed recorded: the second flow was taken for the first one's echo |
| v5 (absorb only after an announce) | 18/20 | an early confirmed flow credited the local copy made a second before |
| v6 (local copies told apart by `flow out`) | 20/20 in 7 of 8 runs | the one miss was the check's own timing (fixed in the check) |
| final `a6124c8a…` | 20/20 (10 s); fake feed 3/3 (26 s) | |

The finding behind v2 to v6: **to a device that confirms delivery, the hub sends `flow in` only
after the device applied the clip** (`meshcore/hub.py`, `_handle_ack`); `flow in` at delivery
time is only for devices that do not confirm. So the event usually comes after the item is in
the history, and the first version opened a placeholder for it that nothing claimed: a false
"Image did not arrive" 15 s later, and no device on the item. Now a confirmed flow never shows
a placeholder and credits the newest unattributed item of its kind from the last 5 s; local
copies are marked by their `flow out` (whichever comes first) and never credited.

**Gap that needs clipsync:** for confirming devices there is no feed event before the image
lands, so **placeholders cannot show for current clipsync daemons**. clipsync already announces
big images to the receiver before sending (`clipsync/notices.py`, for its "Syncing image..."
notice). Proposed: publish that announce on the feed as
`{"event":"incoming","v":1,"from":"<id>","mime":"image/png","bytes":<n>}`. Win11Clip already
reads it (unit-tested), and absorbs the flows that follow it. Not done here: clipsync-lab is
another project and another run works there.

## Part 3: UI ideas

[../design/ui-ideas-2026-12.md](../design/ui-ideas-2026-12.md): what was built and why, and
four proposals with mocks drawn over real screenshots (`docs/design/mocks/make_mocks.py`):
filter by device, where a sent item arrived, a "placed" strip in kept-open pickers, a quiet
clipsync state; plus smaller items (light theme pass, B29, Ctrl+Enter hint, settings grouping).
Nothing beyond parts 1 and 2 was built: none of the proposals is both clearly better and
without a trade-off.

## Tests

| Suite | Before (`510798c`) | End | Time |
|---|---|---|---|
| `scripts/cargo-test-sandboxed.sh --no-fail-fast` | 135 passed, 1 failed (B27) | 176 passed, 1 failed (B27), 1 ignored | 12 to 19 s warm, 185 s first compile |
| of which lib unit tests | | 134 + 1 failed | |
| bin / clipsync_feed / clipsync_notify / ipc_args / naming | | 4 / 5 / 14 / 1 / 18 | |
| `cargo fmt --check`, `cargo clippy --tests --locked -D warnings`, `npm run lint` | | clean | |
| GUI paste flows | 9/15 | 17/17 | 2 m 27 s |
| clipsync live check | n/a | 20/20 | 10 s |
| clipsync fake feed | n/a | 3/3 | 26 s |

The sandboxed test script now also points `TMPDIR` and `XDG_RUNTIME_DIR` into the sandbox, so
no test can reach a running clipsync (found when a fake socket path under `target/` was too
long for a Unix socket).

## Bugs

| # | State | Bug |
|---|---|---|
| Win11Clip B24 | fixed `ef49934` | target window never saved on the Super+V path |
| Win11Clip B25 | fixed (B24 plus shift state) | emoji, symbol, kaomoji cannot paste into terminals |
| Win11Clip B28 | fixed `bb36abb` | Super+V from an open picker: Enter does not paste |
| Win11Clip B29 | open | "Close on Background Typing" (`close_on_typing_when_unfocused`) is read nowhere |
| Win11Clip B30 | fixed `c32934f` (was broken before) | clicking another window does not close the popup once the pointer was over it |
| Win11Clip B31 | fixed `ce835f1` for Send to devices | on X11 without a clipboard manager what Win11Clip writes is gone when its arboard handle drops; GNOME keeps it. Paste itself not changed |
| feed v1 (no number, never released) | fixed `8ffd6ef` | confirmed flows opened false "did not arrive" placeholders; items not credited; local copy credited |
| B27 | open, known | `test_is_adaptive_dock_installed` depends on the machine |
| observation | not a bug in use | if `Clipboard::new()` fails, a paste fails silently with the popup open (seen only in the harness) |

## Choices, and how to undo each

| Choice | Undo |
|---|---|
| Pickers stay open, on by default | Settings → "Keep the picker open" off (old behaviour); code: revert `f8d2d89` |
| Keep-open only on Wayland (X11 unchanged) | n/a |
| B30 uses the shell's focus window, not GTK's pointer state | revert `c32934f` |
| "Show clipsync activity" on by default; off means no connection at all | Settings switch; code: revert `d476a6d`, `f050c71`, `8ffd6ef`, `8cfaa27` |
| Feed read from the socket directly (not by running `clipsync subscribe`) | n/a |
| Placeholder timeout 15 s + 2 s/MiB, max 60 s; failure kept 60 s; late-credit window 5 s | constants at the top of `clipsync_feed.rs` |
| Confirmed flows never show a placeholder | `early` in `Feed::apply` |
| Send to devices moves the item to the top (as a paste does) | `send_again` write closure in main.rs |
| Ctrl+Enter for Send to devices (as clipsync's own UI plan proposes) | `HistoryItem` key handler |
| `source` stored in history.json | old versions ignore it (no `deny_unknown_fields`) |
| Device colour shades (clipsync gives only names) | `src/utils/deviceColors.ts` |
| Proposed `incoming` event shape | `Feed::apply`; nothing in clipsync to undo |
| B31: hold an arboard handle during a send | revert `ce835f1` |
| Test script sandboxes TMPDIR and XDG_RUNTIME_DIR | revert that hunk of `scripts/cargo-test-sandboxed.sh` |
| Nothing extra built from the UI ideas | n/a |

**Revert the whole branch:** do not merge the PR, or after a merge
`git revert --no-edit 510798c..<merge>`. Nothing on this computer needs undoing: the installed
app, its data, the shortcuts, extensions and clipsync were never changed. The run's own
`/tmp/w11c-sandbox.*` folders were removed (others' were left alone).

## NEEDS_HARSH

- **Install after live use looks right:** `scripts/install-test-build.sh` (asks for sudo; backs
  up the installed binary; undo `~/.local/share/win11clip-backups/latest/revert.sh`), then the
  checks in [../install-test-build.md](../install-test-build.md).
- **clipsync side:** put the image announce on the status feed (`incoming`, shape above), so
  placeholders show for current daemons.
- Pick from the UI proposals; decide B29 (implement or remove the setting).

## Running status

### Done

- [x] Part 1 with regression tests first (GUI harness), B24, B25, B28, B30
- [x] Part 2 backend, UI, live check and its fixes, B31
- [x] Part 3 ideas doc with mocks
- [x] Install script and doc (dry run checked with a fake HOME; not run for real)
- [x] README, STATUS, docs index, release notes (unreleased), feature and test docs

### To do (after this run)

- [ ] NEEDS_HARSH items above
- [ ] Run `cargo test` and the GUI harness in CI
- [ ] Light theme check of the new tile and tag
