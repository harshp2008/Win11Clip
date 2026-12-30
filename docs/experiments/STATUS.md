# Status

Updated 2026-12-30 (send-ctrl).

Running list. Details: [2026-12-05-paste-diagnosis.md](2026-12-05-paste-diagnosis.md),
[2026-12-05-clipsync-ignore-next.md](2026-12-05-clipsync-ignore-next.md) and
[2026-12-24-emoji-clipsync.md](2026-12-24-emoji-clipsync.md) and
[2026-12-24-remove-bg-typing.md](2026-12-24-remove-bg-typing.md) and
[2026-12-24-cleanup.md](2026-12-24-cleanup.md) and
[2026-12-24-ux-round2.md](2026-12-24-ux-round2.md) and
[2026-12-25-layout-research.md](2026-12-25-layout-research.md) and
[2026-12-30-round3.md](2026-12-30-round3.md) and
[2026-12-30-send-ctrl.md](2026-12-30-send-ctrl.md).
Bug numbers are Win11Clip's own ("Win11Clip Bnn"); clipsync's list uses the same numbers for
other things.

## DONE

- [x] Mapped the paste path (app only; the extension is not on it)
- [x] Reproduced and fixed Shift+Click / Shift+Enter paste into terminals (`0e678a4`)
- [x] Test that checks frontend argument names against the Rust commands
- [x] B21 marker feasibility researched (not implemented)
- [x] Run `clipsync ignore-next` before every paste, with a setting (`d58d33c`). Checked with a
      real clipboard and phone through the code path, not from the installed app
- [x] 2026-12-24, branch `feat/emoji-clipsync` (not installed): the emoji, symbol and kaomoji
      pickers stay open after a paste (setting "Keep the picker open"); B24, B25, B28, B30
      fixed; nested GNOME Shell GUI harness with 17 paste-flow scenarios
- [x] 2026-12-24, same branch: clipsync status feed: image placeholder with failure state,
      the device each item came from, Send to devices (setting "Show clipsync activity");
      live check against a throwaway clipsync group (20 checks); B31 fixed
- [x] 2026-12-24 evening, same branch, after Harsh tried it: emoji pick still closed the popup
      on his desktop: B32 (a window without class or title, UScreen's `evdi_helper`, made the
      window list unreadable) fixed, with nested-shell scenarios that reproduce it; item buttons
      moved into a hover "…" menu, Ctrl+click sends to devices; "Close on Background Typing"
      removed (B29); `SingleMainWindow=true`; install script works through the MCP gateway
- [x] 2026-12-24 night, branch `cleanup/2026-12` (on `feat/emoji-clipsync`, not installed):
      cleanup with no behaviour change: dead code out (GIF picker, unused commands and functions, the
      Wayland position store, reqwest and the 43 crates only it used, 41 MB of unused pictures), `main.rs`,
      `shortcut_manager` and `focus_manager` split into folders, components grouped by tab,
      comments on every module and public item, [../ARCHITECTURE.md](../ARCHITECTURE.md); B33 fixed
- [x] 2026-12-25, branch `fix/ux-round2` (on `cleanup/2026-12`, not installed), after Harsh said
      the 87294193 build was not usable: fast emoji clicks keep the picker open (B34), the
      first frame after Super+V is the asked-for tab (B36, GitHub issue 5), row text ends
      before the controls column (B37), the scrollbar has its own gutter (B38, B39), the row
      menu flips and stays inside (B40), also on the first show after login (B41), install.sh logs out without killing processes (B35);
      Send-flow proposals with mockups ([../design/send-flow-2026-12.md](../design/send-flow-2026-12.md));
      real-session test instance ([../testing/real-session.md](../testing/real-session.md))
- [x] 2026-12-25, branch `docs/layout-research` (on `fix/ux-round2`, docs only): the Windows 11
      Win+V panel is 360 × 400 (max 360 × 418); layout spec for round 3: a 360 × 400 popup, image
      rows without the generic icon, a full-width thumbnail frame, the pixel size in the footer
      ([../design/layout-spec-2026-12.md](../design/layout-spec-2026-12.md))
- [x] 2026-12-30, branch `fix/round3` (on `fix/ux-round2`, includes `docs/layout-research`, not
      installed): emoji, symbol and kaomoji pastes no longer reach clipsync or stay on the
      clipboard (B44), Send to devices no longer swallows the next copy (B45); fast emoji clicks
      keep focus with the target during a burst (B46) and a late popup report no longer loses a
      pick (B48); a thin overlay scrollbar that grows on hover (B49, B50); the layout spec built:
      popup 360 × 400, image rows without the icon, a full-width frame, the size in the footer
      (B42), thumbnails (B43); the window list is read when a title holds an apostrophe (B51).
      Record: [2026-12-30-round3.md](2026-12-30-round3.md)
