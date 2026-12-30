# Layout spec: popup size and image rows (December 2026)

For Win11Clip round 3, item 4 (`win11clip-bugs-round3`). **Not built yet.** Research, sources and
measurements: [../experiments/2026-12-25-layout-research.md](../experiments/2026-12-25-layout-research.md).
Sketches (1:1, made by [mocks/layout_sketches.py](mocks/layout_sketches.py)):

| Popup size | Image rows |
|---|---|
| ![popup size, Windows, now and target](img/layout-popup-size.svg) | ![image rows, now and new](img/layout-image-rows.svg) |

All sizes are CSS px at Harsh's scale: laptop panel 1920 × 1080 at scale 1.0, Win11Clip
`ui_scale` 1.0, so 1 CSS px is 1 screen pixel. At other scales GNOME scales the whole popup.

## Numbers

| | Windows 11 Win+V (100 %) | Win11Clip now | Win11Clip target |
|---|---|---|---|
| Popup | 360 × 400 (32 title + 368 content), max 360 × 418 | 360 × 480 | **360 × 400** |
| Aspect (w / h) | 0.90 | 0.75 | **0.90** |
| Card | 328 wide, 78 high, 8 apart | 334 wide, 56 / 74 / 92 high (1 / 2 / 3 lines), 8 apart | unchanged for text |
| Image card | 78 high; thumbnail 68 high at its own aspect (121 × 68 for 16:9), left; no icon, size or time | 142 high; 32 px icon; picture at most 96 high in a 230 px column; size badge on the column | **78 to 134 high; no icon; frame 274 wide × 40 to 96 high; size in the footer** |

## Step 0 (round 3, before building): does GNOME's text scaling reach the popup?

Harsh's GNOME text scaling is 1.25. Nothing in the records says whether WebKitGTK applies it
to the popup's CSS px. Take one screenshot of the real-session test instance
([../testing/real-session.md](../testing/real-session.md)) and measure a one-line text card. If
it is 56 px, text scaling does not apply and this spec stands as written. If it is about 70 px,
it does, and his "fat" look is partly that: keep the 360 × 400 popup and the image rules (both in
CSS px), and write in the round 3 record what was measured. Don't change the text sizes.

## 1. Popup: 360 × 400

- `src-tauri/tauri.conf.json`, window `main`: `"height": 480` → `400` (`minHeight` 300 stays).
- `src-tauri/src/app/window.rs`: both fallbacks `PhysicalSize::new(360, 480)` → `(360, 400)`.
- Positioning (`window_position.rs`) uses the window's real size and needs no change.
- Test: the layout test reads the window's size as 360 × 400 and checks that the first card's top is
  still at 128 px.

What fits: about four one-line text rows, or two image rows, under the 128 px header (Windows:
about three cards).

## 2. Image rows

### Layout

- **No generic icon.** The thumbnail frame starts where the icon was, at the card's content edge.
- **Card padding** 8 px top and bottom, 12 px at the sides (`pt-2 pb-2 px-3`; text rows keep `p-3`),
  so the picture sits close to the edge, as in Windows (5 px).
- **Frame**: the whole content width, **274 px** (card inner width 308 minus the controls column's
  34 px: the "…" button, 22 px after its `-mr-1.5`, plus the 12 px gap), rounded 4 px, clipped.
- **Footer** under the frame, 4 px gap, one `text-xs` line in the time's colour:
  `12h ago · 555 × 669`, then `· from Phone` when clipsync gives a source. Card height =
  frame height + 38.
- The **"…"** stays in its own column at the top right, shown on hover, as on text rows. Nothing
  is drawn over the picture.

### Sizing rule

`a` = width / height of the picture; frame aspect `F` = 274 / 96 = 2.854. Scale
`s = min(274 / w, 96 / h, 2)`.

| Case | When | Frame height | Picture | Behind it |
|---|---|---|---|---|
| Tiny | `s` = 2 (the picture fits at 2× or less) | its 2× height, 40 to 96 | its 2× size, centred, `image-rendering: pixelated` | the surface colour |
| Wide | `a ≥ F` | `274 / a`, at least 40 | full width (`object-fit: contain`), centred | blur (only seen if `274 / a` < 40) |
| A little taller than the frame | `0.8 F ≤ a < F` (2.28 to 2.85) | 96 | `object-fit: cover`, centred: crops at most 20 % | nothing |
| Taller (16:9, square, portrait) | `a < 2.28` | 96 | whole, `object-fit: contain`, centred | blur |
| Has transparency | any of the above with `has_alpha` | as above | as above | the surface colour, not the blur |

