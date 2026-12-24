#!/usr/bin/env bash
# Swaps a test build of Win11Clip in for the installed one, after backing the installed one up,
# and writes a one-line revert. Nothing runs it automatically. See docs/install-test-build.md.
#
#   scripts/install-test-build.sh [--binary PATH] [--dry-run]   as you (harsh): check, back up
#   scripts/install-test-build.sh --root-step BACKUP_DIR         as root: only the copy
#   scripts/install-test-build.sh --restart [BACKUP_DIR]         as you: restart, check the hash
#
# As you, in order:
#  1. checks the build (default src-tauri/target/release/win11clip-bin) and the installed
#     /usr/bin/win11clip-bin (from the .deb);
#  2. copies the installed binary, your settings and your history into
#     ~/.local/share/win11clip-backups/<time>/ (they stay on this computer), records the build's
#     path and sha256 there (install.env) and writes revert.sh; .../latest points at it;
#  3. the one root step, copying the build to /usr/bin/win11clip-bin: done with `sudo -n` when
#     that works without a password, and then Win11Clip is restarted. Otherwise the script stops
#     here, changes nothing else, and prints the two commands left to run:
#       <this script> --root-step <backup dir>     as root (one command)
#       <this script> --restart <backup dir>       as you
#
# Through the MCP gateway (Duet): plain `sudo` cannot work there (no-new-privileges, no
# password prompt), so run step 1-2 as harsh, the printed --root-step command with the
# gateway's run-as-root tool, then --restart as harsh.
#
# --root-step only copies: it reads install.env from the backup folder you name (not from
# $HOME), checks the build's sha256 against the one recorded there, copies it next to the
# installed file, checks the copy's sha256 again, gives it the installed file's owner and mode,
# and renames it over /usr/bin/win11clip-bin (atomic; the running app keeps its old file). It
# never starts or stops anything and never touches your home folder.
#
# Undo:  ~/.local/share/win11clip-backups/latest/revert.sh
# It works the same way: as root it only puts the saved binary back; as you it uses `sudo -n`
# when it can, otherwise it prints its own --root-step and --restart commands. Settings and
# history are not touched by the revert (the old version reads the new files: it ignores the
# new keys); their backups are there if you want them.
#
# Not changed: the Super+V shortcut, the GNOME extensions, the udev rule, the wrapper
# /usr/bin/win11clip, the .desktop files. A later `apt install`/`dpkg -i` of a package puts
# a packaged binary back as usual.
#
# For tests only: W11C_INSTALLED (the installed binary), W11C_PROCESS (the process name to
# stop), W11C_LAUNCHER (the command that starts the app) and W11C_SUDO (sudo) replace the
# real ones.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
self="$repo/scripts/install-test-build.sh"
installed="${W11C_INSTALLED:-/usr/bin/win11clip-bin}"
process="${W11C_PROCESS:-win11clip-bin}"
launcher="${W11C_LAUNCHER:-win11clip}"
sudo_cmd="${W11C_SUDO:-sudo}"
binary="$repo/src-tauri/target/release/win11clip-bin"
mode=backup
dry=0
backup_dir=""
while [ $# -gt 0 ]; do
  case "$1" in
    --binary) binary="$2"; shift 2 ;;
    --dry-run) dry=1; shift ;;
    --root-step) mode=root; backup_dir="${2:?--root-step needs the backup folder}"; shift 2 ;;
    --restart) mode=restart; if [ $# -gt 1 ] && [ "${2#--}" = "$2" ]; then backup_dir="$2"; shift; fi; shift ;;
    -h|--help) sed -n 2,42p "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

sha() { sha256sum "$1" | cut -d' ' -f1; }

# The root step: one copy, checked, nothing else. Also used by revert.sh (it passes its own
# folder and the file to put back).
copy_checked() { # source expected_sha256
  local src="$1" want="$2" dir tmp
  [ -f "$src" ] && [ ! -L "$src" ] || { echo "not a regular file: $src" >&2; return 1; }
  [ -f "$installed" ] || { echo "no installed binary at $installed" >&2; return 1; }
  [ "$(sha "$src")" = "$want" ] || { echo "sha256 of $src is not the recorded $want; nothing copied" >&2; return 1; }
  dir="$(dirname "$installed")"
  [ -w "$dir" ] || { echo "cannot write $dir: run this step as root" >&2; return 1; }
  tmp="$(mktemp "$dir/.win11clip-bin.XXXXXX")"
  if ! cat -- "$src" > "$tmp" || [ "$(sha "$tmp")" != "$want" ]; then
    rm -f -- "$tmp"; echo "the copy's sha256 differs; nothing installed" >&2; return 1
  fi
  chown --reference="$installed" "$tmp" 2>/dev/null || true
  if ! chmod --reference="$installed" "$tmp" || ! mv -f -- "$tmp" "$installed"; then
    rm -f -- "$tmp"; echo "could not put the copy in place; nothing installed" >&2; return 1
  fi
  echo "installed $installed (sha256 ${want:0:16}..., owner and mode kept)"
}

restart_app() { # expected_sha256 (optional): restart only if the installed file is that one
  if [ -n "${1:-}" ] && [ "$(sha "$installed")" != "$1" ]; then
    echo "$installed is not the recorded binary (was the root step run?); not restarting" >&2
    return 1
  fi
  pkill -x "$process" || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do pgrep -x "$process" >/dev/null || break; sleep 0.3; done
  setsid -f "$launcher" >/dev/null 2>&1 < /dev/null
  sleep 1
  if pgrep -x "$process" >/dev/null; then echo "Win11Clip restarted"; else echo "warning: Win11Clip did not start; run: $launcher" >&2; fi
}

