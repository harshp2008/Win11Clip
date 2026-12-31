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

`--clipsync STATE` sets what clipsync looks like to every scenario that does not choose its own:
`stopped-clean` (the default: no socket, a fake `clipsync` command on PATH), `absent` (no socket,
no command), `stopped` (a socket file nobody listens on), `linked` (a running fake clipsync) or
`unlinked` (running, but Win11Clip's link is off). `--results DIR` writes each scenario's result
there the moment it finishes (`gui-STATE-results.jsonl`, and `gui-STATE-summary.md` rewritten
after each); `--resume` skips the scenarios already in it. [suite.md](suite.md) runs all five.

```bash
scripts/gui-test/run.sh --clipsync absent --results /tmp/gui-results flows.py
watch -n5 cat /tmp/gui-results/gui-absent-summary.md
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
| `rich_paste` | a rich text item arrives with its `text/html`, through Mutter (Win11Clip B22) |
| `rich_paste_plain` | with "Keep formatting when pasting" off, no `text/html` is offered |
| `formatting_switch` | turning it off in the Settings window counts at once, without a restart |
| `image_click` | a history image pastes (the target reads an 8x6 PNG) |
| `big_image_click` | an old history (picture inside `history.json`) with a PNG over 16 MiB: it is backed up, the picture moves into a file byte for byte, and a click pastes it (Win11Clip B23, B59) |
| `big_image_copy` | `xclip` copies a PNG over 16 MiB: it enters the history as a file with a thumbnail, `history.json` stays small, and after another copy a click pastes it (B59, B60) |
| `image_file_gone_says_so` | a picture whose file was deleted: a click shows "Not pasted: …", the popup stays, nothing is pasted |
| `terminal_shift` | Shift+click pastes into a VTE terminal; the app sends Ctrl+Shift+V |
| `open_and_escape` | what Super+V runs (`--clipboard` to the running app): focused, kept above, the target window saved (Win11Clip B24), Escape hides, focus returns; no focus-stealing notice |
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
| `emoji_rapid_varied` | 20 clicks at 50–100 ms on the first row's emojis (timed inside the shell), his settings, a classless window: all arrive in order, the popup stays open and focused, no notice (B34) |
| `emoji_rapid_30ms` | the same with 50 clicks at 30 ms (B34) |
| `tab_first_frame` | 6 alternations emoji ↔ clipboard through the real spawn-at (`Session.open_tab(spawn_at=True)`): the first 8 composited frames of the popup (`T.capture`) are blank or the new tab, never the old one (B36, issue 5) |
| `tab_first_frame_direct` | the same without spawn-at (4 alternations) |
| `first_show_after_start` | the first Super+. after a background start (as at login): every frame painted until the popup settles is blank or the emoji tab, and the start's own brief map left the content hidden (B41) |
| `ctrl_hold_cue_sends` | Send flow B: holding Ctrl puts the cue on the hovered row (the page's `send cue:` log line), it follows the pointer, a click sends once and pastes nothing, the popup stays, the item keeps its place in `history.json` (B53), releasing Ctrl hides the cue (B54), the notice reads "Sent to Test phone", a plain click pastes again |
| `ctrl_hold_keyboard` | no row under the pointer: the cue is on the selected row, Ctrl+Down moves it, Enter with Ctrl held sends that row |
| `ctrl_hold_clipsync_absent`, `ctrl_hold_clipsync_stopped`, `ctrl_hold_clipsync_quits` | clipsync not there, stopped (a socket file nothing listens on), or quitting while the popup is open: holding Ctrl shows no cue, Ctrl+click pastes, nothing fails; stopped: the menu has no Send to devices |
| `send_notice_words` | the fake clipsync answers "not connected", "paused", "sent": the notice reads "Not connected: it goes out when clipsync reconnects", "Not sent: sending is paused in clipsync", "Sent to Test phone"; never "clipsync: …" |
| `ctrl_f_with_send_mode` | with clipsync on, Ctrl+F opens the search and shows no cue; typing, Down, Enter paste the match |
| `shift_click_with_clipsync` | Shift+click pastes into a terminal (Ctrl+Shift+V) while clipsync runs; no send |
| `emoji_rate_50`, `emoji_rate_100`, `emoji_rate_200` | 10 clicks on different emojis at 50, 100 or 200 ms (timed inside the shell): all 10 arrive once, in order, the popup stays open. Each pick's latency, click to the target's text change, on one clock (CLOCK_MONOTONIC: the target's timeline and the app's `[W11C_PICK]` traces), goes to `latency-NAME-RUN.json` (B46, B48) |

## Layout checks (`layout.py`)

`scripts/gui-test/run.sh layout.py [SCENARIO ...]` runs each scenario in dark and light, with a
long history like Harsh's (12 items, long lines, an 84-letter word). Pictures are the popup's own
window image (`T.windowImage`, no pointer in it).

| Scenario | Checks |
|---|---|
| `row_text_column` | no text pixels in the rows' last 40 px with no row hovered (B37) |
| `menu_near_bottom` | right-click at the bottom right, "…" of the bottom row, Shift+F10 on the last row: the whole menu inside the popup (from its `item menu:` log line), "…" opens above its row (B40) |
| `scrollbar_gutter` | pointer on the scrollbar at w-9 (out of the 5 px where a press resizes the popup, B50), then pressed: nothing changes left of w-15 (the rows end 16 px from the edge); a thumb 2 to 5 px wide at rest grows by 3 to 9 px on hover; dragging it scrolls the list (B38, B39, B49) |
| `send_cue_layout` | Send flow B: holding Ctrl over a row changes pixels only inside that row (outline along its whole width, send icon); after Ctrl+click only the row's icon changes above the bottom notice and the notice shows; the item keeps its place; once the notice is gone and Ctrl released the popup is as before (the "Nm ago" digits are ignored there, they tick over a minute) |
| `image_rows` | six pictures of the layout spec's table (wide, tall, small, pixel art, with alpha): popup 360 × 400, no type icon, the frame about 270 px wide and its height by the spec's rule, the card 34 to 38 px taller than the frame, "W × H" in the footer, old images get a thumbnail at start (B42, B43) |

`run.sh --keep layout.py shots LABEL` writes `layout-{rows,hover,menu,scrollbar}-{dark,light}-LABEL.png`
(the ones in `docs/img/ux-round2/`); since round 3 it also takes the scrollbar at rest and hovered
on the list and the emoji tab. `run.sh --keep layout.py image-shots LABEL` writes the image rows
(`docs/img/round3/`), and `run.sh --keep layout.py send-shots LABEL` the Send flow pictures
(`send-{hovered,cue,sent}-THEME-LABEL.png`, in `docs/img/send-ctrl/`). The menu's placement logic also has unit tests without a
browser: `npm run test:unit`.

`Flow.start(clipsync=True)` runs a fake clipsync control socket (`Session.fake_clipsync`): it
answers `subscribe` with a snapshot (one phone), `status` with `0 {...}`, and every other
request with `Session.clipsync_reply` (`0 sent` unless a scenario sets another of clipsync's
answers), and records them. `Session.stop_fake_clipsync()` makes clipsync quit;
`Session.stale_clipsync_socket()` gives a socket file nothing listens on (a stopped clipsync).
The page's `send cue: row=N left= top= right= bottom=` and `send notice: STATE TEXT` lines
(`W11C_SHOW_DEBUG=1`) tell the scenarios where the cue is and what the notice says. `shots.py LABEL [menu]` takes the pictures of an item under the pointer (and its
menu) in dark and light theme, cropped to the popup.

## Memory (`memory.py`)

`scripts/gui-test/run.sh [--binary PATH] memory.py [MB ...]` (default `40 10`) starts the app with
a history that holds one random picture of each size, written the old way (inside
`history.json`), and prints per phase (first start, popup, paste, copy, later start) the peak PSS
of the app's process tree and the app process's peak RSS. It is a measurement, not a test.

## What it does not cover

* The real Super+V key binding (handled by gsd-media-keys, which does not run in the nested
  shell). Spawn-at itself runs only in `tab_first_frame`; the other scenarios send `--clipboard`
  themselves. For the real session, see [real-session.md](real-session.md).
* X11 sessions, other compositors, and apps other than GTK 3/4 and VTE targets.
* GIF paste (needs the network).
* Real hardware: a real mouse leaves windows in ways the virtual pointer may not.

## Writing a scenario

A scenario is a function `def name(f: Flow)` in `flows.py`, added to `SCENARIOS`. `f.start()`
starts the target and the app with the sample history; `f.open(tab)` opens the popup;
`f.click_popup(dx, dy, shift=False)` clicks at an offset from the popup's corner; `f.check(label,
ok, detail)` records a result. Popup offsets are at the top of `flows.py` (360x480 popup).
