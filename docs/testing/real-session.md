# Real-session tests

`scripts/real-session/run.py` runs a **separate test instance** of Win11Clip on the real GNOME
session (the real compositor, the real spawn-at, the real window-calls extension, the real
windows such as the UScreen monitor's), next to the installed app and without touching it.

    scripts/real-session/run.py [--variant BIN] [--keep] [--idle-min 300] [reveal] [picks] [layout] [send]

| Scenario | Checks | ux-round2 item |
|---|---|---|
| `reveal` | 8 shows through spawn-at, alternating emoji and clipboard: each is revealed by the page's first painted frame (`content opacity 1 (page painted)`), less than 300 ms after the map, never by the fallback; the tab was applied before the show | 3 |
| `picks` | the emoji picker kept open, his settings: 3 × 20 clicks at 50–100 ms and 3 × 50 clicks at 30 ms on one emoji. Every pick pasted (the log's `Pasted (N chars)` adds up), one Ctrl+F24 per paste in the target, nothing given up or pasted the ordinary way, the popup still open and focused | 1 |
| `layout` | dark and light: no text in the rows' last 40 px; Shift+F10 on the last row places the whole menu inside the popup; the pointer on the scrollbar changes nothing left of the rows | 2, 4, 6 |
| `send` | Send flow B (2026-12-30). clipsync running (a fake control socket in the sandbox, set as `CLIPSYNC_CONTROL_SOCKET`; never the real one), dark and light: holding Ctrl (the test's own keyboard) puts the cue on the hovered row and changes only that row; a click sends once, the notice names the phone, the popup stays open and focused; releasing Ctrl hides the cue. clipsync stopped (a socket nothing listens on) and absent: no cue, the click pastes (the popup hides), nothing fails | send-ctrl |

What it cannot do on the real session: capture the first composited frames of a show (that needs
the nested shell's test extension, `flows.py tab_first_frame`), check the order of pasted emojis
(nothing is pasted: the variant has no clipboard writes), or right-click and "…" clicks on a
menu (only Shift+F10; the pointer is used for emoji clicks and the scrollbar only).

## Why it cannot touch the real things

- **The variant** (`variant.py`, applied to a copy of the tree, built in the sandbox): its own
  app id `io.github.harshp2008.win11clip.rstest`, name and command (single instance, spawn-at
  `-c` and window lookups never meet the installed app); no clipboard writes (text, HTML,
  image) and no clipboard watcher (nothing reaches clipsync, his devices or his history);
  Ctrl+F24 instead of Ctrl+V (a paste in a wrong window does nothing); no autostart, Adaptive
  Dock or spawn-at update.
- **A private session bus** (`dbus-daemon` in the sandbox): single instance, tray, portals,
  settings (`GSETTINGS_BACKEND=memory`, a temporary `XDG_CONFIG_HOME`) stay in it. The only way
  out is `gdbus-shim.py`: window-calls `List`, `Details`, `GetFrameRect` and, only for windows of
  the test's own processes, `Activate` and `Move`. Everything else is refused and logged.
  `gsettings`, `gnome-extensions`, `pkexec`, `notify-send`, `xdotool`, `xfconf-query`,
  `spawn-at`, `dconf`, `systemctl`, `wl-copy`/`wl-paste`, `xclip`, `xsel` are stubs that fail.
- **A temporary HOME and XDG_RUNTIME_DIR**, `DISPLAY` unset (no X11 clipboard), started with
  `env -i` (nothing of the session's environment comes through). The windows go to the real
  Wayland display.
- **Its own window** to paste into (`target_keys.py`, records keys and pointer motion).
- **Its own input devices** (uinput: an absolute pointer and a keyboard), only aimed at its own
  windows. The pointer is calibrated on the target first (the target must see it where it was
  sent), or nothing is clicked.
- **It does not run while the laptop is in use**: it starts only after `--idle-min` seconds
  (default 300) without input and with the screen unlocked, and stops if the focus goes to a
  window that is not the test's or the screen locks. At the end the window that had the focus
  gets it back. Everything it started is stopped; the sandbox is removed (after a `findmnt`
  check) unless `--keep`.

It never changes shortcuts, settings, the display layout, extensions, or the installed app, and
never writes the clipboard. Results: `scripts/real-session/last-results.json` (not committed).

## Runs on 25 Dec 2026 (main laptop, nobody at it)

| Run | Result |
|---|---|
| 02:39, 03:04 | skipped: the laptop was in use (the idle check also misread `uint64` then) |
| 03:05 | 8/18: every gdbus call of the instance failed (an unquoted path with a space), so no paste target was saved; the menu check wanted 3 entries; WebKit kept a row's hover "…" in the shots |
| 03:13 | 33/48. **Found B41**: the background start's brief map made the hidden content visible, so the first show had no wait; emoji shows came by the 300 ms fallback. Picks: see below |
| 03:41 (B41 fixed, `reveal layout`) | **24/24**: 16/16 shows revealed by the page's painted frame within 300 ms, the tab applied first; dark and light: row text clear of the controls column, the Shift+F10 menu whole inside the popup, the scrollbar hovered changes nothing over the rows |

`picks` does not work yet on the real session: the target window saw none of the Ctrl+F24
keys (it records key events; F24 may not reach a GTK window through his keymap), and only 8
of the first 20 clicks became picks, none of the later bursts (the picker's recent row appears
after the first picks and moves the grid under the fixed click point). The fast-click fix is
checked in the nested shell (`emoji_rapid_*`, 20/20 with all his extensions). Next: count
picks from the app's log instead of the target's keys, and click the grid's first emoji where
the page says it is.

The window-calls calls the instance made in the last run: `List` 30, `Activate` 10 (its own
windows), refused: 69 calls outside window-calls (the bridge's `ForcePin`) and 20 `MakeAbove`.
The real session's GNOME Shell logged "already disposed" warnings from spawn-at's
`cloak.js:113` when a test popup went away (spawn-at, not Win11Clip; harmless).

Before a run, also check that no other run is driving the desktop (screenshots, scrcpy): the
idle check sees only real input.
