Not released yet: what is on `master` after 0.7.6, plus this branch once merged.

## What's new

- **The emoji, symbol and kaomoji pickers stay open after a paste** (Wayland), so you can place several in a row; Esc or a click elsewhere closes them. Settings: "Keep the picker open" (on); off gives the old one-pick-and-close.
- **Works with clipsync**, if you use it (all optional, nothing changes without it):
  - pasting from history is not synced to your devices as a new copy (Settings: "Tell clipsync not to sync pastes");
  - images on their way from other devices show at once as placeholders where each will land, in the order they were copied (several at once, from several devices), with the sender and the phase; each image takes its placeholder's place without moving the rows around it, and one that clipsync gives up says why and can be closed;
  - items that came from another device say which one ("from Pixel");
  - Send to devices: hold Ctrl and click an item (while Ctrl is held, the item under the pointer is outlined), or Ctrl+Enter on the selected one, or "Send to devices" in the item's "…" menu. The item's "…" shows the progress and the popup's bottom edge says where it went ("Sent to Pixel", "Not sent: sending is paused in clipsync"); the list does not move.
  Settings: "Show clipsync activity". See [docs/clipsync.md](../clipsync.md).
- **clipsync is optional, and linked in Settings.** Settings → Personalization → clipsync finds a running clipsync and links in one click (Connect), starts an installed one (Start and connect), or, when it is not installed, says in one line what it adds and opens its setup guide after you confirm. Unlink is one click; both apps keep running. Not linked, Win11Clip has no contact with clipsync at all. A settings file from an earlier version counts as linked, so an existing setup keeps working.

- **Item buttons moved into a "…" menu.** Hovering an item shows a small "…" in its corner (Windows 11 style) instead of a row of buttons. "…" or a right-click (or Shift+F10) opens Pin, Send to devices and Delete. The "…" keeps a small column of its own on every item, so the text always ends before it.

- **The popup is 360 × 400**, the size of Windows 11's Win+V panel (it was 360 × 480).
- **Image items show the picture across the whole item**, without the generic image icon, with its size ("555 × 669") next to the time. Small and pixel-art pictures are scaled up sharply; pictures that do not fill the frame get a blurred copy behind them. The list draws small thumbnails, made once when an image is copied (old images get one the first time the new version starts), instead of the full picture.
- **The scrollbar is a thin overlay** that grows when the pointer is on it, as in Windows 11, and never covers the items.

- **Pictures are files now, not text inside the history.** The history takes far less memory, and large screenshots no longer make the app grow until the system kills it (Win11Clip B59).

## What was fixed

- With clipsync stopped, every paste logged a clipsync line (Win11Clip B73), and with clipsync installed but stopped every paste first ran the `clipsync` command, about 70 ms (B74). Neither happens now.
- A scrolled history jumped back to the top whenever a new item arrived (Win11Clip B78): the list was briefly replaced by a loading spinner. It now keeps its place.

- Rich text kept its formatting in the history but pasted as plain text (Win11Clip B22). It now pastes formatted where the target takes it. Settings: "Keep formatting when pasting" (on).
- Switches in Settings next to a long description were squashed, with the knob outside the track (Win11Clip B64).
- A picture over about 16 MB as PNG never reached the clipboard, and nothing said so (Win11Clip B23). It now pastes.
- A picture of a few MB copied with `xclip` (many screenshot scripts use it) did not enter the history, and could not be pasted anywhere until something else was copied (Win11Clip B60).
- A paste that failed did nothing and said nothing. The popup now says why ("Not pasted: …") (Win11Clip B61).
- The history file was rewritten in place, and a damaged one was replaced by an empty history at the next copy. It is now written atomically, and a file that cannot be read is renamed and kept (Win11Clip B62).
- Each press of Super+V read the whole history file in a short-lived second process (Win11Clip B63).

- Emojis, symbols and kaomoji you placed with the pickers were sent to your other devices by clipsync and stayed on your clipboard (Win11Clip B44). They are no longer synced, and the clipboard holds what it held before.
- After Send to devices, your next copy within 3 seconds was not synced (B45).
- Send to devices moved the item to the top of the list while the popup stayed open, so the items under the pointer changed (B53), and its "Sending…" line made the item taller for a moment, so the items below jumped. Neither happens now.
- Clicking emojis quickly made them appear late, all at the end (B46), and could lose one (B48). Each now lands as you click it, also at five clicks a second.
- Dragging the scrollbar did nothing: a press that close to the popup's edge started resizing it (B50).
- Picks from a kept-open picker closed it while a window whose title has an apostrophe was open, such as a game (B51).

- Clicking emojis quickly closed the picker after a few (Win11Clip B34). Fast picks are now queued and pasted in order, several at once when they come faster than the paste, and the picker never closes on its own while "Keep the picker open" is on; if a paste cannot reach the other window, the text stays on the clipboard and the picker says so.
- Super+V showed the previously used tab for a moment before the asked-for one (GitHub issue 5, Win11Clip B36). The popup now stays invisible until it has drawn the right tab, also on the first Super+V after logging in (B41).
- Item text ran under the "…" button and the scrollbar on items that were not hovered, long single words too (B37).
- The "…" and right-click menu could be cut off at the bottom of the popup (B40). It now opens above the item when there is no room below, moves left or right as needed, and stays whole inside the popup.
- The scrollbar grew over the items when hovered or dragged (B38). It now has its own thin lane at the right edge; in the dark theme its thumb was nearly invisible (B39) and is now visible.
- The installer's "Log out now" could kill every program you had running if the normal log-out failed (B35). It now ends only the desktop session, or tells you to log out yourself.
- Picking an emoji closed the popup on desktops with a window that has no name, such as UScreen's virtual display helper (Win11Clip B32). The same thing broke click-away closing and remembering the window to paste into.

- Shift+Click and Shift+Enter paste into terminals again, also from the emoji, symbol and kaomoji pickers.
- Opening the popup with Super+V remembers the window to paste into (it did not, so some pastes went nowhere).
- Super+V while a picker is open switches to the clipboard and Enter pastes the first item.
- Clicking another window closes the popup also after the pointer was over the popup.
- The installer and `make install` stop a running Win11Clip by its exact program name. Before, waiting for an old AppImage to quit could match any program whose command line merely mentioned the name (an editor with a Win11Clip file open, a terminal), and wait out its timeout.

## Known issues and upgrading

- On the first start the pictures move from `history.json` to `~/.local/share/win11clip/images/`. The old file is kept as `history.json.before-images` for 30 days. To go back to an older version, stop Win11Clip and copy that file over `history.json` first: an older version shows the moved pictures as empty.

- Placeholders for incoming images need a clipsync with the `incoming` status feed (clipsync-lab PR #15, not released yet). With an older clipsync the item simply appears when it lands (with its device).
- "Close on Background Typing" is gone from Settings: it never did anything (Win11Clip B29). Settings files that still have it load as before.