- [x] 2026-12-30, branch `feat/send-ctrl` (on `fix/round3`, not installed): Send flow B, hold
      Ctrl to send, as Harsh picked ("People rarely use the send feature so less space it takes
      on usually is better"): while clipsync runs and Ctrl is held, the hovered (or selected)
      row is outlined and tinted, its "…" shows a send icon, a click sends; the progress is the
      icon, the words ("Sent to Pixel") are in the bottom notice; no row moves (B53 fixed: a
      send moved the item to the top). Without clipsync nothing changes. Record:
      [2026-12-30-send-ctrl.md](2026-12-30-send-ctrl.md)

## TO-DO

- [ ] Install the round 3 build (`fix/round3`, sha256 in the round 3 record and the PR,
      `scripts/install-test-build.sh`) and try: an emoji pick with clipsync on (nothing reaches
      the phone, the clipboard is as before), fast emoji clicks, the scrollbar (thin, thicker on
      hover, drag it), image rows, the popup's size; keep-open picks while a window with an
      apostrophe in its title is open (B51)
- [ ] B47: a show while the app is still starting saves no target window (first pick closes the
      popup); B52: the emoji tab's first show after start painted 31 ms after the 300 ms fallback
- [ ] **Harsh's Win11Clip was not running at 03:07 on 25 Dec** (last seen 23:35, cause not
      found; the ux-round2 record says what was checked). Start it (`win11clip &`) or install
      the build below, whose third step starts it.
- [ ] (Superseded by the round 3 build, which includes it) the ux-round2 build
- [ ] Try the Send flow B build (`feat/send-ctrl`, sha256 in the send-ctrl record and the PR,
      `scripts/install-test-build.sh`): with clipsync running, hold Ctrl over an item, click;
      Ctrl+Enter; the "…" menu entry; then with clipsync stopped (`systemctl --user stop
      clipsync-daemon`, `start` afterwards): holding Ctrl shows nothing and a click pastes
- [ ] A rare single old frame on a show under heavy load (1 in 18 at load 7 to 12): find which
      reveal lets it through (ux-round2 record, To do); real-session `picks` scenario
- [ ] clipsync side: put the image announce on the status feed (`incoming` event, shape in the
      2026-12-24 record), so placeholders show for devices that confirm delivery
- [ ] Link `clipsync-cli` into `~/.local/bin/clipsync` (command in the ignore-next record)
- [ ] Delete the test entries from your clipboard history
- [ ] If a paste still fails: note the target app, text or image, and run
      `journalctl --user -b -t io.github.harshp2008.win11clip.desktop --no-pager -n 40`
      right away
- [ ] B21: a paste marker file is no longer needed for clipsync; decide whether to drop it
- [ ] Keep formatting when pasting rich text
- [ ] Report an error (or send in pieces) for images over about 16 MB
- [ ] Run `cargo test` and the GUI harness in CI

## BUGS

