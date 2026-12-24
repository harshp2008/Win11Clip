# Status

Updated 2026-12-24.

Running list. Details: [2026-12-05-paste-diagnosis.md](2026-12-05-paste-diagnosis.md),
[2026-12-05-clipsync-ignore-next.md](2026-12-05-clipsync-ignore-next.md) and
[2026-12-24-emoji-clipsync.md](2026-12-24-emoji-clipsync.md) and
[2026-12-24-remove-bg-typing.md](2026-12-24-remove-bg-typing.md) and
[2026-12-24-cleanup.md](2026-12-24-cleanup.md).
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

## TO-DO

- [ ] Install the 2026-12-24 evening build (`87294193…`, `scripts/install-test-build.sh`,
      [docs/install-test-build.md](../install-test-build.md)) and try: several emojis in a row
      with UScreen running, Super+V while a picker is open then Enter, clicking another window,
      the "…" menu and right-click, Ctrl+click / Ctrl+Enter to send, an image from the phone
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
