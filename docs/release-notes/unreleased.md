Not released yet: what is on `master` after 0.7.6, plus this branch once merged.

## What's new

- **The emoji, symbol and kaomoji pickers stay open after a paste** (Wayland), so you can place several in a row; Esc or a click elsewhere closes them. Settings: "Keep the picker open" (on); off gives the old one-pick-and-close.
- **Works with clipsync**, if you use it (all optional, nothing changes without it):
  - pasting from history is not synced to your devices as a new copy (Settings: "Tell clipsync not to sync pastes");
  - an image arriving from another device holds its place in the list, and says so when it does not arrive;
  - items that came from another device say which one ("from Pixel");
  - Send to devices: Ctrl+click an item, or Ctrl+Enter on the selected one, or "Send to devices" in the item's "…" menu.
  Settings: "Show clipsync activity". See [docs/clipsync.md](../clipsync.md).

- **Item buttons moved into a "…" menu.** Hovering an item shows a small "…" over its corner (Windows 11 style) instead of a row of buttons that every item kept room for, so item text now uses the whole width. "…" or a right-click opens Pin, Send to devices and Delete.

## What was fixed

- Picking an emoji closed the popup on desktops with a window that has no name, such as UScreen's virtual display helper (Win11Clip B32). The same thing broke click-away closing and remembering the window to paste into.

- Shift+Click and Shift+Enter paste into terminals again, also from the emoji, symbol and kaomoji pickers.
- Opening the popup with Super+V remembers the window to paste into (it did not, so some pastes went nowhere).
- Super+V while a picker is open switches to the clipboard and Enter pastes the first item.
- Clicking another window closes the popup also after the pointer was over the popup.
- The installer and `make install` stop a running Win11Clip by its exact program name. Before, waiting for an old AppImage to quit could match any program whose command line merely mentioned the name (an editor with a Win11Clip file open, a terminal), and wait out its timeout.

## Known issues and upgrading

- Placeholders for incoming images need a clipsync that puts its image announce on the status feed; current clipsync does not yet, so for now the item simply appears when it lands (with its device).
- "Close on Background Typing" is gone from Settings: it never did anything (Win11Clip B29). Settings files that still have it load as before.
