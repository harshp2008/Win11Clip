# Trying a test build in place of the installed Win11Clip

`scripts/install-test-build.sh` swaps a build from this checkout in for the binary of the
installed `.deb`, after saving the installed one, and leaves a one-line revert. Nothing runs it
automatically.

```bash
npm run build && (cd src-tauri && cargo build --release)
scripts/install-test-build.sh --dry-run     # shows every step, changes nothing
scripts/install-test-build.sh               # asks for sudo once, for /usr/bin
```

**Undo, one line:**

```bash
~/.local/share/win11clip-backups/latest/revert.sh
```

## What it does

1. Checks the build (`src-tauri/target/release/win11clip-bin`, or `--binary PATH`) runs
   (`--version`) and differs from `/usr/bin/win11clip-bin`.
2. Saves into `~/.local/share/win11clip-backups/<date-time>/`: the installed binary, your
   `user_settings.json` and your `history.json` (copies; they stay on this computer). Writes
   `revert.sh` there and points `~/.local/share/win11clip-backups/latest` at that folder.
3. Stops the running Win11Clip, installs the build as `/usr/bin/win11clip-bin` (`sudo
   install`), and starts `win11clip` again.

`revert.sh` stops Win11Clip, puts the saved binary back and starts it again. It does not touch
settings or history: the installed 0.7.6 reads the newer files (it ignores the new keys
`keep_open_after_picker_paste`, `show_clipsync_activity` and the items' `source`); the saved
copies are there if you want them back.

## Not changed

The Super+V and Super+. shortcuts, the GNOME extensions, the udev rule, the `win11clip`
wrapper, the `.desktop` files. Installing a package later (`apt`, `dpkg -i`, the installer)
replaces the binary as usual.

## After installing the 2026-12-24 build, try

- Super+. and click three emojis: all three land, the picker stays open; Esc closes it.
- With the emoji picker open, Super+V, then Enter: the first history item pastes.
- Open Super+V, move the pointer over it, click another window: the popup closes.
- Shift+click an emoji with a terminal focused: it pastes.
- With clipsync running: copy on the phone; the item shows "from <phone>". Hover an item and
  press its paper-plane button (or Ctrl+Enter): the phone gets it.
- Settings → "Keep the picker open" off: a picked emoji closes the popup, as in 0.7.6.
