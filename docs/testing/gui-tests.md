# GUI tests in a nested GNOME Shell

`scripts/gui-test/` runs the real Win11Clip binary against real windows, keys and clipboard,
without touching your desktop. Use it for anything about pasting, focus, showing and hiding.

```bash
npm run build && (cd src-tauri && cargo build --release)
scripts/gui-test/run.sh flows.py                    # every scenario, about 2.5 minutes
scripts/gui-test/run.sh flows.py emoji_multi:5      # one scenario five times
scripts/gui-test/run.sh --binary /path/to/win11clip-bin --keep flows.py text_click
```

To come closer to a real desktop, `W11C_EXTRA_EXTENSIONS="uuid ..."` enables more extensions in
the nested shell (copied from yours, never changed); `W11C_EXTRA_EXTENSIONS=enabled` takes every
extension enabled on your desktop now:

```bash
W11C_EXTRA_EXTENSIONS=enabled scripts/gui-test/run.sh flows.py emoji_multi_classless
```

The exit code is 0 only when every scenario passed. `--keep` keeps the sandbox folder (logs,
screenshots, `out/results.json`) and prints its path.

## What is isolated

`run.sh` starts everything inside `bwrap` in a fresh `mktemp -d /tmp/w11c-sandbox.XXXXXX`:

| Part | In the test | Your desktop |
|---|---|---|
| Compositor | `gnome-shell --headless --wayland --virtual-monitor 1280x800` (GNOME 46 tested) | not touched |
| Session and system bus | private (`dbus-run-session`, an empty system bus) | not reachable |
| HOME, XDG folders, `/tmp`, `/run` | inside the sandbox | hidden (`--tmpfs $HOME`) |
| Network | none (`--unshare-net`) | |
| Keyboard | `/dev/uinput` is never opened: `uinput_shim.c` (preloaded into the app) hands the app a socket, and the harness replays each key into the nested shell | not reachable |
| GNOME extensions | the repo's bridge extension, copies of `window-calls` and `spawn-at`, and a test driver (`shell-extension/`) that only exists in the nested shell | not changed |
| clipsync | a fake `clipsync` on `PATH` that only logs its arguments | the real daemon is not reachable |

The single-instance lock of the app is on the private session bus, so the test copy and your
running Win11Clip never see each other. The test driver extension runs any JavaScript it is
sent: never install it in a real session.

## Scenarios (`flows.py`)

Each scenario gets its own shell, app, target window and empty app data.

| Scenario | Checks |
|---|---|
| `text_click`, `text_enter` | a history text item pastes by click and by Enter; the popup hides; one `clipsync ignore-next` |
| `image_click` | a history image pastes (the target reads an 8x6 PNG) |
| `terminal_shift` | Shift+click pastes into a VTE terminal; the app sends Ctrl+Shift+V |
| `open_and_escape` | what Super+V runs (`--clipboard` to the running app): focused, kept above, Escape hides, focus returns; no focus-stealing notice |
| `click_away` | after the pointer was over the popup, clicking another window closes it (Win11Clip B30) |
| `drag_handle` | dragging the handle moves the popup and does not close it |
| `tab_switch` | `--clipboard` while the emoji tab is open switches in place and Enter pastes (Win11Clip B28) |
| `tab_click` | clicking through every tab keeps the popup open |
| `emoji_single` | one emoji pastes |
| `emoji_multi` | three emojis in a row, the popup stays open and focused after each; one `ignore-next` per emoji; clicking the target closes it |
| `emoji_same_twice` | the same emoji twice arrives twice; `ignore-next` only once (the clipboard already held it) |
| `emoji_keyboard` | arrow keys and Enter keep placing emojis; Escape closes |
| `emoji_terminal` | Shift+click on an emoji pastes into a terminal (Win11Clip B25) |
| `emoji_then_history` | a history paste after emojis still closes the popup |
| `emoji_setting_off` | with "Keep the picker open" off, a pick closes the popup as before |
| `reopen_after_keep_open` | after an emoji session, Super+V again opens, pastes and closes normally |
| `emoji_multi_classless` | `emoji_multi` with a window that has no class and no title on screen (`classless.py`, like UScreen's `evdi_helper`) and a copy of Harsh's settings file (Win11Clip B32) |
| `ctrl_click_sends` | with a fake clipsync: Ctrl+click asks clipsync to `send`, pastes nothing, the popup stays, the item is on the clipboard |
| `ctrl_enter_sends_selected` | arrow down selects the second item, Ctrl+Enter sends that one |
| `ctrl_click_without_clipsync_pastes` | without clipsync Ctrl+click pastes, as before |
| `menu_actions` | the "…" menu: Send to devices, Escape closes only the menu, Delete, Pin (checked in `history.json`); nothing pasted |
| `menu_without_clipsync` | without clipsync the menu's second entry is Delete (no Send to devices) |
| `right_click_menu` | right-click opens the menu without pasting; Down, Enter sends; a click on another item only closes the menu; the next click pastes |
| `click_away_classless` | the popup opens focused and kept above, and click-away closes it, with that window on screen (B32) |

`Flow.start(clipsync=True)` runs a fake clipsync control socket (`Session.fake_clipsync`): it
answers `subscribe` with a snapshot (one phone) and every other request with `0 sent`, and
records them. `shots.py LABEL [menu]` takes the pictures of an item under the pointer (and its
menu) in dark and light theme, cropped to the popup.

## What it does not cover

* Spawn-at's placement at the pointer (the harness sends `--clipboard` itself) and the real
  Super+V key binding (handled by gsd-media-keys, which does not run in the nested shell).
* X11 sessions, other compositors, and apps other than GTK 3/4 and VTE targets.
* GIF paste (needs the network).
* Real hardware: a real mouse leaves windows in ways the virtual pointer may not.

## Writing a scenario

A scenario is a function `def name(f: Flow)` in `flows.py`, added to `SCENARIOS`. `f.start()`
starts the target and the app with the sample history; `f.open(tab)` opens the popup;
`f.click_popup(dx, dy, shift=False)` clicks at an offset from the popup's corner; `f.check(label,
ok, detail)` records a result. Popup offsets are at the top of `flows.py` (360x480 popup).
