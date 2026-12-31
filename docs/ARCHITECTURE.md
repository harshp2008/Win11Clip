# How Win11Clip is built

A five-minute map of the code: what runs where, how a paste happens, and where to look when
you want to change something. Written 2026-12-24 for the layout after the cleanup branch
(`cleanup/2026-12`).

## The pieces

Win11Clip is a [Tauri 2](https://tauri.app/) app: a Rust process that owns the windows, the
clipboard and the desktop, and a React + TypeScript page in each window.

| Folder | What is there |
|---|---|
| `src/` | The frontend (React 19, Tailwind, Vite). One bundle; `main.tsx` picks what to render by window label. |
| `src-tauri/src/main.rs` + `src-tauri/src/app/` | The binary `win11clip-bin`: start-up, windows, tray, Tauri commands. |
| `src-tauri/src/*.rs` (the rest) | The library `win11clip_lib`: everything that does not need the running app. `lib.rs` lists every module in one line each. |
| `src-tauri/tests/` | Integration tests (naming, IPC argument names, clipsync). |
| `extensions/win11-clipboard-bridge@…` | GNOME Shell extension: keeps the popup above other windows and lets it take focus without a "Window is ready" notice. |
| `scripts/` | Install, uninstall, release, test helpers. `scripts/gui-test/` drives the real app in a nested GNOME Shell. |
| `docs/` | User docs, test notes, experiment records (`docs/experiments/`, open bugs in `STATUS.md`). |

## Three windows (`src-tauri/tauri.conf.json`)

| Label | Page | What it is |
|---|---|---|
| `main` | `src/ClipboardApp.tsx` | The popup. Four tabs, see below. Hidden, not closed, between uses. |
| `settings` | `src/SettingsApp.tsx` | Settings. Parts in `src/components/settings/`. |
| `setup` | `src/setup.tsx` → `components/SetupWizard.tsx` | First-run wizard (permissions, shortcuts, start at login). |

### The popup's tabs (`src/components/`)

| Tab | Component | Its state |
|---|---|---|
| Clipboard | `clipboard/ClipboardTab.tsx`; one row is `clipboard/HistoryItem/` (`index.tsx` the row, `_HistoryItemContent.tsx` what it shows, `_ItemMenu.tsx` the "…" menu) | `hooks/useClipboardHistory.ts`, `hooks/useClipsyncFeed.ts`, keys in `hooks/useHistoryKeyboardNavigation.ts` |
| Symbols | `pickers/SymbolPicker.tsx` | `hooks/useSymbolPicker.ts`, `services/symbolService.ts` + `src/data/symbols.json` |
| Emoji | `pickers/EmojiPicker.tsx` | `hooks/useEmojiPicker.ts`, data in `services/emojiService.ts` (+ `emojiSearch.ts`) |
| Kaomoji | `pickers/KaomojiPicker.tsx` | `services/kaomojiService.ts` + `src/data/kaomojis.json` |

Shared parts are in `components/common/` (search bar, category strip, picker frame) and
`components/TabBar.tsx`. Types the backend sends are in `src/types/clipboard.ts`.

## The backend's modules

`src-tauri/src/lib.rs` has the full list. The ones you meet most:

- **`clipboard_manager.rs`**: the history (items, pins, `history.json`) and reading and writing
  the system clipboard.
- **`image_store.rs`**: history pictures as files (`images/<uuid>.png` and `.thumb.png`), their
  size limits and atomic writes. `app/image_protocol.rs` serves them to the page as
  `w11cimg://` URLs, so no picture travels in an event or a command reply (B59).
- **`clipboard_image.rs`**, **`x11_image.rs`**: putting a picture on the clipboard. Up to 8 MiB
  of PNG (and always where the compositor has data-control) arboard does it; larger ones on X11
  and XWayland are offered by the app's own selection owner, in pieces (ICCCM INCR), because
  arboard writes a picture in one request and the X server takes at most 16 MiB (B23).
- **`clipboard_formats.rs`**: what the clipboard's owner offers (X11 `TARGETS`) and how often it
  changed (XFixes). Only offered formats are read (B60).
- **`app/`**: `commands.rs` (every `invoke(...)` target), `window.rs` (show, hide, place the
  popup), `paste.rs` (the ordinary paste), `show_gate.rs` (show only after the right tab is
  applied), `reveal.rs` (the popup stays transparent after a show until the page has painted
  a frame, so the old tab never shows), `picks.rs` (the queue of picker pastes),
  `watchers.rs` (clipboard watcher, clipsync feed and thumbnail backfill threads).
- **`thumbnail.rs`**: the small PNG (at most 548 × 192) the list draws for an image item, and
  whether a picture has transparent pixels.
- **`pick_restore.rs`**: after a picker paste, puts back what the clipboard held before.
- **`focus_manager/`**: which window a paste goes to. `x11.rs` for X11, `wayland.rs` for GNOME
  Wayland through the window-calls extension (its `List` reply is a GLib string, in double
  quotes when a title holds an apostrophe: `gvariant_string`, B51).
- **`input_simulator.rs`**: the Ctrl+V keystroke (uinput, XTest on X11).
- **`keep_open.rs`**: picker pastes that leave the popup open: a queue of picks, one attempt
  at a time, focus kept with the target while more picks wait, merged when they come faster
  than a paste, retried when the focus is taken; the `Desk` trait keeps it testable without a
  desktop.
- **`shortcut_manager/`**: Super+V, Super+. and the rest on every desktop. `mod.rs` maps the
  files: one per desktop family, plus `conflicts.rs` and `instructions.rs`.
- **`clipsync_notify.rs`, `clipsync_feed.rs`, `clipsync_link.rs`, `tile_order.rs`**: the
  optional link to clipsync: the paste notice, the status feed, finding and linking clipsync
  (Settings), and where an arriving image goes in the history.
- **`send_outcome.rs`**: what the popup says after Send to devices ("Sent to Pixel", "Not sent:
  clipsync is paused"), from clipsync's answer and the devices its feed lists.
- **`user_settings.rs`**: settings.

## How Super+V opens the popup

1. The desktop shortcut (written by `shortcut_manager`) runs `spawn-at -c <app id> win11clip
   --clipboard`. `spawn-at` places the window at the pointer.
2. That starts a second `win11clip-bin`. The single-instance plugin passes its arguments to the
   running one (`main.rs`, `tauri_plugin_single_instance::init`) and the second one exits.
3. The running one calls `WindowController::show_tab` (`app/window.rs`). If the popup is
   hidden, it arms `SHOW_GATE` (`app/show_gate.rs`) and sends `switch-tab` to the page.
4. `ClipboardApp.tsx` switches tab on `switch-tab` and calls `notify_tab_applied`. Then (or
   after a timeout) `show_tab` saves the window that has focus, the paste target
   (`focus_manager`), and shows the popup. The popup's content was made transparent when it
   was hidden (`app/reveal.rs`); the page sends `popup_painted` two animation frames after it
   becomes visible (or 300 ms pass, counted for that map only: `RevealState`), and only then is
   it drawn, so the first visible frame is the new tab. If the popup is already showing, only `switch-tab` is sent.
5. Losing focus hides the popup (`main.rs`, `WindowEvent::Focused(false)`), except during a
   keep-open paste, a tab switch, or while Settings is open.

## How a paste works

From history (`paste_item` in `app/commands.rs`):

1. Tell clipsync the next change is a paste (`clipsync_notify::paste`, skipped if clipsync is
   not there), then put the item on the clipboard (`ClipboardManager::prepare_item_for_paste`,
   which also marks it so the watcher does not add it again). Rich text goes on as HTML with
   its plain text, or as the plain text with "Keep formatting when pasting" off. The HTML
   stays because `main` holds one `arboard` handle for the app's life: without it arboard
   hands the clipboard to the clipboard manager after each write, and GNOME's keeps the text
   only (B22, B31).
2. `PasteHelper::execute_paste_pipeline` (`app/paste.rs`): hide the popup, wait 70 ms, give
   focus back to the saved target window, wait 120 ms, send Ctrl+V (Ctrl+Shift+V with Shift,
   for terminals).

From a picker (`paste_text`, called with `hideWindow: false`): on Wayland with "Keep the picker
open" on, the pick goes into `app::picks::PICKS` and returns at once. One worker thread drains the
queue (`keep_open::drain`): picks that arrived together are merged into one text, put on the
clipboard, and pasted by moving focus to the target and sending the keys; the focus stays there
while more picks wait and goes back to the popup when the queue is empty, with `KEEP_OPEN_PASTE_IN_PROGRESS` held for the whole run so the focus-loss handler does not hide
the popup. An attempt the user's next click interrupted is retried; after 6 attempts the text
stays on the clipboard and the page shows a notice (`picker-paste-failed`). Only when the
sequence is impossible (no target saved) is the ordinary paste used. Otherwise the same
clipboard step as from history, then the ordinary paste.

## New items in the history

`start_clipboard_watcher` (`app/watchers.rs`) polls the clipboard, adds new text, rich text and
images to `ClipboardManager` (a picture is read once per copy), and sends `clipboard-changed` to
the page. Other events the page
listens to: `history-sync` (whole list), `history-cleared`, `app-settings-changed`,
`clipsync-feed`, `system-theme-changed`, `window-shown`, `switch-tab`.

## clipsync (optional)

clipsync is a separate program that syncs the clipboard between devices. Nothing in the
package, the installer or the start-up depends on it. Whether Win11Clip uses it at all is the
`clipsync_linked` setting (`is_clipsync_linked()` in `user_settings.rs`; a file without the key
counts as linked when either clipsync switch is on). `clipsync_link.rs` finds clipsync (the
socket's `status`, else its user service or command) and backs the four Settings commands
(`get_clipsync_link`, `set_clipsync_link`, `start_clipsync_and_link`, `open_clipsync_setup` in `app/commands.rs`); the
Settings group is `src/components/settings/ClipsyncSection.tsx` (texts in
`src/utils/clipsyncLink.ts`). While linked, Win11Clip:

- sends `ignore-next` before each paste (`clipsync_notify.rs`), so pastes are not
  synced as new copies;
- reads clipsync's status feed on its control socket (`clipsync_feed.rs`, thread in
  `app/watchers.rs`) for devices, placeholders for arriving images, and the device a new item
  came from; the page gets it as `clipsync-feed` (`hooks/useClipsyncFeed.ts`);
- incoming-image tiles: the feed model keeps one `Pending` per clip on its way, keyed by the
  sender's order (`clipsync_feed.rs`); the popup places each among the unpinned items
  (`src/utils/tileOrder.ts`, `ClipboardTab.tsx`, drawn by `ClipsyncPendingTile.tsx` with the
  words of `src/utils/tileText.ts`), and the clipboard watcher inserts the arriving image at the
  same place with the tile's key (`tile_order.rs`, `ClipboardManager::insert_item`), telling
  the windows the tile went only after the item is stored (`app/watchers.rs`). Tiles are never
  in `history.json`;
- Send to devices: `send_item_to_devices` in `app/commands.rs`; its answer in plain words:
  `send_outcome.rs`. The popup's hold-Ctrl send mode: `src/utils/sendMode.ts` (the rules,
  unit tested) and `src/hooks/useSendMode.ts`, used by `ClipboardTab.tsx` (which row shows the
  cue) and `HistoryItem/index.tsx` (the cue, the click, the "…" icon as progress); the words in
  the bottom notice: `ClipboardApp.tsx`.

User-facing details: [clipsync.md](clipsync.md).

## Settings

- Stored in `~/.config/win11clip/user_settings.json` (`user_settings.rs`); history in
  `~/.local/share/win11clip/history.json`, its pictures in `images/` beside it. A history from
  before the picture files is converted at start and kept as `history.json.before-images` for
  30 days (Clear all removes it). A history that cannot be read is renamed
  `history.json.unreadable-<time>`, never overwritten. Only the running app loads it: the
  second instance that Super+V starts does not.
- The page reads them with `get_user_settings` and saves with `set_user_settings`, which
  applies what the backend owns (history size, clipsync, tray icon) and sends
  `app-settings-changed` to every window.
- Defaults live twice: `UserSettings::default()` in Rust and `src/utils/defaultSettings.ts`.
  Keep them equal.

## How to change…

- **Add a setting**: a field with a `#[serde(default = ...)]` in `UserSettings` and its `Default`,
  the same key in `src/types/clipboard.ts` and `src/utils/defaultSettings.ts`, a control in
  `SettingsApp.tsx`, then read it where it applies. Older settings files keep loading.
- **Add a Tauri command**: a `#[tauri::command] pub(crate) fn` in `app/commands.rs`, its name
  in `generate_handler!` in `main.rs`, and call it with `invoke('name', { camelCaseArgs })`.
  `tests/ipc_args.rs` fails if an argument name does not match.
- **Add a picker tab**: a component in `components/pickers/`, a tab in `TabBar.tsx`, a value
  of `ActiveTab`, and (for a shortcut) an entry in `shortcut_manager/entries.rs` with a new
  command-line flag handled in `main.rs`.
- **Support another desktop's shortcuts**: a file in `shortcut_manager/` implementing
  `ShortcutHandler`, picked in `detect_handler` (`mod.rs`). The note at the top of `mod.rs`
  lists the steps.
- **Change what a history row shows or its menu**: `clipboard/HistoryItem/`.
- **Rename anything the user sees as the app's name**: `app_id.rs` first; `tests/naming.rs`
  says what else must follow.

## Where the UI bugs of 24 Dec were

Fixed on `fix/ux-round2` ([experiments/2026-12-24-ux-round2.md](experiments/2026-12-24-ux-round2.md))
and `fix/round3` ([experiments/2026-12-30-round3.md](experiments/2026-12-30-round3.md)):

| Bug | Code |
|---|---|
| Clicking emojis quickly closed the picker (B34) | `keep_open.rs`, `app/picks.rs`, `paste_text` in `app/commands.rs`, `hooks/usePickerPasteGuard.ts` |
| Row text ran into the button column (B37) | the controls column in `clipboard/HistoryItem/index.tsx`, `_HistoryItemContent.tsx` |
| The wrong tab flashed on Super+V (B36) | `app/reveal.rs`, the `popup_painted` effect in `ClipboardApp.tsx` |
| The "…" menu was clipped (B40) | `clipboard/HistoryItem/menuPlacement.ts`, `_ItemMenu.tsx` |
| The scrollbar overlapped rows (B38, B39) | the scrolling body in `ClipboardApp.tsx`, paddings in `ClipboardTab.tsx` and `Header.tsx` (the styled bar is gone since B49) |
| Picker pastes reached clipsync (B44, B45) | `clipsync_notify.rs` (control socket), `pick_restore.rs`, `paste_text` in `app/commands.rs` |
| Fast emoji clicks lagged (B46, B48) | `keep_open.rs` (`drain`, `paste_keys`, `next_or_late`) |
| The scrollbar (B49, B50) | `components/OverlayScrollbar.tsx`, `overlayScrollbarGeometry.ts`, `scrollbar-overlay` in `src/index.css` |
| Image rows, popup size (B42, B43) | `thumbnail.rs`, `clipboard/HistoryItem/thumbGeometry.ts`, `_HistoryItemContent.tsx`, `tauri.conf.json` |
| The Send flow (option B, hold Ctrl) | [design/send-flow-2026-12.md](design/send-flow-2026-12.md); `utils/sendMode.ts`, `hooks/useSendMode.ts`, `ClipboardTab.tsx` (cue row, footer), `HistoryItem/index.tsx` (cue, click, icon), `_ItemMenu.tsx` (menu entry), `ClipboardApp.tsx` (notice), `send_item_to_devices` in `app/commands.rs`, `send_outcome.rs` (wording) |

## Tests

- `scripts/cargo-test-sandboxed.sh`: all Rust tests with a throwaway HOME (some write
  `~/.config`). CI runs it too (`.github/workflows/ci.yml`, job Test).
- `npm run lint`, `npx prettier --check "src/**/*.{ts,tsx,css}"`, `npm run build`,
  `npm run test:unit` (pure frontend logic, `node --test`).
- `scripts/gui-test/run.sh flows.py` and `layout.py`: the real app in a nested headless GNOME
  Shell ([testing/gui-tests.md](testing/gui-tests.md)); needs a release build.
- `scripts/real-session/run.py`: a separate test instance on the real session
  ([testing/real-session.md](testing/real-session.md)); runs only when nobody uses the laptop.
- `scripts/test-*.sh`: installer and shortcut checks in a sandbox; `test-stop-app-exact.sh`
  checks that stopping the app never hits another process; `test-logout-fallback.sh` that the
  installer's log-out never kills processes.
