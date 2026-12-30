#!/usr/bin/env bash
# Checks that deploy-extension.sh writes to the copy of the bridge extension GNOME Shell loads:
# the user's one if there is one, else the system one.
#
#   scripts/test-deploy-extension.sh
#
# HOME, /usr (through WIN11CLIP_SYSROOT), sudo and gnome-extensions are all stand-ins inside a
# throwaway folder: your extensions are not touched.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
T="$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"
cleanup() {
  if findmnt -rno TARGET | grep -qF "$T"; then
    echo "something is mounted under $T; leaving it" >&2
  else
    rm -rf -- "$T"
  fi
}
trap cleanup EXIT

uuid=win11-clipboard-bridge@harshp2008.github.com
src="$repo/extensions/$uuid"

mkdir -p "$T/bin"
cat >"$T/bin/sudo" <<'EOF'
#!/usr/bin/env bash
# Stand-in: never runs anything that names the real /usr.
echo "sudo $*" >>"$W11C_LOG"
for a in "$@"; do case "$a" in /usr/share/*) exit 1 ;; esac; done
exec "$@"
EOF
cat >"$T/bin/gnome-extensions" <<'EOF'
#!/usr/bin/env bash
echo "gnome-extensions $*" >>"$W11C_LOG"
EOF
chmod +x "$T/bin/sudo" "$T/bin/gnome-extensions"

pass=0 fail=0
check() { # check DESCRIPTION COMMAND...
  if "${@:2}"; then echo "  ok   $1"; pass=$((pass + 1)); else echo "  FAIL $1"; fail=$((fail + 1)); fi
}
current() { cmp -s "$src/extension.js" "$1/extension.js" && cmp -s "$src/metadata.json" "$1/metadata.json"; }
old() { [[ "$(cat "$1/extension.js")" == old ]]; }
logged() { grep -qxF "$1" "$W11C_LOG"; }
no_sudo() { ! grep -q '^sudo ' "$W11C_LOG"; }

# new_case NAME: an empty HOME and system root. Sets H, U (user copy), S (system copy).
new_case() {
  H="$T/$1/home" R="$T/$1/root"
  U="$H/.local/share/gnome-shell/extensions/$uuid"
  S="$R/usr/share/gnome-shell/extensions/$uuid"
  export W11C_LOG="$T/$1/log"
  mkdir -p "$H" "$R"
  : >"$W11C_LOG"
}
seed() { mkdir -p "$1" && echo old >"$1/extension.js" && echo old >"$1/metadata.json"; }
deploy() { # deploy [VAR=value...]; the script is run from outside the repository on purpose
  (cd "$T" && env -u XDG_DATA_HOME HOME="$H" WIN11CLIP_SYSROOT="$R" PATH="$T/bin:$PATH" "$@" \
    bash "$repo/scripts/deploy-extension.sh" >/dev/null 2>&1)
}

echo "-- a user copy and a system copy"
new_case both; seed "$U"; seed "$S"
check "succeeds" deploy
check "the user copy is updated" current "$U"
check "the system copy, which GNOME does not load, is left alone" old "$S"
check "no sudo" no_sudo
check "the extension is turned off" logged "gnome-extensions disable $uuid"
check "and on again" logged "gnome-extensions enable $uuid"

echo "-- only a system copy"
new_case system; seed "$S"
check "succeeds" deploy
check "the system copy is updated" current "$S"
check "with sudo" grep -q '^sudo ' "$W11C_LOG"
check "no user copy appears to hide it" test ! -e "$U"

echo "-- no copy yet"
new_case none
check "succeeds" deploy
check "installs a whole user copy" current "$U"
check "no sudo" no_sudo

echo "-- XDG_DATA_HOME"
new_case xdg
X="$T/xdg/data/gnome-shell/extensions/$uuid"; seed "$X"
check "succeeds" deploy XDG_DATA_HOME="$T/xdg/data"
check "the copy under XDG_DATA_HOME is updated" current "$X"

echo "-- a copy that cannot be written"
new_case ro; seed "$U"; chmod 500 "$U"
fails() { ! deploy; }
check "is an error, not \"deployed\"" fails
chmod 700 "$U"

echo "passed $pass, failed $fail"
((fail == 0))
