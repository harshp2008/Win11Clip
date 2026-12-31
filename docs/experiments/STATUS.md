# Status

Updated 2026-12-31 (incoming tiles and optional clipsync).

**What runs on Harsh's laptop** (checked 31 Dec, 01:30 IST, and again at 20:40 IST: same sha256): the `win11clip` 0.7.6 package
(dpkg, 6 Dec) with its binary replaced on 30 Dec 13:44 by the `feat/send-ctrl` build
(`/usr/bin/win11clip-bin` sha256 `669972a1…`, the send-ctrl record's build;
`scripts/install-test-build.sh`, backup `20261230-134417`). So every fix up to `feat/send-ctrl`
is installed, whatever the older records say. `fix/big-images` is not.

Running list. Details: [2026-12-05-paste-diagnosis.md](2026-12-05-paste-diagnosis.md),
[2026-12-05-clipsync-ignore-next.md](2026-12-05-clipsync-ignore-next.md) and
[2026-12-24-emoji-clipsync.md](2026-12-24-emoji-clipsync.md) and
[2026-12-24-remove-bg-typing.md](2026-12-24-remove-bg-typing.md) and
[2026-12-24-cleanup.md](2026-12-24-cleanup.md) and
[2026-12-24-ux-round2.md](2026-12-24-ux-round2.md) and
[2026-12-30-incoming-tile.md](2026-12-30-incoming-tile.md) and
[2026-12-25-layout-research.md](2026-12-25-layout-research.md) and
[2026-12-30-round3.md](2026-12-30-round3.md) and
[2026-12-30-send-ctrl.md](2026-12-30-send-ctrl.md) and
[2026-12-31-big-images.md](2026-12-31-big-images.md) and
[2026-12-31-small-bugs.md](2026-12-31-small-bugs.md) and
[2026-12-31-incoming-tiles.md](2026-12-31-incoming-tiles.md).
Bug numbers are Win11Clip's own ("Win11Clip Bnn"); clipsync's list uses the same numbers for
other things.

## DONE

- [x] 2026-12-30, branch `feat/incoming-signal` (from `fix/ux-round2`, not installed): the
      loading tile follows clipsync's `incoming` entries; `--slow` live check with a 5.9 MB
      image (tile within 1 s, replaced by the image)

- [x] Mapped the paste path (app only; the extension is not on it)
- [x] Reproduced and fixed Shift+Click / Shift+Enter paste into terminals (`0e678a4`)
- [x] Test that checks frontend argument names against the Rust commands
- [x] B21 marker feasibility researched (not implemented)
- [x] Run `clipsync ignore-next` before every paste, with a setting (`d58d33c`). Checked with a
      real clipboard and phone through the code path, not from the installed app
- [x] 2026-12-24, branch `feat/emoji-clipsync`: the emoji, symbol and kaomoji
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
- [x] 2026-12-24 night, branch `cleanup/2026-12` (on `feat/emoji-clipsync`):
      cleanup with no behaviour change: dead code out (GIF picker, unused commands and functions, the
      Wayland position store, reqwest and the 43 crates only it used, 41 MB of unused pictures), `main.rs`,
      `shortcut_manager` and `focus_manager` split into folders, components grouped by tab,
      comments on every module and public item, [../ARCHITECTURE.md](../ARCHITECTURE.md); B33 fixed
- [x] 2026-12-25, branch `fix/ux-round2` (on `cleanup/2026-12`), after Harsh said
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
- [x] 2026-12-30, branch `fix/round3` (on `fix/ux-round2`, includes `docs/layout-research`): emoji, symbol and kaomoji pastes no longer reach clipsync or stay on the
      clipboard (B44), Send to devices no longer swallows the next copy (B45); fast emoji clicks
      keep focus with the target during a burst (B46) and a late popup report no longer loses a
      pick (B48); a thin overlay scrollbar that grows on hover (B49, B50); the layout spec built:
      popup 360 × 400, image rows without the icon, a full-width frame, the size in the footer
      (B42), thumbnails (B43); the window list is read when a title holds an apostrophe (B51).
      Record: [2026-12-30-round3.md](2026-12-30-round3.md)
