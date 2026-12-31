#!/usr/bin/env bash
# Runs a script of this folder inside a nested, headless GNOME Shell that cannot touch your
# desktop: no /dev/uinput, a private session bus, home, /run, /tmp and network.
#
#   scripts/gui-test/run.sh [--binary PATH] [--keep] [--clipsync STATE] [--results DIR]
#                           [--resume] SCRIPT.py [ARGS...]
#
# --clipsync STATE  what clipsync looks like to the scenarios that do not choose (flows.py):
#                   stopped-clean (default), absent, stopped, linked, unlinked
# --results DIR     write each scenario's result there as it finishes (gui-STATE-results.jsonl,
#                   gui-STATE-summary.md); default: out/ in the sandbox
# --resume          keep that file and skip the scenarios it already has
#
# See docs/testing/gui-tests.md.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
binary="$repo/src-tauri/target/release/win11clip-bin"
keep=0
clipsync_state=""
results=""
resume=0
while [[ "${1:-}" == --* ]]; do
  case "$1" in
    --binary) binary="$(realpath "$2")"; shift 2 ;;
    --keep) keep=1; shift ;;
    --clipsync) clipsync_state="$2"; shift 2 ;;
    --results) mkdir -p "$2"; results="$(realpath "$2")"; shift 2 ;;
    --resume) resume=1; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
script="${1:?usage: run.sh [--binary PATH] [--keep] SCRIPT.py [ARGS...]}"; shift
[[ -x "$binary" ]] || { echo "no binary at $binary (build it first)" >&2; exit 2; }
for tool in bwrap gnome-shell Xwayland dbus-run-session gcc python3; do
  command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 2; }
done

sandbox="$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"
cleanup() {
  # Never delete through a mount.
  if findmnt -rno TARGET | grep -qF "$sandbox"; then
    echo "something is mounted under $sandbox; leaving it" >&2
  elif [[ $keep -eq 1 ]]; then
    echo "kept: $sandbox" >&2
  else
    rm -rf -- "$sandbox"
  fi
}
trap cleanup EXIT

home="$sandbox/home"
ext="$home/.local/share/gnome-shell/extensions"
mkdir -p "$ext" "$home"/.{config,cache} "$sandbox"/{out,bin} "$sandbox/fake-input/input99/event99"
: > "$sandbox/fake-event99"
gcc -shared -fPIC -O1 -o "$sandbox/uinput_shim.so" "$here/uinput_shim.c" -ldl
cp -r "$here/shell-extension" "$ext/w11c-test@win11clip.invalid"
cp -r "$repo/extensions/win11-clipboard-bridge@harshp2008.github.com" "$ext/"
# Third-party extensions the app relies on; copied, never changed.
for id in window-calls@domandoman.xyz spawn-at@harsh.local; do
  for root in "$HOME/.local/share/gnome-shell/extensions" /usr/share/gnome-shell/extensions; do
    [[ -d "$root/$id" ]] && { cp -r "$root/$id" "$ext/"; break; }
  done
done
# W11C_EXTRA_EXTENSIONS="uuid ...": more extensions to enable, to come closer to a real desktop
# (copies again; the ones in /usr/share are visible read-only anyway). "enabled" means every
# extension enabled on this desktop now.
extra="${W11C_EXTRA_EXTENSIONS:-}"
[[ "$extra" == enabled ]] && extra="$(gnome-extensions list --enabled 2>/dev/null | tr '\n' ' ')"
for id in $extra; do
  [[ -d "$ext/$id" ]] && continue
  [[ -d "$HOME/.local/share/gnome-shell/extensions/$id" ]] && cp -r "$HOME/.local/share/gnome-shell/extensions/$id" "$ext/"
done
spawn_at="$(command -v spawn-at || true)"
[[ -n "$spawn_at" ]] && cp "$(realpath "$spawn_at")" "$sandbox/bin/spawn-at.real"
cp "$binary" "$sandbox/bin/win11clip-bin"

env_args=(
  --clearenv
  --setenv PATH "$sandbox/bin:/usr/bin:/bin"
  --setenv HOME "$home" --setenv USER "${USER:-test}" --setenv LANG C.UTF-8
  --setenv XDG_RUNTIME_DIR "/run/user/$(id -u)"
  --setenv XDG_CONFIG_HOME "$home/.config" --setenv XDG_CACHE_HOME "$home/.cache"
  --setenv XDG_DATA_HOME "$home/.local/share"
  --setenv XDG_SESSION_TYPE wayland --setenv XDG_CURRENT_DESKTOP GNOME
  --setenv NO_AT_BRIDGE 1
  --setenv W11C_SANDBOX "$sandbox" --setenv W11C_EXTRA_EXTENSIONS "$extra"
  --setenv W11C_TEST_UINPUT_SOCKET "$sandbox/uinput.sock"
  --setenv PYTHONPATH "$here" --setenv PYTHONDONTWRITEBYTECODE 1
  --setenv W11C_CLIPSYNC_STATE "$clipsync_state" --setenv W11C_RESULTS "$results"
  --setenv W11C_RESUME "$resume"
)
gpu=(); [[ -e /dev/dri/renderD128 ]] && gpu=(--dev-bind /dev/dri/renderD128 /dev/dri/renderD128)

nice bwrap --ro-bind / / --dev /dev "${gpu[@]}" --proc /proc \
  --tmpfs /tmp --perms 1777 --dir /tmp/.X11-unix --tmpfs /run --dir "/run/user/$(id -u)" --chmod 0700 "/run/user/$(id -u)" \
  --bind "$sandbox" "$sandbox" --tmpfs "$HOME" \
  --bind "$sandbox/fake-input" /sys/class/input --dir /dev/input --bind "$sandbox/fake-event99" /dev/input/event99 --ro-bind "$repo" "$repo" \
  ${W11C_EXTRA_RO:+--ro-bind "$W11C_EXTRA_RO" "$W11C_EXTRA_RO"} \
  ${results:+--bind "$results" "$results"} \
  --unshare-pid --unshare-net --unshare-ipc --die-with-parent --new-session \
  --chdir "$sandbox" "${env_args[@]}" \
  dbus-run-session -- python3 "$here/$script" "$@"