**Blur** = the same thumbnail as a second `<img>` under the first: `object-fit: cover`,
`filter: blur(14px)`, scaled 1.15 so the blurred edge stays outside the frame, with a dimming
layer: black 35 % in dark, white 30 % in light. **Surface** = `win11-bg-tertiary` (#383838) in dark,
`win11Light-bg-tertiary` (#e5e5e5) in light.

`thumb_geometry()` in [mocks/layout_sketches.py](mocks/layout_sketches.py) is the rule as code.
Port it to `src/components/clipboard/HistoryItem/thumbGeometry.ts` and give it a unit test with
these cases (they are the sketch's):

| Picture | Card h | Frame h | Shown | Mode | Behind |
|---|---|---|---|---|---|
| 555 × 669 (Harsh's row) | 134 | 96 | 80 × 96 | contain | blur |
| 1920 × 1080 | 134 | 96 | 171 × 96 | contain | blur |
| 1500 × 500 | 129 | 91 | 274 × 91 | fill | (none seen) |
| 1000 × 400 | 134 | 96 | 274 × 96, 12 % cropped | cover | none |
| 2000 × 200 | 78 | 40 | 274 × 27 | contain | blur |
| 16 × 16 | 78 | 40 | 32 × 32, pixelated | contain | surface |
| 600 × 600 with alpha | 134 | 96 | 96 × 96 | contain | surface |
| 8000 × 6000 | 134 | 96 | 128 × 96 (from a 256 × 192 thumbnail) | contain | blur |

### Pixel size: in the footer

The size goes after the time (`12h ago · 555 × 669`), always shown, never over the picture.
Harsh asked whether to show it at all. Yes, small: it tells a screenshot from a cropped copy
from an icon at a glance, a keyboard user sees it without hovering, and it costs no height
because the time line is there anyway. The floating badge (`absolute bottom-1 right-1` on the
column, Win11Clip B42) goes. Undo: move the text into the row's `title` (hover only).

### Compact mode

A 32 × 24 cover thumbnail in place of the 24 px icon, then `555 × 669` in the normal text
colour (now: icon and italic "Image (555×669)"). The row stays 42 px high.

## 3. Backend first: a thumbnail and `has_alpha` (Win11Clip B43)

Today every image row puts the full PNG in a data URL, so 25 large pictures are decoded at full
size in the list. Build this before the UI (rule 3) and test it:

- `ClipboardContent::Image` gets `thumb: Option<String>` (base64 PNG) and `has_alpha: bool`, both
  `#[serde(default)]` so an old `history.json` still loads.
- At copy time, in `clipboard_manager.rs`, where the RGBA is already at hand: `has_alpha` = any
  alpha < 255; the thumbnail is the picture scaled to fit **548 × 192** (2× the frame, sharp on
  the UScreen at 1.75), never scaled up, Triangle filter, PNG. Skip it when the picture is
  already that small (the list then uses `base64`).
- Old items without `thumb`: make it the first time the history loads, off the UI thread, and save it.
- The list uses `thumb ?? base64`. Paste, Send to devices and clipsync use `base64` only.
- Tests (Rust): a 4000 × 3000 picture gives a thumbnail of at most 548 × 192 at the same aspect; a
  16 × 16 picture gives none; alpha detected on an RGBA with one transparent pixel and not on an
  opaque one; old JSON without the fields loads; pasting puts back the full picture byte for byte.

## Deviations from the Windows panel, with reasons

1. **No title row**, a drag handle and tab bar instead (as now). The first card starts at 128 px
   against Windows' 136 px, so Win11Clip shows a little more in the same 400 px.
2. **Text cards are not a fixed 78 px.** They take 56 / 74 / 92 px for 1 / 2 / 3 lines, as now: a
   one-line copy does not need three lines' room. They keep the 32 px type icon and the time.
3. **Image rows fill the row** (274 px frame, up to 96 high) instead of a 68 px high thumbnail at
   the left. Windows leaves dead space beside every picture that is not very wide, which is
   what Harsh dislikes. The blur fills what a tall picture leaves free.
4. **Image rows show time and pixel size**; Windows shows neither. Harsh's question and C7 in the record.
5. **Card width 334 against 328**: Win11Clip keeps its 12 px left inset and the 6 px scrollbar
   gutter (round 2). Round 3 changes the scrollbar (item 3): if it becomes an overlay bar, the
   card can take 16 px insets, 328 wide like Windows, and the frame becomes 268 px; the rule
   above uses the frame width as a parameter.

## Tests round 3 adds (item 4c)

- `thumbGeometry` unit test with the table above.
- Layout test (`scripts/gui-test/layout.py`): a history with the eight pictures above, dark and
  light; for each image row check that no generic icon is drawn, that the frame is 274 px wide
  and of the expected height, and that the footer has `w × h`. Also check that the popup is
  360 × 400. Before and after screenshots go in the round 3 record.

## Undo

Each choice's undo is in the record (C1 to C9). The whole change: revert round 3's layout commits;
this spec and the sketches are docs only.

## A taste question for Harsh (optional, does not block)

For pictures taller than the frame (16:9 screenshots, portraits), the spec fills the free
sides with a blurred copy of the picture (first two rows of the image-rows sketch). The
alternative is the plain surface colour, as for the transparent logo in the same sketch. The blur
is the default. Switching is one class.
