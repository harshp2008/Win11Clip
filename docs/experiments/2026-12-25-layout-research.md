# Layout research: the Win+V panel's size and image rows (round 3, item 4a)

Work queue item `burn-win11clip-layout-research`, attempt 1. Research only, no code changes:
item 4 of the paused round 3 run (`win11clip-bugs-round3`). The result is the spec
[../design/layout-spec-2026-12.md](../design/layout-spec-2026-12.md), for round 3 to build.

| | |
|---|---|
| Date | 2026-12-25 |
| Time (IST) | 12:34 to 12:50 |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB (`free -g`); 15 GB available at the start |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0, Wayland |
| Display now | only `eDP-1`, 1920 × 1080, scale 1.0 (Mutter `GetCurrentState`); UScreen not connected |
| GNOME text scaling | 1.25 (`org.gnome.desktop.interface text-scaling-factor`) |
| Win11Clip UI scale | 1.0 (`ui_scale` in `~/.config/win11clip/user_settings.json`, read only) |
| Repo | `harshp2008/Win11Clip`, worktree in a `/tmp/w11c-sandbox.*` folder |
| Branch | `docs/layout-research`, made from `fix/ux-round2` at `3b8fa8b` |
| Tools | git 2.43.0, Python 3.12.3 with Pillow 10.2.0 (to measure screenshots), rsvg-convert (to check the SVGs) |
| Load at start | 1.70 (1 min), 14 `claude` processes; a heavy run (gateway-crash-login) beside this one |
| Run type | light run: read, write and git only; nothing built, run or installed |

## What Harsh said (25 Dec 05:35 IST, from the round 3 item)

"there's a lot of dead space... For some of them it looks right. For some of the other ones it
doesn't... should we show the image layout size at all?... the overall window size... looks a
little bit fat... check what is the... aspect ratio of the official... Windows clipboard... try
to follow that." His screenshot (`round3-image-row.png`) was not in the prompts folder; the item
describes it: a large generic image icon, a small thumbnail far narrower than the row, a
`555x669` badge floating in the empty right half, and `12h ago` under it.

## Sources and measurements

### The Windows 11 panel's size (no Microsoft page gives it)