- [x] 2026-12-30, branch `feat/send-ctrl` (on `fix/round3`): Send flow B, hold
      Ctrl to send, as Harsh picked ("People rarely use the send feature so less space it takes
      on usually is better"): while clipsync runs and Ctrl is held, the hovered (or selected)
      row is outlined and tinted, its "…" shows a send icon, a click sends; the progress is the
      icon, the words ("Sent to Pixel") are in the bottom notice; no row moves (B53 fixed: a
      send moved the item to the top). Without clipsync nothing changes. Record:
      [2026-12-30-send-ctrl.md](2026-12-30-send-ctrl.md)
- [x] 2026-12-31, branch `fix/big-images` (on `feat/send-ctrl`, not installed): history pictures
      are files (`images/`), not base64 in memory and `history.json` (B59); pictures over 16 MB
      reach the clipboard (B23); only offered formats are read, and a picture once per copy
      (B60); a failed paste says why (B61); the history is written atomically and a damaged one
      is kept (B62); the Super+V helper no longer loads it (B63). With 40 MB and 10 MB pictures
      the peak (PSS, whole process tree) went from 2115 MB to 475 MB. Record:
      [2026-12-31-big-images.md](2026-12-31-big-images.md)
- [x] 2026-12-31, branch `fix/small-bugs-ci` (on `fix/big-images`, PR #27, not installed): the
      extension deploy script writes the copy GNOME loads (B26); the Adaptive Dock test no
      longer depends on the machine (B27); setting "Keep formatting when pasting", with rich
      text proven to arrive through GNOME (B22); regression checks for B24 and B25; CI runs the
      Rust, frontend and deploy script tests, also on stacked pull requests. Record:
      [2026-12-31-small-bugs.md](2026-12-31-small-bugs.md)
- [x] 2026-12-31, branch `feat/incoming-tiles` (on `fix/small-bugs-ci`, with
      `feat/incoming-signal` merged in; not installed): placeholders for images on their way sit
      where each image will land, in the sender's order (several, two senders), and the image
      takes the tile's exact place without moving the rows around it (B75, B76, B78); failed and
      timed-out tiles say why and close with ×; a click on a tile does nothing; never saved.
      clipsync is optional: no log line or command at each paste without it (B73, B74); Settings
      links to a running clipsync in one click, starts an installed one, or offers its setup
      guide after a confirm; Unlink is one click; not linked means no contact. The whole suite
      in every clipsync state: `scripts/test-suite.sh`, results on disk as they come, resumable.
      Draft PR #29. Record: [2026-12-31-incoming-tiles.md](2026-12-31-incoming-tiles.md)

## TO-DO

- [ ] Try the incoming-tiles build (`feat/incoming-tiles`): needs clipsync-lab PR #15 running
      for the tiles (clipsync's `main` has no `incoming` feed). Copy two or three images on the
      phone quickly and open Win+V; open Settings → clipsync and try Unlink and Connect. Steps:
      the record's "Trying it"

- [ ] Try the big-images build (`fix/big-images`): paste a large screenshot, copy one with a
      screenshot tool, and look at the history once (old pictures move to
      `~/.local/share/win11clip/images/`; the old file stays as `history.json.before-images`)

- [ ] Try by hand what the installed build changed: an emoji pick with clipsync on (nothing
      reaches the phone, the clipboard is as before), fast emoji clicks, the scrollbar, image
      rows, the popup's size, keep-open picks while a window with an apostrophe in its title is
      open (B51), and hold Ctrl over an item and click (Send flow B), with clipsync running and
      stopped
- [ ] B47: a show while the app is still starting saves no target window (first pick closes the
      popup); B52: the emoji tab's first show after start painted 31 ms after the 300 ms fallback
- [ ] **Harsh's Win11Clip was not running at 03:07 on 25 Dec** (last seen 23:35, cause not
      found; the ux-round2 record says what was checked). Start it (`win11clip &`) or install
      the build below, whose third step starts it.
- [ ] (Superseded by the round 3 build, which includes it) the ux-round2 build
- [ ] A rare single old frame on a show under heavy load (1 in 18 at load 7 to 12): find which
      reveal lets it through (ux-round2 record, To do); real-session `picks` scenario
- [ ] Review and merge clipsync-lab PR #15 (`clipsync-incoming-status`, the `incoming` feed; it
      contains clipsync's PR #6 and #4). This repo's `feat/incoming-signal` (PR #23) is merged
      into `feat/incoming-tiles`, so PR #23 can be closed once the tiles PR is merged
- [ ] Link `clipsync-cli` into `~/.local/bin/clipsync` (command in the ignore-next record)
- [ ] Delete the test entries from your clipboard history
- [ ] If a paste still fails: note the target app, text or image, and run
      `journalctl --user -b -t io.github.harshp2008.win11clip.desktop --no-pager -n 40`
      right away
- [ ] B21: a paste marker file is no longer needed for clipsync; decide whether to drop it
- [ ] Try rich text once on your desktop with a build from `fix/small-bugs-ci` (steps in the
      small-bugs record)
- [ ] Text over about 16 MB still cannot be written to the clipboard on X11 and GNOME (arboard;
      the own INCR owner of `x11_image.rs` could serve text too)
- [ ] Intermittent GUI scenarios: of three full `flows.py` runs on 31 Dec, one failed
      `emoji_multi`, one `tab_first_frame`, the third passed 44 of 44; each of the two passed
      alone (3 of 3; 4 of 4, also on the base build)
- [ ] Run the GUI harness and the other `scripts/test-*.sh` in CI

## BUGS

| # | State | Bug |
|---|---|---|
| B20 | partly fixed | "Paste does not paste". Terminal case fixed; no failure reproduced in GUI apps |
| B21 | fixed in `d58d33c` | Win11Clip's re-set of an old item looks like a new copy to clipsync |
| B22 | fixed by `89835a9`, proven and made a setting in `9312bfc`, not installed | Rich text loses formatting after paste (only `text/plain` survives) |
| B23 | fixed in `3620858`, `687c960`, not installed | Images over about 16 MB silently never reached the clipboard: arboard writes in one X request. Now an own selection owner with INCR |
| B24 | fixed in `ef49934` | Target window never saved on the Super+V path |
| B25 | fixed by B24 | Emoji, symbol and kaomoji cannot paste into terminals |
| B26 | fixed in `86066be` | `scripts/deploy-extension.sh` (was `deploy_extension.sh` at the root) copies to a different path than the one in use |
| B27 | fixed in `ccdc7e0` | `test_is_adaptive_dock_installed` depends on the machine |
| B28 | fixed in `bb36abb` | Super+V while a picker is open: Enter does not paste the first item |
| B29 | closed: removed at Harsh's request (2026-12-24, this branch) | Setting "Close on Background Typing" was read nowhere (did nothing) |
| B30 | fixed in `c32934f` | Clicking another window does not close the popup once the pointer was over it |
| B31 | fixed in `ce835f1` for Send to devices | Without a clipboard manager (bare X11) an item Win11Clip writes is gone when its arboard handle drops; GNOME is not affected. Paste itself not changed |
| B32 | fixed in `f5c8c3b` | A window without class or title (UScreen's `evdi_helper`) made window-calls' list unreadable: emoji picks closed the popup, click-away and target saving failed |
| B33 | fixed in `eeebaae` (scripts only) | `install.sh` waited for old AppImages with `pgrep -f`, which matches any process whose command line mentions the name; `killall` in `install.sh` and `make install` matched by process name. Now exact executable only; `scripts/test-stop-app-exact.sh` |
| B34 | fixed in `8449f4d` | Fast emoji clicks (faster than about one per 150 ms) closed the kept-open picker: overlapping pastes fought over the focus, and a failed one fell back to the ordinary paste, which hides the popup. Now queued and merged, retried, never closing while keep-open is on |
| B35 | fixed in `23ef506` (scripts only) | `install.sh`'s "Log out now" fell back to `pkill -KILL -u $USER`, killing every process of the user; now gnome-session-quit, else `loginctl terminate-session` of the graphical session only, else instructions |
| B36 | fixed in `edbea15` | Super+V showed the previous tab for 2 to 6 frames (GitHub issue 5): GTK shows WebKit's last frame from before the hide, and spawn-at turns off the map animation that hid it. Since 0.7.5 at least; PR #4 only ordered show after the tab apply |
| B37 | fixed in `ed78532` | Row text ran under the "…" button and the scrollbar on rows that were not hovered, long single words too |
| B38 | fixed in `02639f6` | The list's scrollbar was WebKitGTK's overlay scrollbar (`scrollbar-width` disabled the styled one) and grew over the rows on hover and drag |
| B39 | fixed in `cba8d24` | Dark theme: the styled scrollbar's thumb was the light theme's black one, invisible at rest (WebKit does not restyle a scrollbar on an ancestor's class change) |
| B41 | fixed in `e8c68da` | The first Super+V or Super+. after a background start (login) still showed the old tab for 2 to 3 frames: the start maps the popup for a moment, and that map's 300 ms fallback made the hidden content visible. Found by the real-session test; `first_show_after_start` 0/4 before, 27/30 after (a rare single old frame under load is open; see the record) |
| B40 | fixed in `bbc2d13` | The row menu could run past the panel's bottom edge: flip only moved it to end at its anchor and was measured once, before "Send to devices" could appear |
| B42 | fixed in `7fea5d7` | An image row's `w×h` badge is placed on the content column, not on the picture, so it floats in empty space when the picture is narrower than the row; the row also shows a generic image icon. Now no icon, the size in the footer |
| B43 | fixed in `8a86554` | Every image row decodes the full-size PNG data URL; there is no thumbnail (linked to B23). Now a 548 × 192 thumbnail, old items backfilled |
| B44 | fixed in `3c3ea05`, `89835a9` | Emoji, symbol and kaomoji pastes reached clipsync (the `ignore-next` CLI took 62–78 ms to start inside a 150 ms budget, so it armed after the write) and the pick stayed on the clipboard. Now `ignore-next` over the control socket before the write, and the clipboard is put back |
| B45 | fixed in `3c3ea05` | Send to devices armed `ignore-next` and left it armed: the next copy within 3 s was not synced |
| B46 | fixed in `23dbb07` | Fast emoji clicks lagged and showed only at the end: each pick did a full focus round trip (~190 ms), faster clicks interrupted it and the quiet merge put everything at the end |
| B47 | open | A show while the app is still starting saves no target window: the first pick is an ordinary paste and the popup closes (GUI tests that click right after the start) |
| B48 | fixed in `23dbb07` | The popup's "keys reached me" report came after the 80 ms wait and the pick was lost |
| B49 | fixed in `67531ce` | The scrollbar was a fixed 6 px classic bar; now a thin overlay bar that grows on hover, never over the rows |
| B50 | fixed in `67531ce` | A press within 5 px of the popup's edge starts tao's resize and takes the pointer; the scrollbar sat there, so a drag on it did nothing |
| B51 | fixed in `797e2c4` | A window title with an apostrophe (a Steam game on Harsh's desktop) made gdbus print the window list in double quotes with `\"`; it was not read, so keep-open pastes found no target or popup |
| B52 | open | The emoji tab's first show after start was revealed by the 300 ms fallback (painted at 332 ms) on the real session, 1 of 16 shows |
| B53 | fixed in `1bd0674` | Send to devices moved the item to the top of the list (as a paste does) while the popup stayed open, so every row under the pointer moved and a second Ctrl+click landed on another item |
| B54 | fixed in `1bd0674` (never shipped) | Send flow B's first build: WebKitGTK gives the keyup of Ctrl itself `ctrlKey: true`, so releasing Ctrl did not end send mode until the popup lost focus |
| B59 | fixed in `687c960`, `742565b`, not installed | Every picture was base64 PNG in memory, in `history.json` and in every message to the popup: the app was killed at an 863 MB peak with 40 MB and 10 MB entries. Now files, loaded when shown |
| B60 | fixed in `656a7e0`, not installed | A picture of a few MB copied by `xclip` never entered the history and then pasted nowhere: the app asked for text first, which left `xclip` answering nobody |
| B61 | fixed in `1e4ce71`, not installed | A paste from the popup that failed did nothing and said nothing |
| B62 | fixed in `687c960`, not installed | `history.json` was rewritten in place, and a damaged one was overwritten by an empty history |
| B63 | fixed in `687c960`, not installed | The second instance that Super+V starts read and parsed the whole history |
| B64 | fixed on `fix/small-bugs-ci`, not installed | Settings switches next to a long description were squashed, the knob outside the track |
| B65 to B72 | see `docs/feature-plans-2026-12` (PR #28) | Settings-page bugs found by the feature plans, listed on that branch |
| B73 | fixed in `e5e998c` (its message says B65), not installed | With clipsync stopped and its socket file left behind, every paste logged `ignore-next not confirmed (NotStarted)`; now once until clipsync answers again |
| B74 | fixed in `e5e998c` (its message says B66), not installed | With clipsync installed but stopped (no socket), every paste first ran the `clipsync` command (about 70 ms, then exit 2); it is no longer run unless configured by hand |
| B75 | fixed in `e597f09`, not installed | A tile that moved from sending to forwarding kept saying "sending": a new phase did not count as a change |
| B76 | fixed in `643735c`, not installed | When an image landed the rows below moved up one row and back: the tile went before the image was in the history |
| B78 | fixed in `ff9b75e`, not installed | A new clipboard item sent a scrolled history back to the top: every `clipboard-changed` refetch showed the loading spinner, so the list was made again |
| B79 | open, intermittent | GUI scenario `big_image_copy`: a picture over 16 MB copied with `xclip` did not reach the history within 30 s in 2 of 9 runs (incoming-tiles record) |
| B80 | open, small | `win11clip-bin --version` opens an X11 clipboard handle before printing; without a display it waits for the X11 timeout first |