| # | State | Bug |
|---|---|---|
| B20 | partly fixed | "Paste does not paste". Terminal case fixed; no failure reproduced in GUI apps |
| B21 | fixed in `d58d33c`, not installed | Win11Clip's re-set of an old item looks like a new copy to clipsync |
| B22 | open | Rich text loses formatting after paste (only `text/plain` survives) |
| B23 | open | Images over about 16 MB silently never reach the clipboard |
| B24 | fixed in `ef49934`, not installed | Target window never saved on the Super+V path |
| B25 | fixed by B24, not installed | Emoji, symbol and kaomoji cannot paste into terminals |
| B26 | open | `scripts/deploy-extension.sh` (was `deploy_extension.sh` at the root) copies to a different path than the one in use |
| B27 | open | `test_is_adaptive_dock_installed` depends on the machine |
| B28 | fixed in `bb36abb`, not installed | Super+V while a picker is open: Enter does not paste the first item |
| B29 | closed: removed at Harsh's request (2026-12-24, this branch) | Setting "Close on Background Typing" was read nowhere (did nothing) |
| B30 | fixed in `c32934f`, not installed | Clicking another window does not close the popup once the pointer was over it |
| B31 | fixed in `ce835f1` for Send to devices | Without a clipboard manager (bare X11) an item Win11Clip writes is gone when its arboard handle drops; GNOME is not affected. Paste itself not changed |
| B32 | fixed in `f5c8c3b`, not installed | A window without class or title (UScreen's `evdi_helper`) made window-calls' list unreadable: emoji picks closed the popup, click-away and target saving failed |
| B33 | fixed in `eeebaae` (scripts only) | `install.sh` waited for old AppImages with `pgrep -f`, which matches any process whose command line mentions the name; `killall` in `install.sh` and `make install` matched by process name. Now exact executable only; `scripts/test-stop-app-exact.sh` |
| B34 | fixed in `8449f4d`, not installed | Fast emoji clicks (faster than about one per 150 ms) closed the kept-open picker: overlapping pastes fought over the focus, and a failed one fell back to the ordinary paste, which hides the popup. Now queued and merged, retried, never closing while keep-open is on |
| B35 | fixed in `23ef506` (scripts only) | `install.sh`'s "Log out now" fell back to `pkill -KILL -u $USER`, killing every process of the user; now gnome-session-quit, else `loginctl terminate-session` of the graphical session only, else instructions |
| B36 | fixed in `edbea15`, not installed | Super+V showed the previous tab for 2 to 6 frames (GitHub issue 5): GTK shows WebKit's last frame from before the hide, and spawn-at turns off the map animation that hid it. Since 0.7.5 at least; PR #4 only ordered show after the tab apply |
| B37 | fixed in `ed78532`, not installed | Row text ran under the "…" button and the scrollbar on rows that were not hovered, long single words too |
| B38 | fixed in `02639f6`, not installed | The list's scrollbar was WebKitGTK's overlay scrollbar (`scrollbar-width` disabled the styled one) and grew over the rows on hover and drag |
| B39 | fixed in `cba8d24`, not installed | Dark theme: the styled scrollbar's thumb was the light theme's black one, invisible at rest (WebKit does not restyle a scrollbar on an ancestor's class change) |
| B41 | fixed in `e8c68da`, not installed | The first Super+V or Super+. after a background start (login) still showed the old tab for 2 to 3 frames: the start maps the popup for a moment, and that map's 300 ms fallback made the hidden content visible. Found by the real-session test; `first_show_after_start` 0/4 before, 27/30 after (a rare single old frame under load is open; see the record) |
| B40 | fixed in `bbc2d13`, not installed | The row menu could run past the panel's bottom edge: flip only moved it to end at its anchor and was measured once, before "Send to devices" could appear |
| B42 | fixed in `7fea5d7`, not installed | An image row's `w×h` badge is placed on the content column, not on the picture, so it floats in empty space when the picture is narrower than the row; the row also shows a generic image icon. Now no icon, the size in the footer |
| B43 | fixed in `8a86554`, not installed | Every image row decodes the full-size PNG data URL; there is no thumbnail (linked to B23). Now a 548 × 192 thumbnail, old items backfilled |
| B44 | fixed in `3c3ea05`, `89835a9`, not installed | Emoji, symbol and kaomoji pastes reached clipsync (the `ignore-next` CLI took 62–78 ms to start inside a 150 ms budget, so it armed after the write) and the pick stayed on the clipboard. Now `ignore-next` over the control socket before the write, and the clipboard is put back |
| B45 | fixed in `3c3ea05`, not installed | Send to devices armed `ignore-next` and left it armed: the next copy within 3 s was not synced |
| B46 | fixed in `23dbb07`, not installed | Fast emoji clicks lagged and showed only at the end: each pick did a full focus round trip (~190 ms), faster clicks interrupted it and the quiet merge put everything at the end |
| B47 | open | A show while the app is still starting saves no target window: the first pick is an ordinary paste and the popup closes (GUI tests that click right after the start) |
| B48 | fixed in `23dbb07`, not installed | The popup's "keys reached me" report came after the 80 ms wait and the pick was lost |
| B49 | fixed in `67531ce`, not installed | The scrollbar was a fixed 6 px classic bar; now a thin overlay bar that grows on hover, never over the rows |
| B50 | fixed in `67531ce`, not installed | A press within 5 px of the popup's edge starts tao's resize and takes the pointer; the scrollbar sat there, so a drag on it did nothing |
| B51 | fixed in `797e2c4`, not installed | A window title with an apostrophe (a Steam game on Harsh's desktop) made gdbus print the window list in double quotes with `\"`; it was not read, so keep-open pastes found no target or popup |
| B52 | open | The emoji tab's first show after start was revealed by the 300 ms fallback (painted at 332 ms) on the real session, 1 of 16 shows |
| B53 | fixed in `1bd0674`, not installed | Send to devices moved the item to the top of the list (as a paste does) while the popup stayed open, so every row under the pointer moved and a second Ctrl+click landed on another item |
| B54 | fixed in `1bd0674` (never shipped) | Send flow B's first build: WebKitGTK gives the keyup of Ctrl itself `ctrlKey: true`, so releasing Ctrl did not end send mode until the popup lost focus |
