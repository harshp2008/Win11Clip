#!/usr/bin/env bash
# Checks install.sh's log-out step (end_desktop_session): it may only end the desktop session,
# never kill the user's processes. It used to fall back to `pkill -KILL -u "$USER"`.
#
#   scripts/test-logout-fallback.sh
#
# Runs inside bubblewrap with its own PID namespace, with stub gnome-session-quit, loginctl and
# pkill on PATH that only record their arguments: nothing can log you out or signal anything
# outside the test. Other "user processes" are copies of sleep that must still be alive.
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
  # --tmpfs /run hides the system and session buses: even a real loginctl could not reach logind.
  bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp --tmpfs /run --bind "$sandbox" "$sandbox" \
    --unshare-pid --die-with-parent --new-session \
    --setenv W11C_T "$sandbox" \
    bash "$repo/scripts/test-logout-fallback.sh" --inside
  exit $?
fi

T="$W11C_T"
pass=0 fail=0
check() { # check DESCRIPTION COMMAND...
  if "${@:2}"; then echo "  ok   $1"; pass=$((pass + 1)); else echo "  FAIL $1"; fail=$((fail + 1)); fi
}
alive() { kill -0 "$1" 2>/dev/null && [[ "$(cut -d' ' -f3 "/proc/$1/stat" 2>/dev/null)" != Z ]]; }

mkdir -p "$T/bin"
LOG="$T/calls.log"
# Stubs. GSQ_OK / sessions decide what they answer; every call is logged.
cat > "$T/bin/gnome-session-quit" <<EOF
#!/bin/sh
echo "gnome-session-quit \$*" >> "$LOG"
[ "\${GSQ_OK:-0}" = 1 ]
EOF
cat > "$T/bin/pkill" <<EOF
#!/bin/sh
echo "pkill \$*" >> "$LOG"
exit 1
EOF
cat > "$T/bin/killall" <<EOF
#!/bin/sh
echo "killall \$*" >> "$LOG"
exit 1
EOF
# loginctl: sessions from \$SESSIONS, "id:user:type:state" separated by spaces.
cat > "$T/bin/loginctl" <<EOF
#!/bin/bash
echo "loginctl \$*" >> "$LOG"
field() { for s in \$SESSIONS; do IFS=: read -r id user type state <<< "\$s"; [ "\$id" = "\$1" ] && { case \$2 in Name) echo "\$user";; Type) echo "\$type";; State) echo "\$state";; esac; return 0; }; done; return 1; }
case "\$1" in
  list-sessions) for s in \$SESSIONS; do IFS=: read -r id user type state <<< "\$s"; echo "\$id 1000 \$user seat0 tty2"; done ;;
  show-session) field "\$2" "\${4#-p }" || field "\$2" "\$4" ;;
  terminate-session) echo "\$2" >> "$T/terminated" ;;
  *) exit 1 ;;
esac
EOF
chmod +x "$T/bin/"*
export PATH="$T/bin:$PATH" USER=tester

eval "$(sed -n '/^graphical_session_id() {/,/^}/p; /^end_desktop_session() {/,/^}/p' "$repo/scripts/install.sh")"
C_YELLOW='' C_RESET=''

run_case() { # run_case: fresh log, other processes, then end_desktop_session
  : > "$LOG"; rm -f "$T/terminated"
  cp /usr/bin/sleep "$T/editor"; cp /usr/bin/sleep "$T/agent"
  "$T/editor" 300 & editor=$!
  "$T/agent" 300 & agent=$!
  OUTPUT=$(end_desktop_session 2>&1) && STATUS=0 || STATUS=$?
}
no_kill() { ! grep -qE '^(pkill|killall)' "$LOG"; }
survivors() { alive "$editor" && alive "$agent"; }
terminated() { [ "$(cat "$T/terminated" 2>/dev/null)" = "$1" ]; }
stop_sleepers() { kill "$editor" "$agent" 2>/dev/null || true; }

echo "-- gnome-session-quit works: nothing else runs"
GSQ_OK=1 SESSIONS="2:tester:wayland:active" XDG_SESSION_ID=2 run_case
check "status 0" test "$STATUS" = 0
check "loginctl not needed" bash -c "! grep -q '^loginctl terminate' '$LOG'"
check "no pkill or killall" no_kill
check "other processes survive" survivors
stop_sleepers

echo "-- gnome-session-quit fails: the current graphical session (XDG_SESSION_ID) is ended"
GSQ_OK=0 SESSIONS="2:tester:wayland:active 5:tester:tty:active" XDG_SESSION_ID=2 run_case
check "status 0" test "$STATUS" = 0
check "loginctl terminate-session 2" terminated 2
check "no pkill -u (or any pkill/killall)" no_kill
check "other processes survive" survivors
stop_sleepers

echo "-- XDG_SESSION_ID is a text session (ssh): the user's active graphical session instead"
GSQ_OK=0 SESSIONS="7:tester:tty:active 3:other:wayland:active 4:tester:x11:active" XDG_SESSION_ID=7 run_case
check "status 0" test "$STATUS" = 0
check "terminates session 4 (tester's x11), not 7 or another user's 3" terminated 4
check "no pkill or killall" no_kill
check "other processes survive" survivors
stop_sleepers

echo "-- no graphical session at all: prints what to do, kills nothing"
GSQ_OK=0 SESSIONS="7:tester:tty:active" XDG_SESSION_ID= run_case
check "status 1" test "$STATUS" = 1
check "nothing terminated" test ! -e "$T/terminated"
check "says how to log out by hand" grep -q "log out from the system menu" <<< "$OUTPUT"
check "no pkill or killall" no_kill
check "other processes survive" survivors
stop_sleepers

echo "-- no loginctl on PATH: prints what to do, kills nothing"
# A PATH with the stubs except loginctl, plus the few tools the test itself needs.
mkdir -p "$T/noctl" "$T/tools"
for stub in gnome-session-quit pkill killall; do cp "$T/bin/$stub" "$T/noctl/"; done
for tool in cp cat grep rm awk sleep; do ln -sf "$(command -v "$tool")" "$T/tools/$tool"; done
GSQ_OK=0 SESSIONS="2:tester:wayland:active" XDG_SESSION_ID=2 PATH="$T/noctl:$T/tools" run_case
check "status 1" test "$STATUS" = 1
check "nothing terminated" test ! -e "$T/terminated"
check "no pkill or killall" no_kill
check "other processes survive" survivors
stop_sleepers

echo "-- the old line is gone from install.sh"
check "install.sh runs no pkill -u (comments aside)" bash -c "! grep -nE '^[^#]*pkill[^#]*-u' '$repo/scripts/install.sh'"

echo
echo "$pass passed, $fail failed"
[ "$fail" -eq 0 ]
