#!/usr/bin/env bash
# Runs `cargo test` with HOME and the XDG folders in a throwaway folder, no session bus and
# in-memory GSettings, so no test can touch your real ~/.config, history or desktop.
#
#   scripts/cargo-test-sandboxed.sh [cargo test arguments...]
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
sandbox="$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"
cleanup() {
  if findmnt -rno TARGET | grep -qF "$sandbox"; then
    echo "something is mounted under $sandbox; leaving it" >&2
  else
    rm -rf -- "$sandbox"
  fi
}
trap cleanup EXIT
mkdir -p "$sandbox"/{.config,.local/share,.local/state,.cache,tmp,run}
chmod 700 "$sandbox/run"

cd "$repo/src-tauri"
env HOME="$sandbox" \
  XDG_CONFIG_HOME="$sandbox/.config" XDG_DATA_HOME="$sandbox/.local/share" \
  XDG_STATE_HOME="$sandbox/.local/state" XDG_CACHE_HOME="$sandbox/.cache" \
  TMPDIR="$sandbox/tmp" XDG_RUNTIME_DIR="$sandbox/run" CLIPSYNC_CONTROL_SOCKET= \
  CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
  PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH" \
  DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent GSETTINGS_BACKEND=memory \
  cargo test --locked "$@"
