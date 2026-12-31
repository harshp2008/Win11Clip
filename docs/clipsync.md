# Win11Clip and clipsync

[clipsync](https://github.com/harshp2008/clipsync-lab) syncs the clipboard between devices. It
is a separate program and **optional**: Win11Clip installs, starts and works the same without it
(no package dependency, no start-up check, no log lines, no clipsync controls). You link the two
in Settings when you want them together, and unlink in one click; both keep running either way.

While linked and clipsync runs on the same computer, Win11Clip uses it in two ways, each with its
own switch (shown in Settings only while linked):

| Setting | Default | What it does | Off means |
|---|---|---|---|
| Tell clipsync not to sync pastes | on | `ignore-next` before each paste, over clipsync's control socket (the `clipsync` command only when one is configured by hand); `clipsync_notify.rs`, records [2026-12-05-clipsync-ignore-next](experiments/2026-12-05-clipsync-ignore-next.md) and [2026-12-30-round3](experiments/2026-12-30-round3.md) | a paste of an older item, an emoji, symbol or kaomoji is sent to your devices as a new copy |
| Show clipsync activity | on | follows clipsync's status feed: placeholders for incoming images, the device each item came from, Send to devices (`clipsync_feed.rs`, records [2026-12-24-emoji-clipsync](experiments/2026-12-24-emoji-clipsync.md), [2026-12-31-incoming-tiles](experiments/2026-12-31-incoming-tiles.md)) | no connection to clipsync's feed at all; nothing below shows |

## Linking to clipsync (Settings)

Settings → Personalization has one **clipsync** line. It looks for clipsync when Settings opens,
gets focus, and every 5 s while it is shown (`clipsync_link.rs`: the control socket's `status`,
else clipsync's user service or command), and offers one step:

| clipsync on this computer | Not linked | Linked |
|---|---|---|
| running | "clipsync is running on this computer." **Connect** | "Connected. 2 other devices, 1 online." **Unlink** |
| installed, stopped | "clipsync is installed but not running." **Start and connect** (its user service) or **Check again** | "Linked, but clipsync is not running." **Start clipsync** / **Unlink** |
| not installed | "clipsync syncs your clipboard with your phone and other computers. Win11Clip works without it." **Set up clipsync…** | "Linked, but clipsync is not installed here." **Unlink** |

- **Connect** and **Unlink** change only Win11Clip's own setting (`clipsync_linked` in
  `~/.config/win11clip/user_settings.json`). Linking starts following the feed within a few
  seconds; unlinking closes it at once. Not linked means no contact with clipsync at all: no
  feed, no `ignore-next`, no Send to devices, no placeholders.
- **Set up clipsync…** asks first, in place: "Open clipsync's setup guide in your browser? It
  installs clipsync with one command and pairs this computer with your devices. Win11Clip itself
  installs nothing." Only **Open the guide** opens clipsync's README; Win11Clip never runs an
  installer (clipsync's `scripts/install.sh` needs a checkout, `sudo apt` and a join code typed in
  a terminal).
- A new settings file starts not linked. A settings file from before the link (no
  `clipsync_linked` key) counts as linked when either clipsync switch is on, as both were by
  default, so an existing setup keeps working after the update.

![Settings, clipsync running, not linked](img/incoming-tiles/settings-unlinked-dark.png)
![Settings, clipsync not installed: Set up asks first](img/incoming-tiles/settings-setup-asks-dark.png)

## What you see

![An image arriving from the tablet](img/incoming-tiles/one-sending-dark.png)
![Two senders, in the order they copied](img/incoming-tiles/two-senders-light.png)
![Image did not arrive](img/incoming-tiles/failed-light.png)

- **Image arriving.** As soon as clipsync's feed reports an image on its way, a dashed tile
  appears **where the image will land**: in Recent (under Pinned), in the sender's order, so
  several images copied together show as several tiles in the order they were copied, also from
  two devices at once (ordered by when each was copied). The tile has the height of an image row
  and says the phase in words ("Test tablet is sending it", "On its way", "Almost here"; the feed
  has no byte progress yet), the size, and the sending device in its clipsync colour. When the
  image reaches the clipboard it takes the tile's place: same top, same height, and the rows
  around it do not move (Win11Clip B76). While the list is scrolled down, the rows on screen keep
  their place when a tile appears above them or an image lands (B78).
- **Image did not arrive.** clipsync's `failed` or `timed_out` turns the tile into "Image did not
  arrive" with the reason in plain words ("It could not be put on the clipboard.", "It took too
  long. Copy it again on Pixel.", "clipsync restarted. It may still come.") and a × to close it.
  Nothing else in the list is lost or moves. If the image still comes (a late frame, a restarted
  clipsync that resends it), the same tile comes back and the image lands in its place. With an
  older feed without clipsync's timers, Win11Clip fails a tile after 15 s plus 2 s per MiB (at
  most 60 s).
- **A tile is not an item.** A click on it, or Enter, does nothing: there is nothing to paste
  yet, and pasting the previous clipboard instead would paste the wrong thing. It is not in the
  keyboard order (the arrow keys skip it) and not in the "…" menu. Only its × does something.
  Tiles are never saved to the history: after a restart only the images that arrived are there,
  and tiles still on their way come back from clipsync's snapshot.
