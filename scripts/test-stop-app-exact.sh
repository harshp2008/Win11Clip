#!/usr/bin/env bash
# Checks that the install scripts stop Win11Clip by the executable's exact name only, never by
# command line: a process whose arguments merely mention win11clip (an editor, a shell, an agent
# session started with a long prompt) must survive.
#
#   scripts/test-stop-app-exact.sh
#
# Everything runs inside bubblewrap with its own PID namespace and /proc, so pgrep and kill only
# ever see the processes this test starts: your running Win11Clip cannot be found or signalled.
# Tested: install.sh's app_pids and stop_app_by_name, and the Makefile's KILL_APP.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
command -v bwrap >/dev/null || { echo "missing: bwrap" >&2; exit 2; }

if [[ "${1:-}" != --inside ]]; then
  sandbox="$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"
  cleanup() {
    if findmnt -rno TARGET | grep -qF "$sandbox"; then
      echo "something is mounted under $sandbox; leaving it" >&2
    else
      rm -rf -- "$sandbox"
    fi
  }
  trap cleanup EXIT
  # --die-with-parent and the new PID namespace end every process started inside with the test.
  exec 3>&1
  bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp --bind "$sandbox" "$sandbox" \
    --unshare-pid --die-with-parent --new-session \
    --setenv W11C_T "$sandbox" \
    bash "$repo/scripts/test-stop-app-exact.sh" --inside
  exit $?
fi

T="$W11C_T"
pass=0 fail=0
check() { # check DESCRIPTION COMMAND...
  if "${@:2}"; then echo "  ok   $1"; pass=$((pass + 1)); else echo "  FAIL $1"; fail=$((fail + 1)); fi
}
alive() { kill -0 "$1" 2>/dev/null && [[ "$(cut -d' ' -f3 "/proc/$1/stat" 2>/dev/null)" != Z ]]; }
dead() { ! alive "$1"; }
settle() { for _ in $(seq 1 30); do dead "$1" && return 0; sleep 0.1; done; return 0; }

# Stand-ins named like the real executables (copies of sleep), and decoys.
start() { # start NAME -> pid of a copy of sleep called NAME
  cp /usr/bin/sleep "$T/$1"
  "$T/$1" 300 >/dev/null 2>&1 &
  echo $!
}
decoy_args() { # a process that is not Win11Clip but mentions every name on its command line
  python3 -c 'import time; time.sleep(300)' \
    "pkill -f win11clip-bin win11clip.AppImage win11-clipboard-history-bin win11-clipboard-history.AppImage" >/dev/null 2>&1 &
  echo $!
}

eval "$(sed -n '/^app_pids() {/,/^}/p; /^stop_app_by_name() {/,/^}/p' "$repo/scripts/install.sh")"
APP_CMD=win11clip OLD_CMD=win11-clipboard-history

echo "-- install.sh: stop_app_by_name"
bin_new=$(start win11clip-bin)
bin_old=$(start win11-clipboard-history-bin)
img_new=$(start win11clip.AppImage)
img_old=$(start win11-clipboard-history.AppImage)
other=$(start win11-clipboard-manager-other) # same first 15 characters as the old name
decoy=$(decoy_args)
sleep 0.3
check "the old wait loop's pattern (pgrep -f) matches the decoy: the bug" \
  bash -c 'pgrep -f "$1" >/dev/null' _ "$APP_CMD.AppImage|$OLD_CMD.AppImage"
check "app_pids does not list the decoy" \
  bash -c '! grep -qx "$1" <<<"$2"' _ "$decoy" "$(app_pids win11clip-bin win11clip.AppImage win11-clipboard-history-bin win11-clipboard-history.AppImage)"
stop_app_by_name "$OLD_CMD-bin" win11clip-bin "$OLD_CMD.AppImage" "$APP_CMD.AppImage"
for p in "$bin_new" "$bin_old" "$img_new" "$img_old"; do settle "$p"; done
check "the new binary stopped" dead "$bin_new"
check "the old binary stopped (name longer than 15 characters)" dead "$bin_old"
check "the new AppImage stopped" dead "$img_new"
check "the old AppImage stopped" dead "$img_old"
check "another program with the same first 15 characters survives" alive "$other"
check "the process that only mentions the names survives" alive "$decoy"
check "the AppImage wait loop's condition is now empty (it does not wait on the decoy)" \
  test -z "$(app_pids "$APP_CMD.AppImage" "$OLD_CMD.AppImage")"
kill "$other" "$decoy" 2>/dev/null || true

echo "-- Makefile: KILL_APP -9 (used by make install)"
bin_new=$(start win11clip-bin)
img_new=$(start win11clip.AppImage)
bin_old=$(start win11-clipboard-history-bin)
decoy=$(decoy_args)
sleep 0.3
make -s -C "$repo" --eval='w11c-test-kill: ; @$(KILL_APP) -9' w11c-test-kill
for p in "$bin_new" "$img_new" "$bin_old"; do settle "$p"; done
check "the new binary stopped" dead "$bin_new"
check "the new AppImage stopped" dead "$img_new"
check "the old binary stopped" dead "$bin_old"
check "the process that only mentions the names survives" alive "$decoy"
kill "$decoy" 2>/dev/null || true

echo "$pass passed, $fail failed"
[[ $fail -eq 0 ]]
