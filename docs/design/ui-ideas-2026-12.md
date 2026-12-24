# UI ideas, December 2026

Ideas for the popup that keep its current look (Windows 11 style, dark and light themes, the
same cards, chips and hover buttons). Screenshots marked **now** are the 2026-12-24 build;
**mock** pictures are drawings over those screenshots (`docs/design/mocks/make_mocks.py`), not
the app. Rule used: build only what is clearly better and small; the rest stays a proposal
here for Harsh to pick from.

## Built in this round

| What | Why it is clearly better | Where |
|---|---|---|
| The pickers stay open after a paste, and their footer says so ("Click to paste • window stays open") | the footer already promised it since September; now it is true, and it says plain "Click to paste" when the setting is off | `EmojiPicker.tsx`, `SymbolPicker.tsx`, `KaomojiPicker.tsx`, setting "Keep the picker open" |
| Image placeholder tile, "from <device>" tag, Send to devices | part of the clipsync work: reuses the card, the dashed border is the only new element; the tag sits on the existing time line, so no row gets taller | [../clipsync.md](../clipsync.md) |
| Item buttons in a hover "…" menu; Ctrl+click sends (2026-12-24, Harsh's design after trying the build: "this send button takes space") | every row used to keep a column free for its hover buttons, so text wrapped at about two thirds of the popup; now the "…" is laid over the corner and the text has the full width | `HistoryItem/index.tsx`, `HistoryItem/_ItemMenu.tsx`; pictures below |

| before (dark) | after (dark) | after: the menu (dark) |
|---|---|---|
| ![](../img/rowhover/rowhover-dark-before.png) | ![](../img/rowhover/rowhover-dark-after.png) | ![](../img/rowhover/menu-dark-after.png) |
| **before (light)** | **after (light)** | **after: the menu (light)** |
| ![](../img/rowhover/rowhover-light-before.png) | ![](../img/rowhover/rowhover-light-after.png) | ![](../img/rowhover/menu-light-after.png) |

Taken in the nested shell with `scripts/gui-test/shots.py` (a fake clipsync, so Send to devices
is offered), the pointer over the first item.

| now: emoji picker, stays open | now: clipboard with sources |
|---|---|
| ![](img/now-emoji.png) | ![](img/now-clipboard.png) |

## Proposals

### 1. Filter by device

![mock: device chips](img/mock-device-filter.png)

A chip row under the header, only while clipsync runs and the history holds items from more
than one place: All, one chip per device (its colour), This computer. Same chips as the emoji
categories. **Effort:** small (frontend only; `source` is already stored). **Risk:** one more
row in a 480 px popup; hide it when there is nothing to filter.

### 2. Say where a sent item arrived

![mock: sent confirmation](img/mock-sent-confirmation.png)

After Send to devices, the item's time line reads "✓ Sent · arrived on ● Test phone ● tablet"
for a few seconds. clipsync's feed already says it: a `flow` `dir: "out"` lists `confirms`,
then `dir: "arrived"` per device. **Effort:** small backend (match the `out` after our `send`)
plus the line. **Risk:** devices that do not confirm never "arrive": show "Sent" alone.

### 3. A "placed" strip in the kept-open pickers

![mock: placed strip](img/mock-placed-strip.png)

The footer of a picker that stays open shows the last few emojis placed this time, so you can
see what landed without looking away. Proposed with "Ctrl+Z undoes the last", which would send
Ctrl+Z to the target window. **Effort:** strip small; undo medium. **Risk:** undo sends a key
to another app, whose Ctrl+Z may undo more than the emoji; I would build the strip only.

### 4. A quiet clipsync state next to the count

![mock: status](img/mock-status.png)

"● synced · 2 devices", grey "paused", or nothing when clipsync is off, next to the item count.
The feed has all of it (`connected`, `paused`, `devices[].online`). **Effort:** small.
**Risk:** clipsync's own UI plan asks for no clutter in the clipboard; this may belong only in
the tray or the settings window instead.

### 5. Smaller things

- **Light theme pass** for the new tile and tag: they use the theme tokens, but every
  screenshot above is dark; check `theme_mode: light` before a release.
- ~~**"Close on Background Typing" does nothing** (Win11Clip B29)~~: removed from Settings on
  2026-12-24 at Harsh's request.
- ~~**Ctrl+Enter is only in the button's tooltip.**~~ Done differently on 2026-12-24 (Harsh): the
  paper-plane button is gone; Ctrl+click sends, the "…" menu has "Send to devices" with a
  "Ctrl+click" hint, and the footer says "Ctrl+click sends to devices" while clipsync runs.
- **Settings grouping:** the three clipsync rows (ignore-next, command path, activity) could sit
  under one "clipsync" heading, shown greyed with "clipsync is not running" when absent.