- **No clipsync, nothing shows.** Not linked, not installed, stopped, or the feed gone: no tiles.
  If clipsync restarts while an image is on its way, the tile says so, and comes back when the
  restarted clipsync lists the clip again.
- **"from Pixel".** Under the time of an item that came from another device, with the device's
  clipsync colour (purple, teal, coral, pink, crimson, brown). Stored in the history with the
  item (`source`), so it survives a restart. Local copies have none.
- **Send to devices: hold Ctrl** (Send flow B, [design/send-flow-2026-12.md](design/send-flow-2026-12.md)).
  While <kbd>Ctrl</kbd> is held, the item under the pointer (or the selected one) is outlined
  and tinted in the accent colour and its "…" shows a send icon; a click sends it instead of
  pasting, and letting go of Ctrl goes back to paste. <kbd>Ctrl</kbd>+<kbd>Enter</kbd> sends the
  selected item, and "Send to devices" stays in the item's "…" and right-click menu. All of it
  only while linked and clipsync runs: without it (not linked, not installed, stopped, or quit
  while the popup is open) holding Ctrl shows nothing, the menu has Pin and Delete only, and Ctrl+click pastes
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
| `incoming` (clipsync with feature `incoming` 1) | one clip on its way, by its `id`: `sending` (the sender is uploading), `forwarding` (the hub passes it on), `writing`, `arrived`, or `failed` / `timed_out` | image: a placeholder from the first entry; it follows clipsync's state and timers (not Win11Clip's own); at `arrived` the next new image takes its place; `arrived` with `written: false` (already on the clipboard) just removes it; `failed` / `timed_out` show "Image did not arrive", and a late entry for it brings it back |
| `incoming` with `from` as a plain id (the older proposed shape) | an image announced before it is sent | placeholder; its later `flow in` is not taken for a second image |

The `incoming` event is clipsync-lab's
[incoming-status-feed.md](https://github.com/harshp2008/clipsync-lab/blob/clipsync-incoming-status/docs/design/incoming-status-feed.md)
(v1, clipsync-lab PR #15, branch `clipsync-incoming-status`; not on clipsync-lab `main` yet).

**Where a tile goes** (`tile_order.rs`, `src/utils/tileOrder.ts`): each tile has a key, the
sender's `order` (its copy time and counter) and the time it opened here. Between two clips that
came through tiles, "older" is the sender's order; between anything else, this laptop's clock.
The popup puts each tile among the unpinned items by that rule, and the backend inserts the
arriving image at the same place and stores the tile's key with it (`slot`), so tiles opened
after a restart still sort against it. An image inserted below newer items gets a time between
its neighbours', so unpinning, which sorts by time, keeps the order.

**When it lands:** the backend tells the windows the tile is gone only after the image is in
the history, and the popup keeps a tile whose image just landed (up to 2 s) until an item holds
its key, so nothing moves up and back (B76). On (re)connect the snapshot's `incoming` list gives
the tiles still on their way; a new clipsync `session` (clipsync restarted) turns the ones it no
longer lists into "did not arrive" (`clipsync_restarted`), and a later entry with the same id
brings it back. While the feed is gone, tiles stay for 5 s, then fail. Until clipsync has the
image only its size on the wire is known, so the tile shows about 9/16 of that (base64 and
encryption), then the real size from `writing`.

**Limit, needs clipsync:** with a clipsync without the `incoming` feature (before
clipsync-lab PR #15), a confirming device only hears `flow in` after the image landed, so
**no placeholder shows** for its images; the item simply appears with its device.

**Limit, by design:** a clip from another device that lands within a second of a local copy of
the same kind can, rarely, be credited to the wrong item. Win11Clip errs towards no credit.

## Privacy

Win11Clip only reads the feed and logs device ids (`[clipsync] new Text item came from ...`),
never content. Send to devices sends only the item you chose.

## Testing

- Unit tests: `src-tauri/src/clipsync_feed.rs` (feed model, 36 tests, 14 of them for
  clipsync's `incoming` entries), `src-tauri/src/tile_order.rs` (where an arriving image goes),
  `src-tauri/src/clipsync_link.rs` (detection, link), `src-tauri/tests/clipsync_feed.rs` (socket
  reader against a fake socket), `src-tauri/tests/clipsync_notify.rs` (ignore-next and
  send-again); `scripts/unit/tile-order.test.mjs`, `tile-text.test.mjs`,
  `clipsync-link.test.mjs`.
- Live checks, in a sandbox on a virtual display: [testing/clipsync-live.md](testing/clipsync-live.md)
  (`--tiles`: every tile case against a scripted feed, in both themes, with unlink and relink in
  Settings; `--optional`: no clipsync; the default and `--slow`: real clipsync daemons).
- The whole suite in every clipsync state (absent, stopped, linked, unlinked):
  `scripts/test-suite.sh`, see [testing/suite.md](testing/suite.md).
