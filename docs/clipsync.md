# Win11Clip and clipsync

[clipsync](https://github.com/harshp2008/clipsync-lab) syncs the clipboard between devices. It
is a separate program; Win11Clip works the same without it. When clipsync runs on the same
computer, Win11Clip uses it in two ways, each with its own setting.

| Setting | Default | What it does | Off means |
|---|---|---|---|
| Tell clipsync not to sync pastes | on | `ignore-next` before each paste, over clipsync's control socket (the `clipsync` command when there is no socket or one is configured); `clipsync_notify.rs`, records [2026-12-05-clipsync-ignore-next](experiments/2026-12-05-clipsync-ignore-next.md) and [2026-12-30-round3](experiments/2026-12-30-round3.md) | a paste of an older item, an emoji, symbol or kaomoji is sent to your devices as a new copy |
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
- **Send to devices: hold Ctrl** (Send flow B, [design/send-flow-2026-12.md](design/send-flow-2026-12.md)).
  While <kbd>Ctrl</kbd> is held, the item under the pointer (or the selected one) is outlined
  and tinted in the accent colour and its "…" shows a send icon; a click sends it instead of
  pasting, and letting go of Ctrl goes back to paste. <kbd>Ctrl</kbd>+<kbd>Enter</kbd> sends the
  selected item, and "Send to devices" stays in the item's "…" and right-click menu. All of it
  only while clipsync runs: without it (not installed, stopped, or quit while the popup is
  open) holding Ctrl shows nothing, the menu has Pin and Delete only, and Ctrl+click pastes
  like a plain click. The footer says "Hold Ctrl to send to devices" only while clipsync runs.

  Win11Clip checks that clipsync answers (`status`), puts the item on the clipboard and asks
  clipsync to `send` it. It does not run `ignore-next` first (Win11Clip B45): clipsync's `send`
  reads the clipboard itself, so the notice was never used up and your next copy within 3 s was
  not synced. The item's "…" shows a spinner, then a check, a clock (clipsync is not connected:
  it goes out after reconnecting) or a red "!"; the words go to the popup's bottom notice, over
  the list: "Sent to Pixel and Tablet" (devices online and allowed by clipsync's send rules),
  "Sent. No other device is online right now", "Not sent: sending is paused in clipsync", and
  so on (`send_outcome.rs` maps every clipsync answer). No row changes height, and the item
  stays where it is in the list (Win11Clip B53: it used to move to the top while the popup
  stayed open); nothing is pasted.

## Emoji, symbol and kaomoji picks

A pick is pasted through the clipboard (Win11Clip writes it and sends Ctrl+V), but it is not a
copy, so (Win11Clip B44, [record](experiments/2026-12-30-round3.md)):

- clipsync is told first, over its control socket, and the pick is written only after clipsync
  answers "armed". Before, Win11Clip ran the `clipsync` command (a Python program, about 70 ms
  to start) with a 150 ms limit; on a busy laptop the paste went on first, and clipsync, armed
  too late, sent the pick to your devices.
- About a second after the last pick of a burst, the clipboard gets back what it held before
  (text with its formatting, an image, or copied files), again with clipsync told first. If you
  copied something new in the meantime, that stays. If a pick could not be pasted ("It is on the
  clipboard"), the pick stays.
- Neither the pick nor the put-back item is added to the history. Picks no longer replace the
  PRIMARY selection (middle-click paste) either.

## How it works

Win11Clip connects to clipsync's control socket (`$CLIPSYNC_CONTROL_SOCKET`, else
`$XDG_RUNTIME_DIR/clipsync/control.sock`), sends `subscribe` and reads the JSON lines that
follow: a `snapshot` (devices, names, colours), then `roster`, `flow`, `hub`, `rules` events
([status-protocol.md](https://github.com/harshp2008/clipsync-lab/blob/main/docs/design/status-protocol.md)
in clipsync-lab, part 5). Send to devices uses the same socket (`status`, then `send`).
The "this is a paste" notice uses the same socket (`ignore-next`, answered once armed).
Without the socket, with an old clipsync that does not know `subscribe`, or when clipsync
stops, the feature is simply off; Win11Clip tries again after 2, 5, 10, then every 30 s.

The feed carries no clip content and no hashes, so an incoming clip is matched to a history
item by kind (text or image) and time:

| Event | Means | Win11Clip does |
|---|---|---|
| `flow` `dir: in` without `clip` | a device that does not confirm delivery: sent at delivery, before the clip lands | image: placeholder; then the next new item of that kind gets the device |
| `flow` `dir: in` with `clip` | a device that confirms (every current clipsync daemon): sent only **after** the clip landed | no placeholder; credits the newest history item of that kind from the last 5 s, or the next one within 5 s |
| `flow` `dir: out` | a copy made here went out | marks that history item as local: never credited to a device |
| `incoming` (proposed, not in clipsync yet) | an image is announced before it is sent | placeholder; its later `flow in` is not taken for a second image |

**Limit, needs clipsync:** because a confirming device only hears `flow in` after the image
landed, **placeholders do not show for images to current clipsync daemons yet.** clipsync
already announces big images (≥ 256 KB) to the receiver before sending them, for its own
"Syncing image..." notice (`clipsync/notices.py`), but not on the status feed. Putting that
announce on the feed as
`{"event":"incoming","v":1,"from":"<device id>","mime":"image/png","bytes":<n>}` (no hash, no
content) is all Win11Clip needs; it already reads that event. That is a change in clipsync,
not made here.

**Limit, by design:** a clip from another device that lands within a second of a local copy of
the same kind can, rarely, be credited to the wrong item. Win11Clip errs towards no credit.

## Privacy

Win11Clip only reads the feed and logs device ids (`[clipsync] new Text item came from ...`),
never content. Send to devices sends only the item you chose.

## Testing

- Unit tests: `src-tauri/src/clipsync_feed.rs` (feed model, 21 tests),
  `src-tauri/tests/clipsync_feed.rs` (socket reader against a fake socket),
  `src-tauri/tests/clipsync_notify.rs` (ignore-next and send-again).
- Live check against a throwaway clipsync group:
  [testing/clipsync-live.md](testing/clipsync-live.md).