Microsoft's own pages give no panel size. The
[learning-center page](https://www.microsoft.com/en-us/windows/learning-center/how-to-use-clipboard-history-in-windows-11)
and the [support page](https://support.microsoft.com/en-us/windows/clipboard-in-windows-c436501e-985d-1c8d-97ea-fe46ddf338c6)
only give the limits (25 items, 4 MB an item). I found no Microsoft Figma or design kit page for
this panel. The numbers below come from a Windhawk mod whose author read them out of
Windows. They are consistent with the two screenshots I measured.

- [Windhawk mod "Win+V Panel Tweaks"](https://windhawk.net/mods/winv-panel-tweaks), source
  [`winv-panel-tweaks.wh.cpp` at `b2d8f54`](https://github.com/jayll1303/windhawk-mods/blob/b2d8f5404c54a5d2b1585a27ad8244cad8399e9c/mods/winv-panel-tweaks.wh.cpp),
  comment verbatim: "The panel's default size, in DIPs, as set by InputApp.dll: 360 wide, and the
  title row (32) plus 368 for the web content high." Constants `kDefaultPanelWidth = 360`,
  `kDefaultPanelHeight = 400`, `kDefaultContentHeight = 368`.
- [WindowsClipboardMods PR #1](https://github.com/jayll1303/WindowsClipboardMods/pull/1):
  "Windows reports a 360 x 418 limit for the panel's position type through an `IMapView` in
  `TextInput.dll`" (the most it grows to by default).
- [windhawk-mods PR #8899](https://github.com/ramensoftware/windhawk-mods/pull/8899): "While the
  panel has its usual 360 x 400 size…"; "Image previews keep their size."
- The same mod's CSS, for the panel's web content (`clipboard-history-items-list`): a text card's
  label box is `60px` high (three 20 px lines of 14 px text, `-webkit-line-clamp: 3`) with
  `9/16 rem` margins above and below, so a card is 78 px; fonts Segoe UI Variable.

So the Win+V panel is **360 × 400 DIPs** (effective pixels, scaled with the display), aspect
**0.90 (9:10)**: a 32 px title row ("Emoji and more") and 368 px of content.

### Measured screenshots

Measured with a short Pillow script that finds edges against the panel's background colour
(not kept; the numbers are below). Both pictures are from the mod's MIT repo
[jayll1303/WindowsClipboardMods/images](https://github.com/jayll1303/WindowsClipboardMods/tree/main/images),
linked here and not copied.

1. [`winv-panel-tweaks-taller-clipboard-only.png`](https://raw.githubusercontent.com/jayll1303/WindowsClipboardMods/main/images/winv-panel-tweaks-taller-clipboard-only.png),
   a full 1920 × 1080 screen at 100 % (the same screen and scale as Harsh's laptop panel). The
   panel's border runs from x 259 to 618: **360 px wide**. Cards start 16 px inside the panel's
   left edge (x 275) and are about 328 px wide; the first card starts 136 px below the panel's
   top (title row, tab row, "Clipboard" header). Cards are 78 to 80 px high, 88 px apart. This
   picture's panel is made taller by the mod, so its height says nothing.
2. [`winv-pinned-button.png`](https://raw.githubusercontent.com/jayll1303/WindowsClipboardMods/main/images/winv-pinned-button.png),
   360 × 440, the content part of the panel at 100 %, with one image item. Every card is
   **328 × 78** (x 16 to 343), **8 px** apart. The search box is 30 px high. The image card has
   **no generic icon**: the thumbnail is **121 × 68** (16:9) at the card's left, 5 px from the
   card's top and bottom edges, with nothing to its right but the "…" (top right) and pin
   (bottom right) buttons. **No pixel size and no time** are shown. The mod adds the number
   badges at the left (26 px), so the thumbnail's x position here is the mod's, not Windows'.

Windows itself leaves dead space beside every image that is not very wide (the 121 px thumbnail
in a 328 px card), so following Windows exactly would keep what Harsh dislikes. The spec keeps
Windows' size and proportions and does the image row its own way (deviation 3 in the spec).

### Win11Clip today (`fix/ux-round2`, `3b8fa8b`)

From the code and from `docs/img/ux-round2/layout-rows-dark-after.png` (a 360 × 480 nested-shell
screenshot, text scaling 1):

| | Win11Clip now | Windows 11 |
|---|---|---|
| Popup | 360 × 480 (`src-tauri/tauri.conf.json`, fallback `PhysicalSize::new(360, 480)` twice in `src-tauri/src/app/window.rs`) | 360 × 400 |
| Aspect | 0.75 (3:4) | 0.90 (9:10) |
| Top of the first card | 128 px (drag handle, tab bar, header) | 136 px (title row 32, tabs, header) |
| Card width | 334 px (list `pl-3 pr-1.5` plus a 6 px scrollbar gutter) | 328 px |
| Card gap | 8 px (`gap-2`) | 8 px |
| Text card | 56 px (1 line), 74 (2), 92 (3): `p-3`, 32 px icon, time line | 78 px for 1 to 3 lines, no icon, no time |
| Image card | 32 px generic icon, `<img>` `max-h-24` (96 px) `object-contain` left in a 230 px column, `w×h` badge `absolute bottom-1 right-1` on the column, time under it | thumbnail 68 px high at its own aspect, no icon, no size, no time |
| Compact image row | icon plus "Image (w×h)" | none |

The badge is placed on the column, not on the picture, which is why it floats in the empty
right half of Harsh's screenshot.

His scale: the laptop panel runs at scale 1.0, so Win11Clip's 360 × 480 logical px are 360 × 480
screen pixels, the same as Windows at 100 % on the same 1920 × 1080 panel: the two can be compared
directly. GNOME's text scaling is 1.25. The records do not say whether WebKitGTK applies it to the
popup's CSS px; round 3 checks this with one screenshot of the real-session test instance
(spec, step 0).

## Choices (each with its undo)

Written as targets in the spec; nothing is built in this run.

| # | Choice | Why | Undo |
|---|---|---|---|
| C1 | Popup 360 × 400 (from 480) | Windows' own size and 9:10 aspect; Harsh asked to follow it | set `height` back to 480 in `tauri.conf.json` and both fallbacks |
| C2 | Image rows: no generic icon; the thumbnail frame takes the whole content width (274 px at 360) | the item asks for it; the icon took 44 px and said nothing the picture does not | put the icon back in `HistoryItem/index.tsx` |
| C3 | Frame height: the picture's own height at full width, at most 96 px, at least 40 px | 96 keeps two image rows and the header in a 400 px popup and shows a 16:9 screenshot at 171 × 96 (Windows: 121 × 68) | change `THUMB_MAX_H` |
| C4 | Pictures a little taller than the frame (aspect 2.28 to 2.85) are cropped to fill it (cover); taller ones are shown whole (contain) over a blurred, dimmed copy of themselves | a crop of at most 20 % loses nothing that matters; a bigger crop hides what the picture is, and plain bars beside a contained picture are the dead space Harsh dislikes | set the backdrop to the neutral surface colour, or `object-fit: cover` for all |
| C5 | Pictures with transparency, and tiny ones, get a neutral surface behind them instead of the blur | a blurred icon is a smear, and transparent pixels would show the blur through | use the blur for all |
| C6 | Tiny pictures are scaled up at most 2×, pixelated when scaled 2× | crisp icons; a 16 px icon at 6× is a blur | drop the cap |
| C7 | The pixel size goes in the footer after the time, `12h ago · 555 × 669`, always shown | visible without a mouse (keyboard users) and at a glance; costs no height (the time line is there anyway); nothing covers the picture | show it only on hover (`title` or a hover class) |
| C8 | The list shows a thumbnail the backend makes at copy time; the full picture is only used to paste | 25 full-size data URLs decoded in a list is slow and big; backend before UI (rule 3) | render `base64` again |
| C9 | Text rows and the header are left as they are | not in the item; denser than Windows' fixed 78 px cards | — |

## Done

- [x] Read the round 3 item, the round 2 report and record, STATUS, the docs index and the git log
- [x] Found the Win+V panel's size: 360 × 400 DIPs (source code of a mod that reads it from
      Windows), cap 360 × 418; no Microsoft page gives it
- [x] Measured two Win+V screenshots (panel width, card size and gap, image thumbnail)
- [x] Read Win11Clip's popup size, row CSS and image row (`fix/ux-round2`)
- [x] Read his display scale, text scaling and `ui_scale` (read only)

- [x] Spec [../design/layout-spec-2026-12.md](../design/layout-spec-2026-12.md) with two SVG
      sketches at 1:1 (`docs/design/img/layout-popup-size.svg`, `layout-image-rows.svg`), made
      by `docs/design/mocks/layout_sketches.py`, which also holds the sizing rule as code
      (`thumb_geometry`); checked by rendering both with rsvg-convert and looking at them
- [x] STATUS (done, to do, B42, B43), docs index. The README needed no change: no behaviour or
      command changed, and it links the docs index
- [x] Pushed, draft PR, report

## To do (for round 3)

- [ ] Step 0 of the spec: one screenshot of the real-session test instance, to see whether
      GNOME's 1.25 text scaling reaches the popup
- [ ] Backend: thumbnail and `has_alpha` (B43), with its tests
- [ ] UI: 360 × 400 popup, image rows, compact image row (B42); `thumbGeometry` unit test;
      layout test with the eight pictures, dark and light; before and after screenshots

## Counts

No tests were run (docs only, light run). Sources read: 3 Microsoft pages (none give a size),
1 mod source file, 2 PRs; 4 screenshots downloaded and 2 measured. Commits on this branch: 5.

## NEEDS_HARSH

None that blocks. An optional taste check: blurred copy or plain colour beside tall pictures
(spec, last section; first two rows of `layout-image-rows.svg`). The blur is the default.

## Revert

Docs only. Close the PR, or `git revert` the branch's commits; nothing else to undo.

## Bugs found

- Win11Clip B42 (open, layout): the `w×h` badge on an image row is placed on the content column,
  not on the picture, so it floats in empty space when the picture is narrower than the row
  (`ImageContent` in `src/components/clipboard/HistoryItem/_HistoryItemContent.tsx`).
- Win11Clip B43 (open, speed and memory): every image row decodes the full-size PNG data URL; there is
  no thumbnail. Linked to B23 (images over about 16 MB).

## Deviations from the Windows panel

In the spec ([../design/layout-spec-2026-12.md](../design/layout-spec-2026-12.md), "Deviations").

## Rules 14 to 16 of this run

14 (Material 3 Expressive for mobile apps): not applicable; Win11Clip is a GNOME desktop app and
follows Windows 11's look. 15 (undo and redo): not applicable; nothing here adds or changes undo.
16 (flameshot-fast): not touched.
