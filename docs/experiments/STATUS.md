# Status

Running list. Details: [2026-12-05-paste-diagnosis.md](2026-12-05-paste-diagnosis.md) and
[2026-12-05-clipsync-ignore-next.md](2026-12-05-clipsync-ignore-next.md).
Bug numbers here follow the paste-diagnosis brief; clipsync's own list uses B20 for
something else.

## DONE

- [x] UX audit of the popup, wizard, settings and command line, 24 Dec 2026
      ([findings](../ux-audit-2026-12-24.md), [run](2026-12-24-ux-audit.md)); nothing fixed yet
- [x] Mapped the paste path (app only; the extension is not on it)
- [x] Reproduced and fixed Shift+Click / Shift+Enter paste into terminals (`0e678a4`)
- [x] Test that checks frontend argument names against the Rust commands
- [x] B21 marker feasibility researched (not implemented)
- [x] Run `clipsync ignore-next` before every paste, with a setting (`d58d33c`). Checked with a
      real clipboard and phone through the code path, not from the installed app

## TO-DO

- [ ] Install the new build and try it (steps in the records): terminal paste, and that pasting
      an older item does not reach the phone. Neither seen yet in the installed app
- [ ] Link `clipsync-cli` into `~/.local/bin/clipsync` (command in the ignore-next record)
- [ ] Delete the test entries from your clipboard history
- [ ] If a paste still fails: note the target app, text or image, and run
      `journalctl --user -b -t io.github.harshp2008.win11clip.desktop --no-pager -n 40`
      right away
- [ ] B21: a paste marker file is no longer needed for clipsync; decide whether to drop it
- [ ] Keep formatting when pasting rich text
- [ ] Report an error (or send in pieces) for images over about 16 MB
- [ ] Save the target window on the Super+V path
- [ ] Run `cargo test` in CI

## BUGS

| # | State | Bug |
|---|---|---|
| B20 | partly fixed | "Paste does not paste". Terminal case fixed; no failure reproduced in GUI apps |
| B21 | fixed in `d58d33c`, not installed | Win11Clip's re-set of an old item looks like a new copy to clipsync |
| B22 | open | Rich text loses formatting after paste (only `text/plain` survives) |
| B23 | open | Images over about 16 MB silently never reach the clipboard |
| B24 | open | Target window never saved on the Super+V path |
| B25 | open | Emoji, symbol and kaomoji cannot paste into terminals |
| B26 | open | `deploy_extension.sh` copies to a different path than the one in use |
| B27 | open | `test_is_adaptive_dock_installed` depends on the machine |
| B28 | open | Setup wizard says "all set, press Super+V" after the shortcut step was skipped |
| B29 | open | "Auto-Fix Conflicts" text promises a commented config and a backup; on GNOME it runs `gsettings` and makes neither |
| B30 | open | "Clear All" erases every unpinned item on one click, with no undo |
