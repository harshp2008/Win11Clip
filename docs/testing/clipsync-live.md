# clipsync live check

`scripts/clipsync-live/` checks Win11Clip's clipsync integration ([../clipsync.md](../clipsync.md))
against a **real clipsync**, run as a throwaway group on this computer only. Use it after any
change to `clipsync_feed.rs`, `clipsync_notify.rs`, the clipboard watcher or Send to devices.

```bash
npm run build && (cd src-tauri && cargo build --release)
scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin            # about 10 s
scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin --fake-feed # about 25 s
scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin --slow      # about 12 s
W11C_THEME=dark scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin --tiles  # about 50 s
W11C_SETTINGS='{"clipsync_linked": false}' scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin --optional  # about 110 s
```

**Results as they come.** Every check is appended to `out/<run>-results.jsonl` the moment it is
made, `out/<run>-summary.md` is rewritten after it, and each finished case adds a
`{"case_done": ...}` line (`<run>` is the mode, `tiles-dark`/`tiles-light` for `--tiles`, or
`W11C_RUN`). Watch a run with `watch -n2 cat scripts/clipsync-live/out/tiles-dark-summary.md`.
`--resume` keeps that file and skips the cases it says are done (`--tiles` and `--optional` are
made of cases that do not depend on each other); without it the file starts empty.

`--lab PATH` names the clipsync checkout (default `../clipsync-lab`; only read: Python runs
with `PYTHONDONTWRITEBYTECODE=1`). Needs `Xvfb`, `xclip`, `xdotool`, ImageMagick `import`,
`bwrap`, `dbus-daemon` and Python 3 with Pillow. Results, logs, the raw feed
(`live-feed.jsonl`) and screenshots go to `scripts/clipsync-live/out/` (git-ignored); the
sandbox folder is removed afterwards unless `--keep`.

## What runs

| Part | In the test |
|---|---|
| clipsync | a relay and two daemons, "Test laptop" and "Test phone", on 127.0.0.1 with free ports; group `w11c-live-test` with a random token and key; discovery off; their own state folders and control sockets in the sandbox |
| Clipboards | one Xvfb display per daemon (`clipboard_backend = "xclip"`) |
| Win11Clip | on the laptop's display, inside `bwrap` with a minimal `/dev` (no `/dev/uinput`, so it cannot type into your desktop) and an empty `/run/user/<uid>` (your clipsync socket, Wayland and session bus are not visible); private D-Bus; its own HOME |
| `clipsync` command | a wrapper in the sandbox running the lab's `clipsync.cli` |

Your clipboard, running clipsync, real group (family-a), history and settings are never
reached.

## Checks (live mode, 30)

1. the test group is up (both daemons connected, the phone online); Win11Clip follows the feed;
2. a text copied on the phone reaches the history, credited to Test phone;
3. an image from the phone, credited too, and the app log names the device;
4. a local copy has no device and still syncs to the phone;
5. a second phone text is credited, and the local copy is still not;
6. the popup opens (second instance over the private bus); Down, then Ctrl+Enter on the local
   item puts it on the phone, clipsync logs `send requested: sent`, the app logs `Ok("sent")`
   and shows "Sent to Test phone" (Send flow B), the history has no duplicate and the item kept
   its place (B53);
7. picker pastes (Win11Clip B44): a copy made right after Send to devices still reaches the
   phone (B45); one pick each from the symbols, kaomoji and emoji tabs is pasted, with an
   `ignore-next` for each write; the phone's clipboard, sampled every 50 ms, never shows a
   pick; the laptop's feed has no outgoing clip; the laptop's clipboard holds the copy from
   before the picks again and the app logged the put-back; the history is unchanged; a copy
   made right after (inside clipsync's 3 s window) still syncs;
8. stopping clipsync is noticed, Win11Clip keeps running, and a restarted clipsync is found
   again.

`--slow-cli MS` makes the sandbox's `clipsync` command wait MS ms before it starts, as Python
does on a busy laptop: with a build that runs the command (round 2, `9d1ceb74…`) its 150 ms
budget runs out and the notice comes too late. The current build uses the control socket
and passes with it.

## Checks (`--slow`, 11)

A large image from the phone, the case the loading tile is for. Needs a clipsync with the
`incoming` feed (clipsync-lab `feat/incoming-signal`, 2026-12-30) and python-xlib installed:
it is copied into the sandbox for the two daemons' image helper (`image_helper = true` in this
mode), because on plain X11 without the helper clipsync refuses an image over 1 MB (clipsync
B77). The phone copies a 1400×1400 noisy PNG (5.9 MB; `W11C_SIDE` changes the side).

1. the group is up and the laptop's clipsync reports `features.incoming`;
2. Win11Clip follows the feed and the popup opens;
3. the laptop's feed has an `incoming` entry for the image within 1 s of the copy
   (`W11C_TILE_WITHIN`), and Win11Clip logs the loading tile within the same 1 s;
4. the entry goes `sending`, `forwarding`, `writing`, `arrived` under one id;
5. the image reaches the history, credited to Test phone, and takes the tile's place (no tile
   left, none failed).

Screenshots at 0.5, 1.0 and 1.5 s after the copy and after the image landed (`slow-*.png`);
the timings and the feed's entries in `out/slow-feed.json`.

## Checks (`--tiles`, 45 per theme)

