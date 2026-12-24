# Paste diagnosis (B20) and clipboard marker feasibility (B21)

| | |
|---|---|
| Date | 2026-12-05 |
| Time (IST) | about 10:19 to 11:20 |
| Model | Claude Sonnet 5.5 (`claude-sonnet-5-5`) |
| Branch | `fix/paste-diagnosis`, from `master` at `8be4589` |
| Commits | `0e678a4` (fix and test), plus the docs commit that adds this file |
| Machine | GNOME Shell 46.0, Wayland, Win11Clip 0.7.6 (deb), screen 1920x1080 |
| Laptop | not written down at the time (added 2026-12-24) |

## Summary

* **Reproduced and fixed:** Shift+Click / Shift+Enter ("paste in terminal") never worked. It
  sent a plain Ctrl+V, which a terminal does not treat as paste.
* **Not reproduced:** a failed paste into an ordinary window. Text pasted through the real
  popup into a GTK window and into Chrome. Images pasted through the same clipboard write
  and virtual keyboard (but not selected in the real popup).
* So if B20 was seen somewhere other than a terminal, **it is not explained yet**.

## How a paste works today

The GNOME extension has no part in pasting. It only keeps the popup on top (`ForcePin`,
`SetAlwaysOnTop`). It never touches the clipboard and never sends keys.

1. Super+V runs `spawn-at ... win11clip --clipboard`. The running app receives it
   (single-instance) and shows the popup (`WindowController::show_tab`).
2. Picking an item calls the `paste_item` command (`src-tauri/src/main.rs`).
3. The app writes the item with `arboard` 3.7.0. GNOME 46 has no data-control protocol, so
   this goes through XWayland (X11 CLIPBOARD). The handle is dropped at once and GNOME
   Shell's clipboard manager takes the content over.
4. The popup is hidden, the app waits 70 ms, activates the saved target window if there is
   one, waits 120 ms.
5. It sends Ctrl+V (Ctrl+Shift+V for terminals) from its own virtual keyboard on
   `/dev/uinput`.

## Evidence

### State of the parts

| Check | Result |
|---|---|
| `win11-clipboard-bridge` | enabled, ACTIVE, installed `extension.js` equals the repo's |
| `window-calls`, `spawn-at` extensions | enabled, ACTIVE |
| Shell version vs extension metadata | 46, listed |
| Extension calls | `[ClipboardBridge] Matched target PID` in the Shell journal |
| `/dev/uinput` | writable; the app holds it open |
| App's virtual keyboard (`event20`) | held open by `gnome-shell` |
| Keyboard layout / global Ctrl+V grabs | plain `us`; none found |
| App journal | every attempt logged `Paste sent via uinput`, no errors, always `is_terminal=false` |

### Live checks

Each used a throwaway window of its own and sent keys only while that window (or the popup)
had focus.

| Check | Result |
|---|---|
| Ctrl+V from a new virtual keyboard into a GTK window, text and image | pasted |
| Ctrl+V from the app's own keyboard (`event20`), after a popup closes, Wayland and XWayland targets, text and image | pasted (text without a popup too) |
| **Real app, real popup** (Super+V command, search, Enter) into a GTK window, text | pasted |
| Same into Chrome, Wayland and XWayland modes, text | pasted |
| Chrome, Wayland and XWayland, image written the app's way plus Ctrl+V | pasted |
| **Real app, Shift+Enter into gnome-terminal** | **only a `^V` byte arrived; log says `is_terminal=false`** |
| Ctrl+V sent straight to gnome-terminal | the same `^V` byte |
| Ctrl+Shift+V sent straight to gnome-terminal | the text arrived |

### Root cause (terminal paste)

`src/hooks/useClipboardHistory.ts` called `invoke('paste_item', { id, shift_held })`. Tauri
reads camelCase keys, so it looked for `shiftHeld`, found nothing, and the `Option<bool>`
became `None`. No error is raised. Introduced in `c299fff`.

### Ideas that were tested and ruled out

* *Dropping the clipboard handle empties the clipboard.* True on a private X server with no
  clipboard manager (`Xvfb`), **false** on this desktop: GNOME Shell takes it over.
