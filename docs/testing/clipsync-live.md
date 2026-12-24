# clipsync live check

`scripts/clipsync-live/` checks Win11Clip's clipsync integration ([../clipsync.md](../clipsync.md))
against a **real clipsync**, run as a throwaway group on this computer only. Use it after any
change to `clipsync_feed.rs`, `clipsync_notify.rs`, the clipboard watcher or Send to devices.

```bash
npm run build && (cd src-tauri && cargo build --release)
scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin            # about 10 s
scripts/clipsync-live/run.sh --binary src-tauri/target/release/win11clip-bin --fake-feed # about 25 s
```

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

## Checks (live mode, 20)

1. the test group is up (both daemons connected, the phone online); Win11Clip follows the feed;
2. a text copied on the phone reaches the history, credited to Test phone;
3. an image from the phone, credited too, and the app log names the device;
4. a local copy has no device and still syncs to the phone;
5. a second phone text is credited, and the local copy is still not;
6. the popup opens (second instance over the private bus); Down, then Ctrl+Enter on the local
   item puts it on the phone, clipsync logs `send requested: sent`, the app logs `Ok("sent")`,
   and the history has no duplicate;
7. stopping clipsync is noticed, Win11Clip keeps running, and a restarted clipsync is found
   again.

`--fake-feed` instead serves a scripted feed (two devices; a 3 MiB image that never comes) and
takes the screenshots in [../img/clipsync/](../img/clipsync/): sources, image arriving, image
did not arrive.

The pictures kept in the repo:

| Picture | Taken by |
|---|---|
| [sources.png](../img/clipsync/sources.png): items with the device they came from | `--fake-feed` (its two made-up devices; `fake-sources`) |
| [live-after-send.png](../img/clipsync/live-after-send.png): the history after Send to devices ("clipsync: sent") | the live run (`live-popup-after-send`) |
| [image-arriving.png](../img/clipsync/image-arriving.png), [image-did-not-arrive.png](../img/clipsync/image-did-not-arrive.png) | `--fake-feed` (also in [clipsync.md](../clipsync.md)) |

## Results on 2026-12-24 (final build `a6124c8a…`)

Live: 20/20 (9 to 10 s per run; 8 runs on the last two builds, one miss caused by the check's
own timing, fixed). Fake feed: 3/3. The record
[2026-12-24-emoji-clipsync.md](../experiments/2026-12-24-emoji-clipsync.md) lists the bugs this
check found.
