# Win11Clip and clipsync

[clipsync](https://github.com/harshp2008/clipsync-lab) syncs the clipboard between devices. It
is a separate program; Win11Clip works the same without it. When clipsync runs on the same
computer, Win11Clip uses it in two ways, each with its own setting.

| Setting | Default | What it does | Off means |
|---|---|---|---|
| Tell clipsync not to sync pastes | on | `clipsync ignore-next` before each paste from history (`clipsync_notify.rs`, record [2026-12-05-clipsync-ignore-next](experiments/2026-12-05-clipsync-ignore-next.md)) | a paste of an older item is sent to your devices as a new copy |
| Show clipsync activity | on | follows clipsync's status feed: image placeholders, the device each item came from, Send to devices (`clipsync_feed.rs`, record [2026-12-24-emoji-clipsync](experiments/2026-12-24-emoji-clipsync.md)) | no connection to clipsync's feed at all; nothing below shows |

## What you see

![An image arriving](img/clipsync/image-arriving.png)
![Image did not arrive](img/clipsync/image-did-not-arrive.png)

- **Image arriving.** A dashed tile at the top of the history, with the sending device, its
  colour and the size clipsync reported. The real item takes its place when the image reaches
  the clipboard.
- **Image did not arrive.** After 15 s plus 2 s per MiB (at most 60 s) the tile says so; it
  stays 60 s or until closed with its ×. An image that still lands replaces it.
- **"from Pixel".** Under the time of an item that came from another device, with the device's
  clipsync colour (purple, teal, coral, pink, crimson, brown). Stored in the history with the
  item (`source`), so it survives a restart. Local copies have none.
- **Send to devices.** <kbd>Ctrl</kbd>+click an item, or select it (arrow keys) and press
  <kbd>Ctrl</kbd>+<kbd>Enter</kbd>, or choose "Send to devices" in the item's "…" menu (or its
  right-click menu). All three only while clipsync runs; without it the menu has Pin and Delete
  only and Ctrl+click pastes like a plain click. Win11Clip puts the item on the
  clipboard (after `ignore-next`, so that write is not also synced as a copy) and asks clipsync
  to `send` it. clipsync's answer ("sent", "paused: nothing is sent", ...) shows under the item
  for a moment. The item moves to the top, as after a paste; nothing is pasted.

## How it works

Win11Clip connects to clipsync's control socket (`$CLIPSYNC_CONTROL_SOCKET`, else
`$XDG_RUNTIME_DIR/clipsync/control.sock`), sends `subscribe` and reads the JSON lines that
follow: a `snapshot` (devices, names, colours), then `roster`, `flow`, `hub`, `rules` events
([status-protocol.md](https://github.com/harshp2008/clipsync-lab/blob/main/docs/design/status-protocol.md)
in clipsync-lab, part 5). Send to devices uses the same socket (`ignore-next`, then `send`).
Without the socket, with an old clipsync that does not know `subscribe`, or when clipsync
stops, the feature is simply off; Win11Clip tries again after 2, 5, 10, then every 30 s.

The feed carries no clip content and no hashes, so an incoming clip is matched to a history
item by kind (text or image) and time:

| Event | Means | Win11Clip does |
|---|---|---|
| `flow` `dir: in` without `clip` | a device that does not confirm delivery: sent at delivery, before the clip lands | image: placeholder; then the next new item of that kind gets the device |
| `flow` `dir: in` with `clip` | a device that confirms (every current clipsync daemon): sent only **after** the clip landed | no placeholder; credits the newest history item of that kind from the last 5 s, or the next one within 5 s |
| `flow` `dir: out` | a copy made here went out | marks that history item as local: never credited to a device |
| `incoming` (clipsync with feature `incoming` 1) | one clip on its way, by its `id`: `sending` (the sender is uploading), `forwarding` (the hub passes it on), `writing`, `arrived`, or `failed` / `timed_out` | image: a placeholder from the first entry; it follows clipsync's state and timers (not Win11Clip's own); at `arrived` the next new image takes its place; `arrived` with `written: false` (already on the clipboard) just removes it; `failed` / `timed_out` show "Image did not arrive", and a late entry for it brings it back |
| `incoming` with `from` as a plain id (the older proposed shape) | an image announced before it is sent | placeholder; its later `flow in` is not taken for a second image |

The `incoming` event is clipsync-lab's
[incoming-status-feed.md](https://github.com/harshp2008/clipsync-lab/blob/feat/incoming-signal/docs/design/incoming-status-feed.md)
(branch `feat/incoming-signal`, 2026-12-30; not on clipsync-lab `main` yet). Tiles sort by the
sender's order, so images copied together stay in order even when they finish out of order. On
(re)connect the snapshot's `incoming` list gives the tiles still on their way; a new clipsync
`session` (clipsync restarted) turns the ones it no longer lists into "did not arrive". While
the feed is gone, tiles stay for 5 s, then fail. Until clipsync has the image only its size on
the wire is known, so the tile shows about 9/16 of that (base64 and encryption), then the real
size from `writing`.

**Limit, needs clipsync:** with a clipsync without the `incoming` feature (before
`feat/incoming-signal`), a confirming device only hears `flow in` after the image landed, so
**no placeholder shows** for its images; the item simply appears with its device.

**Limit, by design:** a clip from another device that lands within a second of a local copy of
the same kind can, rarely, be credited to the wrong item. Win11Clip errs towards no credit.

## Privacy

Win11Clip only reads the feed and logs device ids (`[clipsync] new Text item came from ...`),
never content. Send to devices sends only the item you chose.

## Testing

- Unit tests: `src-tauri/src/clipsync_feed.rs` (feed model, 28 tests, 7 of them for
  clipsync's `incoming` entries),
  `src-tauri/tests/clipsync_feed.rs` (socket reader against a fake socket),
  `src-tauri/tests/clipsync_notify.rs` (ignore-next and send-again).
- Live check against a throwaway clipsync group:
  [testing/clipsync-live.md](testing/clipsync-live.md).
