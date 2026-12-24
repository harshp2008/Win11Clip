# Trying a test build in place of the installed Win11Clip

`scripts/install-test-build.sh` swaps a build from this checkout in for the binary of the
installed `.deb`, after saving the installed one, and leaves a one-line revert. Nothing runs it
automatically.

```bash
npm run build && (cd src-tauri && cargo build --release)
scripts/install-test-build.sh --dry-run     # shows every step, changes nothing
scripts/install-test-build.sh               # backs up; installs if `sudo -n` works
```

If `sudo` works without a password (`sudo -n true`), that is all: the script installs and
restarts Win11Clip. Otherwise it stops after the backup and prints the two commands left (see
below).

**Undo, one line:**

```bash
~/.local/share/win11clip-backups/latest/revert.sh
```

## What it does

1. Checks the build (`src-tauri/target/release/win11clip-bin`, or `--binary PATH`) runs
   (`--version`) and differs from `/usr/bin/win11clip-bin`.
2. Saves into `~/.local/share/win11clip-backups/<date-time>/`: the installed binary, your
   `user_settings.json` and your `history.json` (copies; they stay on this computer). Records
   the build's path and sha256 in `install.env` there, writes `revert.sh`, and points
   `~/.local/share/win11clip-backups/latest` at that folder.
3. The one root step: copies the build to `/usr/bin/win11clip-bin`, with `sudo -n` when that
   works. Then it restarts Win11Clip as you.

## Installing through the gateway

Through the MCP gateway (Duet), plain `sudo` cannot work: the gateway's processes run with
no-new-privileges and there is no password prompt. The gateway has a separate tool that runs one
command as root. So, in order:

```bash
# 1. as harsh: checks and backup; prints the exact commands for steps 2 and 3
scripts/install-test-build.sh
# 2. as root (the gateway's run-as-root tool), the line step 1 printed, e.g.:
/home/harsh/Documents/GITHUB\ PROJECTS/Win11Clip-wq-emoji/scripts/install-test-build.sh --root-step /home/harsh/.local/share/win11clip-backups/20261224-180000
# 3. as harsh: restarts Win11Clip (refuses if step 2 did not run)
scripts/install-test-build.sh --restart ~/.local/share/win11clip-backups/20261224-180000
```

`--root-step` is safe to run as root: it only copies. It reads `install.env` from the backup
folder named on the command line (never from `$HOME`), checks the build's sha256 against the one
the backup step recorded, copies it to a temporary file next to `/usr/bin/win11clip-bin`, checks
the copy's sha256 again, gives it the installed file's owner and mode, and renames it into
place. If any check fails nothing is installed. It never stops or starts anything; the running
app keeps its old file until step 3.

`revert.sh` works the same way: as you it uses `sudo -n` when it can, otherwise it prints
`revert.sh --root-step` (as root: puts the saved binary back, sha256-checked) and
`revert.sh --restart` (as you). As root it only does the copy.

It does not touch settings or history: the installed 0.7.6 reads the newer files (it ignores
the new keys `keep_open_after_picker_paste`, `show_clipsync_activity` and the items' `source`,
and a file without `close_on_typing_when_unfocused` gets its default); the saved copies are
there if you want them back.

`scripts/test-install-test-build.sh` checks all of this against a fake install (fake HOME, a
fake installed binary and app process, a `sudo` that always refuses): 28 checks.

## Not changed

The Super+V and Super+. shortcuts, the GNOME extensions, the udev rule, the `win11clip`
wrapper, the `.desktop` files. Installing a package later (`apt`, `dpkg -i`, the installer)
replaces the binary as usual.

## After installing a build from this branch, try

- Super+. and click three emojis: all three land, the picker stays open; Esc closes it. (This
  failed on the first build while UScreen was running, Win11Clip B32.)
- With the emoji picker open, Super+V, then Enter: the first history item pastes.
- Open Super+V, move the pointer over it, click another window: the popup closes.
- Shift+click an emoji with a terminal focused: it pastes.
- Hover an item: a "…" button shows over its right edge, the text keeps its width. "…" (or a
  right-click) opens Pin, Delete and, with clipsync running, Send to devices.
- With clipsync running: copy on the phone; the item shows "from <phone>". Ctrl+click an item,
  or select it with the arrow keys and press Ctrl+Enter: the phone gets it.
- Settings → "Keep the picker open" off: a picked emoji closes the popup, as in 0.7.6.
