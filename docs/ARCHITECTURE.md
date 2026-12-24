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
- **`app/`**: `commands.rs` (every `invoke(...)` target), `window.rs` (show, hide, place the
  popup), `paste.rs` (the ordinary paste), `show_gate.rs` (show only after the right tab has
  painted), `watchers.rs` (clipboard watcher and clipsync feed threads).
- **`focus_manager/`**: which window a paste goes to. `x11.rs` for X11, `wayland.rs` for GNOME
  Wayland through the window-calls extension.
- **`input_simulator.rs`**: the Ctrl+V keystroke (uinput, XTest on X11).
- **`keep_open.rs`**: picker pastes that leave the popup open.
- **`shortcut_manager/`**: Super+V, Super+. and the rest on every desktop. `mod.rs` maps the
  files: one per desktop family, plus `conflicts.rs` and `instructions.rs`.
- **`clipsync_notify.rs`, `clipsync_feed.rs`**: the optional link to clipsync.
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
   (`focus_manager`), and shows the popup, so the old tab should never flash. If the popup is
   already showing, only `switch-tab` is sent.
5. Losing focus hides the popup (`main.rs`, `WindowEvent::Focused(false)`), except during a
   keep-open paste, a tab switch, or while Settings is open.

## How a paste works

From history (`paste_item` in `app/commands.rs`):

1. Tell clipsync the next change is a paste (`clipsync_notify::paste`, skipped if clipsync is
   not there), then put the item on the clipboard (`ClipboardManager::prepare_item_for_paste`,
   which also marks it so the watcher does not add it again).
2. `PasteHelper::execute_paste_pipeline` (`app/paste.rs`): hide the popup, wait 70 ms, give
   focus back to the saved target window, wait 120 ms, send Ctrl+V (Ctrl+Shift+V with Shift,
   for terminals).

From a picker (`paste_text`, called with `hideWindow: false`): the same clipboard step, then on
Wayland with "Keep the picker open" on, `keep_open::paste` moves focus to the target, sends
the keys and moves focus back to the popup, with `KEEP_OPEN_PASTE_IN_PROGRESS` set so the
focus-loss handler does not hide it. If that cannot start, it falls back to the ordinary paste.

## New items in the history

`start_clipboard_watcher` (`app/watchers.rs`) polls the clipboard, adds new text, rich text and
images to `ClipboardManager`, and sends `clipboard-changed` to the page. Other events the page
listens to: `history-sync` (whole list), `history-cleared`, `app-settings-changed`,
`clipsync-feed`, `system-theme-changed`, `window-shown`, `switch-tab`.

## clipsync (optional)

clipsync is a separate program that syncs the clipboard between devices. Win11Clip:

- runs `clipsync ignore-next` before each paste (`clipsync_notify.rs`), so pastes are not
  synced as new copies;
- reads clipsync's status feed on its control socket (`clipsync_feed.rs`, thread in
  `app/watchers.rs`) for devices, placeholders for arriving images, and the device a new item
  came from; the page gets it as `clipsync-feed` (`hooks/useClipsyncFeed.ts`);
- Send to devices: `send_item_to_devices` in `app/commands.rs`.

User-facing details: [clipsync.md](clipsync.md).

## Settings

- Stored in `~/.config/win11clip/user_settings.json` (`user_settings.rs`); history in
  `~/.local/share/win11clip/history.json`.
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

## Where the open UI bugs live

The next run fixes these; this is where to start.

| Bug | Code |
|---|---|
| Clicking emojis quickly closes the picker | `hooks/useEmojiPicker.ts` (`paste_text`), `paste_text` in `app/commands.rs`, `keep_open.rs`, the `Focused(false)` handler in `main.rs` |
| Row text runs into the button column | `clipboard/HistoryItem/index.tsx`, `_HistoryItemContent.tsx` |
| The wrong tab flashes on Super+V | `show_tab` in `app/window.rs`, `app/show_gate.rs`, the `switch-tab` listener in `ClipboardApp.tsx` |
| The "…" menu is clipped | `clipboard/HistoryItem/_ItemMenu.tsx`, the scrolling body in `ClipboardApp.tsx` |
| The scrollbar overlaps rows | the scrolling body in `ClipboardApp.tsx` (`overflow-y-auto scrollbar-win11`), `scrollbar-win11` in `src/index.css`, `clipboard/ClipboardTab.tsx` |
| The Send flow | `_ItemMenu.tsx` and `HistoryItem/index.tsx` (Ctrl+click), `hooks/useHistoryKeyboardNavigation.ts` (Ctrl+Enter), `send_item_to_devices` in `app/commands.rs`, `clipsync_feed.rs` |

## Tests

- `scripts/cargo-test-sandboxed.sh`: all Rust tests with a throwaway HOME (some write
  `~/.config`). One known failure on machines with Adaptive Dock: B27.
- `npm run lint`, `npx prettier --check "src/**/*.{ts,tsx,css}"`, `npm run build`.
- `scripts/gui-test/run.sh flows.py`: the real app in a nested headless GNOME Shell
  ([testing/gui-tests.md](testing/gui-tests.md)); needs a release build.
- `scripts/test-*.sh`: installer and shortcut checks in a sandbox; `test-stop-app-exact.sh`
  checks that stopping the app never hits another process.
