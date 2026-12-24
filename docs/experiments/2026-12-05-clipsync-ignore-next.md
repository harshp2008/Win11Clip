# Telling clipsync that a paste is not a copy

| | |
|---|---|
| Date | 2026-12-05 |
| Time (IST) | about 20:40 to 21:35 |
| Model | Claude Sonnet 5.5 (`claude-sonnet-5-5`) |
| Branch | `feat/clipsync-ignore-next`, from `fix/paste-diagnosis` at `36fc739` |
| Commits | `d58d33c` (feature and tests), plus the commit that adds this file and the manual live check |
| Machine | GNOME Shell 46.0, Wayland, installed Win11Clip 0.7.6 (deb, unchanged by this work) |
| Laptop | not written down at the time (added 2026-12-24) |
| clipsync | `clipsync-lab`, branch `feat/overnight-fixes` |

Harsh was away, so nothing could be asked.

## Summary

* Pasting from Win11Clip now runs `clipsync ignore-next` right before it writes the clipboard,
  so clipsync does not send the paste to other devices.
* Checked with the real clipboard, the real clipsync daemon and a real phone through the new
  code path: two pastes of older items did not reach the phone, a normal copy did.
* **Not checked:** a paste from the running app's own window. The new build is not installed
  (installing needs sudo), and the popup cannot be driven without a person.
* **One step is still needed** before it does anything: put a `clipsync` command where
  Win11Clip can find it (below).

## Readings taken

* "Paste a history item" was read as every path where Win11Clip sets the clipboard in order
  to paste, including the emoji, symbol and kaomoji pickers and GIFs, because the rule is that
  pasting never syncs.
* There is no separate "paste as plain text" action. Click, Enter, Shift+Click and
  Shift+Enter all go through the `paste_item` command.
* Buttons that only copy (setup wizard, "copy GIF URL") are copies and do not call clipsync.
  The X11 URI-list path does not either: clipsync ignores local file lists.

## How it works

`src-tauri/src/clipsync_notify.rs`:

* At most 150 ms in total, of which reading the clipboard gets at most 50 ms. A command that
  does not finish is killed.
* Every failure is ignored. A failed, missing or hanging command writes one log line with no
  clipboard content.
* The call is skipped when the clipboard already holds exactly what is about to be written.
  clipsync notices changes by content, so it would not see that write, and the notice would be
  used up by the next real copy (clipsync bug B23). For images this is only done when
  Win11Clip itself put that image there last.
* No content detection, no tagging, no password logic.

Settings: "Tell clipsync not to sync pastes" (on by default), and an optional full path of the
command. Without a path, `clipsync` on `PATH` is used, then `~/.local/bin/clipsync`.

## Getting a `clipsync` command

`clipsync` is not on `PATH` today. `python3 -m pip install --user -e .` is **refused** on this
Ubuntu (`externally-managed-environment`). The installed console script would also take about
110 to 124 ms to start, too close to the 150 ms limit. clipsync-lab now has a small wrapper
(`scripts/clipsync-cli`, 41 to 47 ms for the module it runs). Link it once:

```bash
ln -s "/home/harsh/Documents/GITHUB PROJECTS/clipsync-lab/scripts/clipsync-cli" ~/.local/bin/clipsync
```

The link points into the clipsync-lab checkout, so it works only while the checked-out branch
there contains the script.

## Install

Not done. The build is at `src-tauri/target/release/bundle/deb/win11clip_0.7.6_amd64.deb`:

```bash
sudo apt install --reinstall "/home/harsh/Documents/GITHUB PROJECTS/Win11Clip/src-tauri/target/release/bundle/deb/win11clip_0.7.6_amd64.deb"
```

Then quit and start Win11Clip (or log out and in).

The package that was built before this change was kept next to it as
`win11clip_0.7.6_amd64.before-ignore-next.deb`; its binary matches the installed one, so
installing that file goes back.

## Tests

| | Before | After |
|---|---|---|
| `cargo test` | 125 passed, 1 failed | 135 passed, 1 failed |

The failure is the same one before and after:
`adaptive_dock::tests::test_is_adaptive_dock_installed` depends on the machine (B27 in
[STATUS.md](STATUS.md)). After: library 102 passed and that 1 failed, binary 4,
`clipsync_notify` 10, `ipc_args` 1, naming 18. `cargo fmt --check`,
`cargo clippy --tests -- -D warnings` and `npm run lint` are clean. The 10 new tests passed
30 of 30 times alone and 96 of 96 times with 8 copies running at once. They use a fake
`clipsync` and a fake clipboard.

## Live check

The daemon ran from `feat/overnight-fixes`, the phone (Android 16) was connected. A manual
test (`src-tauri/tests/clipsync_live.rs`, ignored by default) calls the same function the app
calls and writes a dummy value to the real clipboard. Counted: bytes the phone acknowledged on
its connection in the 4 seconds after each step. A clip is about 370 to 440 bytes; 0 to 2 bytes
is keep-alive traffic.

| Step | Phone acknowledged | Notice and write took |
|---|---|---|
| idle | 2 | |
| copy `CLIPSYNC-TEST-1`, `-2`, `-3` (`wl-copy`) | 437, 373, 371 | |
| paste `-3`, already the current item | 0 | 2 ms (no call: nothing changes) |
| paste `-1`, an older item | 0 | 55 ms |
| paste `-3`, an older item again | 2 | 65 ms |
| copy `CLIPSYNC-TEST-4` | 374 | |
| control: paste `-2` with the setting off | 374 | under 1 ms |
| idle | 0 | |

The daemon logged `ignore-next armed` and `clipboard change not sent: ignore-next` for the two
older pastes. The phone logged five received clips: copies 1 to 4 and the control.

## Not verified

* A paste from the installed app's popup (see above), including the pickers and GIFs.
* The new settings controls were linted and type-checked but not looked at in a running app.
* KDE, wlroots compositors and a plain X11 session.

## Left in your clipboard history

`CLIPSYNC-TEST-1`, `CLIPSYNC-TEST-2`, `CLIPSYNC-TEST-3`, `CLIPSYNC-TEST-4`.
