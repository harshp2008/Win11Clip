Not released yet: what is on `master` after 0.7.6, plus this branch once merged.

## What's new

- **The emoji, symbol and kaomoji pickers stay open after a paste** (Wayland), so you can place several in a row; Esc or a click elsewhere closes them. Settings: "Keep the picker open" (on); off gives the old one-pick-and-close.
- **Works with clipsync**, if you use it (all optional, nothing changes without it):
  - pasting from history is not synced to your devices as a new copy (Settings: "Tell clipsync not to sync pastes");
  - an image arriving from another device holds its place in the list, and says so when it does not arrive;
  - items that came from another device say which one ("from Pixel");
  - Send to devices: the paper-plane button on an item, or Ctrl+Enter.
  Settings: "Show clipsync activity". See [docs/clipsync.md](../clipsync.md).

## What was fixed

- Shift+Click and Shift+Enter paste into terminals again, also from the emoji, symbol and kaomoji pickers.
- Opening the popup with Super+V remembers the window to paste into (it did not, so some pastes went nowhere).
- Super+V while a picker is open switches to the clipboard and Enter pastes the first item.
- Clicking another window closes the popup also after the pointer was over the popup.

## Known issues and upgrading

- Placeholders for incoming images need a clipsync that puts its image announce on the status feed; current clipsync does not yet, so for now the item simply appears when it lands (with its device).
- "Close on Background Typing" is gone from Settings: it never did anything (Win11Clip B29). Settings files that still have it load as before.