* *The extension is broken or incompatible.* It is not on the paste path.
* *Wayland blocks the injected keys.* uinput keys arrive.
* *Focus does not return after the popup hides.* It returned in every live check.

## What was changed

* `src/hooks/useClipboardHistory.ts`: send `shiftHeld`.
* `src-tauri/tests/ipc_args.rs` (new): checks every `invoke()` argument name in `src/`
  against the matching `#[tauri::command]`. It failed on the old code with exactly this
  mismatch and no other.

No debug logging was added: the existing log lines were enough.

## Tests

Run with a throwaway HOME, no session bus and in-memory GSettings.

| Run | Result |
|---|---|
| `cargo test` before | 124 passed, 1 failed |
| `cargo test` after | 125 passed, 1 failed |
| the failing test, alone, with the real HOME | 1 passed |
| `cargo fmt --check`, `cargo clippy --tests -D warnings` | clean |
| `npm run lint` (tsc + eslint) | clean |
| `vite build` (to the sandbox) | built; bundle sends `shiftHeld` |

The failure in both runs is `adaptive_dock::tests::test_is_adaptive_dock_installed`, which
requires that extension to be installed in HOME. CI does not run `cargo test`, so the new
test only protects you when run by hand.

## Fixed build checked end to end

**Not done.** The fix has not been seen working in a running app. What supports it: the live
failure above, the key Tauri reads (from `tauri-macros`), the new test failing before and
passing after, the built bundle sending `shiftHeld`, and Ctrl+Shift+V pasting into the same
terminal.

A test copy of the fixed app was built and tried (private bus, throwaway home, stub
`spawn-at`):

| Attempt (IST) | What happened |
|---|---|
| several | not started, you were using the machine |
| 11:15 | harness fault: the private bus tried to start desktop services on demand and the second launch hung for 15 s |
| 11:16 | not started, you were using the machine |
| after | on an isolated X server, with on-demand services off, the second launch forwarded correctly |

The command guard then blocked the step that would have updated and restarted the live
check (`heredoc.shell:analysis-bounds`). It was not worked around. It had also blocked one
earlier command containing a relative-path `rm -rf`; that command was rewritten to need no
deletion. The manual check below covers the same ground.

## Other bugs found (not fixed)

1. **Formatted (rich) text loses its formatting on paste.** After the handle is dropped only
   `text/plain` is left; `text/html` is gone. Observed on the real clipboard.
2. **Very large images never reach the clipboard, silently.** A 2880x1800 or larger noise
   image (over about 16 MB as PNG) reads back as 0 bytes while `set_image` reports success.
   `arboard` does not send in pieces (INCR). 1900x1500 noise (11 MB) works. A 1920x1080
   screenshot is below the limit.
3. **The target window is never saved on the Super+V path.** `show_tab` skips the save while
   `IPC_TAB_SWITCH_IN_PROGRESS` is set, which is always the case there. The journal had no
   `Saved target window` line at all. Paste relies on GNOME returning focus by itself,
   which worked in every check but would go wrong with another always-on-top window
   (reasoned, not observed).
4. **Emoji, symbol and kaomoji paste have no terminal option** (`paste_text` never receives
   `shiftHeld`). So they cannot paste into a terminal.
5. `deploy_extension.sh` copies to `/usr/share/...`, but the extension in use is under
   `~/.local/share/...`.

### Fix options for 1 and 2

* **A. Keep one clipboard handle for the life of the app.** The app then serves the data
  itself: `text/html` stays. Small change. It changes who owns the clipboard (quitting the
  app, other clipboard tools), so it needs live testing. Does not fix 2.
* **B. Write with `wl-copy` for large items** (as clipsync does for its B19). Fixes 2. One
  type per write, may flash a taskbar entry on GNOME.
* **C. Own X11 selection code with INCR**, using the `x11rb` crate already present. Fixes 1
  and 2, much more code.

Recommendation: A for formatting. Leave 2 until it matters; at least report an error.

## B21: marking Win11Clip's own clipboard writes

The brief mentions `St.Clipboard.set_content`; the extension does not use it. The app writes
the clipboard itself with `arboard`.

