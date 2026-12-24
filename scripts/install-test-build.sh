#!/usr/bin/env bash
# Swaps a test build of Win11Clip in for the installed one, after backing the installed one up,
# and writes a one-line revert. For Harsh to run by hand; nothing runs it automatically.
#
#   scripts/install-test-build.sh [--binary PATH] [--dry-run]
#
# What it does, in order (see docs/install-test-build.md):
#  1. checks the build (default src-tauri/target/release/win11clip-bin) and the installed
#     /usr/bin/win11clip-bin (from the .deb);
#  2. copies the installed binary, your settings and your history into
#     ~/.local/share/win11clip-backups/<time>/ (they stay on this computer) and writes
#     revert.sh there; ~/.local/share/win11clip-backups/latest points at it;
#  3. stops the running Win11Clip, puts the test build at /usr/bin/win11clip-bin (sudo),
#     and starts it again with the usual `win11clip` command.
#
# Undo:  ~/.local/share/win11clip-backups/latest/revert.sh
# It puts the backed-up binary back and restarts Win11Clip. Your settings and history are
# not touched by the revert (the old version reads the new files: it ignores the new keys);
# their backups are there if you want them.
#
# Not changed: the Super+V shortcut, the GNOME extensions, the udev rule, the wrapper
# /usr/bin/win11clip, the .desktop files. A later `apt install`/`dpkg -i` of a package puts
# a packaged binary back as usual.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="$repo/src-tauri/target/release/win11clip-bin"
dry=0
while [ $# -gt 0 ]; do
  case "$1" in
    --binary) binary="$2"; shift 2 ;;
    --dry-run) dry=1; shift ;;
    -h|--help) sed -n 2,22p "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

installed=/usr/bin/win11clip-bin
backups="$HOME/.local/share/win11clip-backups"
stamp="$(date +%Y%m%d-%H%M%S)"
dest="$backups/$stamp"

run() {
  if [ "$dry" = 1 ]; then printf 'would run:'; printf ' %q' "$@"; echo; else "$@"; fi
}

[ -x "$binary" ] || { echo "no build at $binary (npm run build; cd src-tauri; cargo build --release)" >&2; exit 1; }
[ -x "$installed" ] || { echo "no installed Win11Clip at $installed; install the .deb first" >&2; exit 1; }
"$binary" --version >/dev/null 2>&1 || { echo "$binary does not run (--version failed)" >&2; exit 1; }
if cmp -s "$binary" "$installed"; then
  echo "the installed binary already is this build; nothing to do"
  exit 0
fi

echo "test build: $binary ($(sha256sum "$binary" | cut -c1-16)...)"
echo "installed:  $installed ($(sha256sum "$installed" | cut -c1-16)..., $(dpkg-query -W -f='${Version}' win11clip 2>/dev/null || echo 'unknown version'))"
echo "backup to:  $dest"

run mkdir -p "$dest"
run cp -p "$installed" "$dest/win11clip-bin"
for f in "$HOME/.config/win11clip/user_settings.json" "$HOME/.local/share/win11clip/history.json"; do
  if [ -f "$f" ]; then run cp -p "$f" "$dest/"; fi
done
if [ "$dry" = 0 ]; then
  cat > "$dest/revert.sh" <<EOF
#!/usr/bin/env bash
# Puts back the Win11Clip binary saved on $stamp and restarts Win11Clip.
set -euo pipefail
pkill -x win11clip-bin || true
sleep 1
sudo install -m 755 "$dest/win11clip-bin" $installed
setsid -f win11clip >/dev/null 2>&1 < /dev/null
echo "Win11Clip reverted to the binary saved on $stamp"
EOF
  chmod +x "$dest/revert.sh"
  ln -sfn "$dest" "$backups/latest"
else
  echo "would write $dest/revert.sh and point $backups/latest at it"
fi

run pkill -x win11clip-bin || true
run sleep 1
run sudo install -m 755 "$binary" "$installed"
run setsid -f win11clip
echo
echo "Done. To undo: $backups/latest/revert.sh"