A scripted clipsync (`tiles.py`) on a control socket in the sandbox: a snapshot with
`features.incoming` 1, then `incoming` entries as clipsync-lab's feed v1 sends them; when an
entry "arrives" the image is first put on the laptop display's clipboard, as clipsync does, so
Win11Clip's own clipboard watch sees it. It also answers `status` and `ignore-next`, and notices
when Win11Clip closes its subscription. The popup reports its rows (items and tiles in order, each
with its height and top) to the log with `W11C_SHOW_DEBUG=1`, after every change and once a
scroll settles. Twelve text items, the first pinned, are in the history.

| Case | Checks |
|---|---|
| one | the tile shows within 1 s of the entry, in Recent under the pinned item; the phase changes on it (sending, then forwarding, B75); the image reaches the history credited to the tablet with the tile's key, takes the tile's exact place (same top and height), and the row below never moves, not even for a moment (B76) |
| three | three tiles; the second finishes first and lands between the other two tiles; the history ends in the sender's order (3, 2, 1) |
| big | a 2000 × 2000 noisy PNG (about 12 MB): lands in its tile's place |
| failure | `failed` `write_failed`: "Image did not arrive", nothing in the history lost or reordered; its × closes it |
| timeout | `timed_out` fails the tile; a late `forwarding` brings it back; the late image lands in its place |
| two senders | tablet, phone, tablet, interleaved by copy time; the phone's finishes first; the history ends in copy order, each credited right |
| restart | clipsync restarts with a new session mid-transfer: Win11Clip reconnects, the tile says clipsync restarted, the same id comes back and lands in place |
| click | a click on a tile pastes nothing, closes nothing, and the tile stays |
| scrolled | scrolled down: a new tile above keeps the rows on screen in place, and so does the image landing (B78) |
| not saved | the history holds the seeded items plus the images that landed, and no tile |
| link | Settings finds the running clipsync, linked; Unlink is one click, saved in Win11Clip's settings, the feed closes; a tile sent while unlinked does not show, and a paste does not ask clipsync anything; Connect is one click, the feed is back within seconds and the tile still on its way shows again and lands; both programs still run |

Screenshots: `out/tiles-<case>-<theme>.png` (the popup alone), `tiles-settings-*-<theme>.png`.

## Checks (`--optional`, 33 linked, 37 not linked)

Win11Clip without a running clipsync, three cases in turn: **absent** (no socket, no command),
**stopped** (a socket file nobody listens on, a failing `clipsync` command on PATH that notes each
run) and **stopped-clean** (no socket, the command on PATH). In each: Win11Clip starts, two copies
reach the history, the popup opens, Ctrl held over a row shows no send cue, two pastes go on; at
most one clipsync log line (linked, socket file left behind: "not running", once, B73), the
`clipsync` command is never run (B74); Settings says what it found and offers its one step
(linked: Unlink; not linked: Set up clipsync when absent, Check again when stopped); when absent
and not linked, "Set up clipsync…" asks first, Cancel closes the question, and nothing is opened
(a fake opener stands in for the browser). `W11C_SETTINGS` (JSON) sets the link.

## Fake feed

`--fake-feed` instead serves a scripted feed (two devices; a 3 MiB image that never comes) and
takes the screenshots in [../img/clipsync/](../img/clipsync/): sources, image arriving, image
did not arrive.

The pictures kept in the repo:

| Picture | Taken by |
|---|---|
| [sources.png](../img/clipsync/sources.png): items with the device they came from | `--fake-feed` (its two made-up devices; `fake-sources`) |
| [live-after-send.png](../img/clipsync/live-after-send.png): the history after Send to devices ("clipsync: sent") | the live run (`live-popup-after-send`) |
| [image-arriving.png](../img/clipsync/image-arriving.png), [image-did-not-arrive.png](../img/clipsync/image-did-not-arrive.png) | `--fake-feed` (also in [clipsync.md](../clipsync.md)) |
| [live-image-arriving.png](../img/clipsync/live-image-arriving.png): the loading tile 0.5 s after the phone copied a 5.9 MB image; [live-image-landed.png](../img/clipsync/live-image-landed.png): the image in its place | `--slow` (`slow-0.5s`, `slow-after`), 2026-12-30 |

## Results on 2026-12-30 (branch `feat/incoming-signal`)

Against clipsync-lab `feat/incoming-signal`: `--slow` 11/11, live 20/20, fake feed 3/3; the
timed runs are in [the record](../experiments/2026-12-30-incoming-tile.md).

## Results on 2026-12-30 (round 3)

| Build | Live | With `--slow-cli 120` |
|---|---|---|
| round 2 (`9d1ceb74…`, from `ffb0057`) | 23/28: the copy after Send to devices was not synced (B45); the `—` pick reached the phone (B44); the clipboard kept the pick | 25/28: all three `ignore-next` timed out ("not confirmed (TimedOut)"); the clipboard kept the pick |
| round 3 | 28/28, 3 runs in a row (19 to 21 s) | 28/28 |

Details: [2026-12-30-round3.md](../experiments/2026-12-30-round3.md).

## Results on 2026-12-24 (final build `a6124c8a…`)

Live: 20/20 (9 to 10 s per run; 8 runs on the last two builds, one miss caused by the check's
own timing, fixed). Fake feed: 3/3. The record
[2026-12-24-emoji-clipsync.md](../experiments/2026-12-24-emoji-clipsync.md) lists the bugs this
check found.