| Option | Works? | Notes |
|---|---|---|
| Extra clipboard type from `arboard` | only the KDE hint `x-kde-passwordManagerHint=secret` (seen on `Xvfb`) | No custom names. Means "secret", not "re-paste". |
| Any extra type, with the current write-then-drop | no | GNOME Shell keeps one type, so the marker is lost (shown with `text/html`; reasoned for the hint). |
| Own X11 selection owner with a custom type | yes, in principle | Marker travels with the data. Much more code; must keep ownership. |
| `St.Clipboard` / `Meta.SelectionSourceMemory` in the extension | one type only | Does not help; extension changes also need a new login. |
| **Side note: marker file or D-Bus signal "pasting this now"** | yes | Independent of clipboard types and of who owns the clipboard. |
| Tagging Win11Clip's own history entries | no | Other tools cannot see it. |

**Recommended: a marker file**, `$XDG_RUNTIME_DIR/win11clip/paste-marker.json`, mode 0600,
written *before* the clipboard write:
`{"time": ..., "kind": "text", "sha256": ...}` or
`{"time": ..., "kind": "image", "width": ..., "height": ..., "sha256_rgba": ...}`.
When clipsync sees a change, it ignores it if the marker is a few seconds old and matches.
Text is matched by hash. For images the PNG bytes differ after re-encoding, so match on
decoded pixels, or on size plus time if clipsync has no decoder. A hash of a short secret
can be guessed, hence the private, short-lived file. Nothing was implemented.

Aside: clipsync does not look at `x-kde-passwordManagerHint`, so it presumably also syncs
copies that password managers mark as secret. Worth checking in that project.

## Verified vs only reasoned

**Verified:** everything in the tables above.

**Not verified:**
* An image item selected in the real popup (search cannot pick out an image, and picking by
  position could have pasted one of your own items).
* Mouse clicks in the popup (only keyboard).
* Pasting into the Claude desktop app, Electron apps, or any of your own windows.
* Why you saw B20 in a non-terminal app, if you did. One possibility, not tested: clipsync's
  notes (its B19) record that `xclip` could leave this laptop's clipboard stuck after a
  large image, until that `xclip` process was killed; stopping the daemon does not
  necessarily kill it.

## Side effects on this machine

* The clipboard was overwritten many times with throwaway text and generated images.
* Your running Win11Clip recorded some of them in your history: entries `w11c-diag-...` and
  `zqjxvkwq`, a small blue-ish square, and several **noise images, some about 11 MB**.
  Delete them from the popup. With a 50-item limit they may have pushed out some of your
  oldest unpinned items.
* Test windows (GTK, terminal, Chrome with a throwaway profile) opened and closed.
* Keys were injected only while you were idle and only into windows of the tests.
* No extension, app, service or setting was changed or restarted. clipsync, the phone, the
  TV box and the gateway were not touched. clipsync's docs were read.
* Your real history, settings and clipboard contents were never read or copied. Checks
  compared against the throwaway values only.
* Gortex does not track this repo, so code was read with ordinary tools.
* Sandbox: `/tmp/w11c-sandbox.6BZCws` (your global rule's name rather than
  `win11clip-diag-sandbox`), removed at the end.

## Install the fix (by hand)

No logout is needed: no extension changed.

```bash
cd "/home/harsh/Documents/GITHUB PROJECTS/Win11Clip" && npm run tauri:build -- --bundles deb
```

```bash
sudo apt install --reinstall "/home/harsh/Documents/GITHUB PROJECTS/Win11Clip/src-tauri/target/release/bundle/deb/"win11clip_0.7.6_amd64.deb
```

Then choose Quit in the Win11Clip tray menu and start Win11Clip again. Check: open a
terminal, press Super+V, hold Shift and press Enter on a text item. It should appear.

## Revert

```bash
git -C "/home/harsh/Documents/GITHUB PROJECTS/Win11Clip" revert 0e678a4
```

Or drop the whole branch (nothing was pushed or merged):

```bash
git -C "/home/harsh/Documents/GITHUB PROJECTS/Win11Clip" switch master && git -C "/home/harsh/Documents/GITHUB PROJECTS/Win11Clip" branch -D fix/paste-diagnosis
```
