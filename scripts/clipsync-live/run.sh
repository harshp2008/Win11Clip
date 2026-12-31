#!/usr/bin/env bash
# Checks Win11Clip's clipsync integration against a real clipsync, run as a throwaway test
# group on this computer only: a relay and two daemons ("Test laptop", "Test phone") on
# 127.0.0.1, each on its own virtual X display (Xvfb), with Win11Clip on the laptop's display.
#
#   scripts/clipsync-live/run.sh --binary PATH [--lab PATH] [--fake-feed | --slow] [--keep]
#
# --binary   a built win11clip-bin (src-tauri/target/release/win11clip-bin)
# --lab      a clipsync checkout (default ../clipsync-lab); only read, nothing is written there
# --fake-feed  instead of clipsync, a scripted feed that announces an image that never
#            arrives: screenshots of the placeholder and of its failure
# --slow     a large image (5.9 MB PNG) from the phone: clipsync's incoming feed must give a
#            loading tile within 1 s of the copy, and the image must take its place. Needs a
#            clipsync with the incoming feed and python-xlib installed (copied into the sandbox
#            for the daemons' image helper). W11C_SIDE (1400) sets the image, W11C_TILE_WITHIN (1.0)
#            the limit in seconds.
# --optional  no clipsync: absent (no socket, no command), then installed but stopped (a
#            socket file nobody listens on, a failing `clipsync` command on PATH). Counts
#            clipsync log lines and command runs; W11C_SETTINGS (JSON) adds settings
# --tiles    incoming-image tiles against a scripted feed that also writes each image to the
#            clipboard (tiles.py): one, three out of order, big, failure, timeout, two senders,
#            restart, a click, scrolled, then unlink and relink in Settings. W11C_THEME=dark|light
# --resume   keep out/<run>-results.jsonl and skip the cases it says are done (each check is
#            written there as it is made; out/<run>-summary.md is the live summary:
#            `watch -n2 cat scripts/clipsync-live/out/tiles-dark-summary.md`)
# --keep     keep the sandbox folder (screenshots and logs are copied to out/ either way)
# --slow-cli MS  the `clipsync` command waits MS ms before it starts, as Python does on a busy
#            laptop (reproduces Win11Clip B44 with a build that runs the command)
#
# Nothing here touches your clipboard, your running clipsync, your desktop or your files:
# its own HOME, XDG folders, D-Bus, X displays and control sockets, a made-up group id,
# token and key, discovery off. Win11Clip runs with a minimal /dev, so it cannot reach
# /dev/uinput and type into your desktop.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
binary=""
lab="$(cd "$repo/.." && pwd)/clipsync-lab"
keep=0
mode="live"
slow_cli=0
while [ $# -gt 0 ]; do
  case "$1" in
    --binary) binary="$2"; shift 2 ;;
    --lab) lab="$2"; shift 2 ;;
    --fake-feed) mode="fake"; shift ;;
    --slow) mode="slow"; shift ;;
    --optional) mode="optional"; shift ;;
    --tiles) mode="tiles"; shift ;;
    --keep) keep=1; shift ;;
    --resume) resume=1; shift ;;
    --slow-cli) slow_cli="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
[ -x "$binary" ] || { echo "--binary must name a built win11clip-bin" >&2; exit 2; }
[ "$mode" = fake ] || [ "$mode" = optional ] || [ "$mode" = tiles ] || [ -f "$lab/clipsync/daemon.py" ] || { echo "no clipsync at $lab" >&2; exit 2; }
for tool in Xvfb xclip xdotool import bwrap dbus-daemon; do
  command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 2; }
done

sandbox="$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"
cleanup() {
  if [ "$keep" = 1 ]; then
    echo "sandbox kept: $sandbox"
  elif findmnt -rno TARGET | grep -qF "$sandbox"; then
    echo "something is mounted under $sandbox; leaving it" >&2
  else
    rm -rf -- "$sandbox"
  fi
}
trap cleanup EXIT

mkdir -p "$here/out"
W11C_RESUME="${resume:-0}" W11C_SLOW_CLI="$slow_cli" W11C_SANDBOX="$sandbox" W11C_BINARY="$(realpath "$binary")" W11C_LAB="$lab" \
  W11C_OUT="$here/out" W11C_MODE="$mode" python3 -I "$here/live.py"
