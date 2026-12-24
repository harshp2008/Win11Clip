#!/usr/bin/env bash
# Tests scripts/install-test-build.sh without touching the real install: a fake installed
# binary, a fake HOME, a fake app process (a copy of `sleep` under its own name) and a "sudo"
# that always refuses, as through the MCP gateway. The root step runs as you here (the fake
# install folder is yours), which is what it does as root on the real one.
#
#   scripts/test-install-test-build.sh
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
script="$repo/scripts/install-test-build.sh"
sandbox="$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"
cleanup() {
  pkill -x w11cfakeapp 2>/dev/null || true
  if findmnt -rno TARGET | grep -qF "$sandbox"; then
    echo "something is mounted under $sandbox; leaving it" >&2
  else
    rm -rf -- "$sandbox"
  fi
}
trap cleanup EXIT

pass=0 fail=0
check() { # label, then a command that must succeed
  local label="$1"; shift
  if "$@" >/dev/null 2>&1; then pass=$((pass + 1)); echo "ok   $label"; else fail=$((fail + 1)); echo "FAIL $label"; fi
}

mkdir -p "$sandbox"/{home/.config/win11clip,home/.local/share/win11clip,usr/bin,bin,build}
printf '#!/bin/sh\necho installed-0.7.6\n' > "$sandbox/usr/bin/win11clip-bin"
chmod 0751 "$sandbox/usr/bin/win11clip-bin"
printf '#!/bin/sh\necho test-build\n' > "$sandbox/build/win11clip-bin"
chmod 0755 "$sandbox/build/win11clip-bin"
echo '{"theme_mode":"dark"}' > "$sandbox/home/.config/win11clip/user_settings.json"
echo '[]' > "$sandbox/home/.local/share/win11clip/history.json"
cp "$(command -v sleep)" "$sandbox/bin/w11cfakeapp"
printf '#!/bin/sh\nexec %q 300\n' "$sandbox/bin/w11cfakeapp" > "$sandbox/bin/launch"
chmod +x "$sandbox/bin/launch"
setsid -f "$sandbox/bin/launch" </dev/null >/dev/null 2>&1
sleep 0.3

export HOME="$sandbox/home" W11C_INSTALLED="$sandbox/usr/bin/win11clip-bin" W11C_PROCESS=w11cfakeapp \
  W11C_LAUNCHER="$sandbox/bin/launch" W11C_SUDO=false
installed="$W11C_INSTALLED"
sha() { sha256sum "$1" | cut -d' ' -f1; }
orig_sha="$(sha "$installed")" build_sha="$(sha "$sandbox/build/win11clip-bin")"
pid0="$(pgrep -x w11cfakeapp)"

# Dry run: nothing changes.
out="$("$script" --binary "$sandbox/build/win11clip-bin" --dry-run)"
check "dry run prints the root step" grep -q -- "--root-step" <<<"$out"
check "dry run changes nothing" test ! -e "$HOME/.local/share/win11clip-backups"

# Step 1-2 as you, no sudo: backs up, prints the two commands, installs nothing.
out="$("$script" --binary "$sandbox/build/win11clip-bin")"
echo "$out" | sed 's/^/     | /'
dest="$(readlink -f "$HOME/.local/share/win11clip-backups/latest")"
check "backup folder made" test -d "$dest"
check "installed binary saved" cmp -s "$dest/win11clip-bin" "$sandbox/usr/bin/win11clip-bin"
check "settings and history saved" test -f "$dest/user_settings.json" -a -f "$dest/history.json"
check "install.env records the build's sha256" grep -qx "build_sha256=$build_sha" "$dest/install.env"
# Printed shell-quoted, ready to paste (the repo path has a space).
check "prints the root step" grep -qF -- "as root: $(printf '%q --root-step %q' "$script" "$dest")" <<<"$out"
check "prints the restart step" grep -qF -- "as you:  $(printf '%q --restart %q' "$script" "$dest")" <<<"$out"
check "nothing installed without root" test "$(sha "$installed")" = "$orig_sha"
check "the app was not stopped" test "$(pgrep -x w11cfakeapp)" = "$pid0"

# Restart before the root step: refused, app untouched.
check "restart refused before the root step" bash -c '! "$0" --restart "$1"' "$script" "$dest"
check "the app still runs the same process" test "$(pgrep -x w11cfakeapp)" = "$pid0"

# The root step refuses a build that changed after the backup step.
cp -p "$sandbox/build/win11clip-bin" "$sandbox/build/keep"
printf '#!/bin/sh\necho tampered\n' > "$sandbox/build/win11clip-bin"
check "root step refuses a changed build" bash -c '! "$0" --root-step "$1"' "$script" "$dest"
check "installed file untouched after a refusal" test "$(sha "$installed")" = "$orig_sha"
check "no temporary file left" bash -c '! ls -A "$0" | grep -q "^\.win11clip-bin\."' "$sandbox/usr/bin"
cat "$sandbox/build/keep" > "$sandbox/build/win11clip-bin"

# The root step proper.
check "root step copies" "$script" --root-step "$dest"
check "installed file is the build" test "$(sha "$installed")" = "$build_sha"
check "mode kept (0751)" test "$(stat -c %a "$installed")" = 751
check "owner kept" test "$(stat -c %U "$installed")" = "$(id -un)"

# Restart as you.
check "restart" "$script" --restart "$dest"
pid1="$(pgrep -x w11cfakeapp || true)"
check "the app runs again, as a new process" test -n "$pid1" -a "$pid1" != "$pid0"

# Revert the same way: without sudo it prints its steps; then root step and restart.
out="$("$dest/revert.sh")"
check "revert without sudo prints its root step" grep -qF -- "$dest/revert.sh --root-step" <<<"$out"
check "revert without sudo changes nothing" test "$(sha "$installed")" = "$build_sha"
check "revert root step" "$dest/revert.sh" --root-step
check "the saved binary is back" test "$(sha "$installed")" = "$orig_sha"
check "mode still kept" test "$(stat -c %a "$installed")" = 751
check "revert restart" "$dest/revert.sh" --restart
check "the app runs after the revert" pgrep -x w11cfakeapp

echo
echo "$pass passed, $fail failed"
[ "$fail" = 0 ]