if [ "$mode" = root ]; then
  [ -f "$backup_dir/install.env" ] || { echo "no install.env in $backup_dir" >&2; exit 1; }
  build_path="$(sed -n 's/^build_path=//p' "$backup_dir/install.env")"
  build_sha="$(sed -n 's/^build_sha256=//p' "$backup_dir/install.env")"
  copy_checked "$build_path" "$build_sha"
  exit 0
fi

if [ "$mode" = restart ]; then
  [ -n "$backup_dir" ] || backup_dir="$HOME/.local/share/win11clip-backups/latest"
  want="$(sed -n 's/^build_sha256=//p' "$backup_dir/install.env" 2>/dev/null || true)"
  restart_app "$want"
  echo "To undo: $backup_dir/revert.sh"
  exit 0
fi

backups="$HOME/.local/share/win11clip-backups"
stamp="$(date +%Y%m%d-%H%M%S)"
dest="$backups/$stamp"

run() {
  if [ "$dry" = 1 ]; then printf 'would run:'; printf ' %q' "$@"; echo; else "$@"; fi
}

binary="$(realpath "$binary" 2>/dev/null || echo "$binary")"
[ -x "$binary" ] || { echo "no build at $binary (npm run build; cd src-tauri; cargo build --release)" >&2; exit 1; }
[ -x "$installed" ] || { echo "no installed Win11Clip at $installed; install the .deb first" >&2; exit 1; }
"$binary" --version >/dev/null 2>&1 || { echo "$binary does not run (--version failed)" >&2; exit 1; }
if cmp -s "$binary" "$installed"; then
  echo "the installed binary already is this build; nothing to do"
  exit 0
fi
build_sha="$(sha "$binary")"

echo "test build: $binary (${build_sha:0:16}...)"
echo "installed:  $installed ($(sha "$installed" | cut -c1-16)..., $(dpkg-query -W -f='${Version}' win11clip 2>/dev/null || echo 'unknown version'))"
echo "backup to:  $dest"

run mkdir -p "$dest"
run cp -p "$installed" "$dest/win11clip-bin"
for f in "$HOME/.config/win11clip/user_settings.json" "$HOME/.local/share/win11clip/history.json"; do
  if [ -f "$f" ]; then run cp -p "$f" "$dest/"; fi
done
if [ "$dry" = 0 ]; then
  saved_sha="$(sha "$dest/win11clip-bin")"
  printf 'build_path=%s\nbuild_sha256=%s\nsaved_sha256=%s\ninstalled=%s\n' \
    "$binary" "$build_sha" "$saved_sha" "$installed" > "$dest/install.env"
  # revert.sh: the saved binary goes back the same way (root: copy only; you: sudo -n, or the
  # two commands to run).
  {
    printf '#!/usr/bin/env bash\n'
    printf '# Puts back the Win11Clip binary saved on %s and restarts Win11Clip.\n' "$stamp"
    printf '#   revert.sh                as you: uses sudo -n, else prints the two steps below\n'
    printf '#   revert.sh --root-step    as root: only puts the binary back\n'
    printf '#   revert.sh --restart      as you: restarts Win11Clip\n'
    printf 'set -euo pipefail\n'
    printf 'here=%q; installed=%q; process=%q; launcher=%q; want=%q; sudo_cmd=%q\n' \
      "$dest" "$installed" "$process" "$launcher" "$saved_sha" "$sudo_cmd"
    declare -f sha copy_checked restart_app
    cat <<'EOF'
case "${1:-}" in
  --root-step) copy_checked "$here/win11clip-bin" "$want"; exit 0 ;;
  --restart) restart_app "$want"; exit 0 ;;
esac
if [ "$(id -u)" = 0 ]; then copy_checked "$here/win11clip-bin" "$want"; exit 0; fi
if "$sudo_cmd" -n true 2>/dev/null; then
  "$sudo_cmd" -n "$here/revert.sh" --root-step
  restart_app "$want"
  echo "Win11Clip reverted to the binary saved in $here"
else
  echo "Needs root for one step. Run, in order:"
  echo "  as root: $here/revert.sh --root-step"
  echo "  as you:  $here/revert.sh --restart"
fi
EOF
  } > "$dest/revert.sh"
  chmod +x "$dest/revert.sh"
  ln -sfn "$dest" "$backups/latest"
else
  echo "would write $dest/install.env and $dest/revert.sh and point $backups/latest at it"
fi

root_cmd="$(printf '%q --root-step %q' "$self" "$dest")"
restart_cmd="$(printf '%q --restart %q' "$self" "$dest")"
if [ "$dry" = 1 ]; then
  echo "would run as root (sudo -n if it works): $root_cmd"
  echo "would run: $restart_cmd"
  exit 0
fi
if "$sudo_cmd" -n true 2>/dev/null; then
  "$sudo_cmd" -n "$self" --root-step "$dest"
  restart_app "$build_sha"
  echo
  echo "Done. To undo: $backups/latest/revert.sh"
else
  echo
  echo "Backed up. One step needs root, and sudo -n cannot run here. Run, in order:"
  echo "  as root: $root_cmd"
  echo "  as you:  $restart_cmd"
  echo "Nothing else was changed; Win11Clip is still running the installed binary."
  echo "To undo after installing: $backups/latest/revert.sh"
fi
