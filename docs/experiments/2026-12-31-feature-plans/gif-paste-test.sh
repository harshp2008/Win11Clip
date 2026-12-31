#!/usr/bin/env bash
# What a Chromium app receives for each way of putting a GIF on the clipboard.
# Runs on a private Xvfb display with a throwaway Chrome profile; never touches the real
# clipboard. Usage: gif-paste-test.sh
set -euo pipefail

sandbox=$(mktemp -d /tmp/w11c-sandbox.XXXXXX)
pids=()
cleanup() {
  for pid in "${pids[@]:-}"; do
    [ -n "$pid" ] && kill "$pid" 2>/dev/null || true
  done
  sleep 1
  if [ -n "$sandbox" ] && [ -d "$sandbox" ] && ! findmnt -rn --target "$sandbox" -o TARGET | grep -qx "$sandbox"; then
    rm -rf -- "$sandbox" || echo "left behind: $sandbox"
  fi
}
trap cleanup EXIT

unset WAYLAND_DISPLAY
export HOME="$sandbox/home" XDG_RUNTIME_DIR="$sandbox/run" XDG_SESSION_TYPE=x11
mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"

n=90
while [ -e "/tmp/.X$n-lock" ]; do n=$((n + 1)); done
export DISPLAY=":$n"
Xvfb "$DISPLAY" -screen 0 1000x700x24 -nolisten tcp >"$sandbox/xvfb.log" 2>&1 &
pids+=("$!")
sleep 1

ffmpeg -loglevel error -f lavfi -i testsrc=size=64x64:rate=4 -t 1 "$sandbox/cat.gif"

cat >"$sandbox/paste.html" <<'HTML'
<!DOCTYPE html><meta charset="utf-8"><title>W11CPASTE ready</title>
<div id="box" contenteditable="true" style="width:600px;height:400px;border:1px solid"></div>
<script>
const box = document.getElementById('box')
box.focus()
let n = 0
box.addEventListener('paste', async (e) => {
  e.preventDefault()
  const d = e.clipboardData
  const files = []
  for (const f of d.files) {
    const head = new TextDecoder().decode(new Uint8Array(await f.slice(0, 6).arrayBuffer()))
    files.push(`${f.name}:${f.type}:${f.size}:${head.replace(/[^A-Za-z0-9]/g, '.')}`)
  }
  document.title = `W11CPASTE ${++n} types=[${[...d.types].join(',')}] files=[${files.join(',')}] text=${d.getData('text/plain').slice(0, 60)}`
})
</script>
HTML

google-chrome --ozone-platform=x11 --no-first-run --no-default-browser-check --disable-sync \
  --disable-background-networking --password-store=basic --use-mock-keychain --disable-gpu \
  --user-data-dir="$sandbox/chrome" --window-position=0,0 --window-size=800,600 \
  "file://$sandbox/paste.html" >"$sandbox/chrome.log" 2>&1 &
pids+=("$!")

win=$(timeout 30 xdotool search --sync --name 'W11CPASTE ready' | head -1)
xdotool windowfocus --sync "$win"
sleep 1
xdotool mousemove 200 300 click 1
sleep 0.5

# put <mime target or ''> <content file>; the xclip holding it is replaced by the next one.
put() {
  if [ -n "$1" ]; then
    xclip -selection clipboard -t "$1" -i "$2" -loops 0 -quiet >/dev/null 2>&1 &
  else
    xclip -selection clipboard -i "$2" -loops 0 -quiet >/dev/null 2>&1 &
  fi
  pids+=("$!")
  sleep 0.5
}

count=0
paste_and_report() {
  count=$((count + 1))
  xdotool key --clearmodifiers ctrl+v
  local title=
  for _ in $(seq 20); do
    sleep 0.25
    title=$(xdotool getwindowname "$win")
    case $title in "W11CPASTE $count "*) break ;; esac
  done
  case $title in
    "W11CPASTE $count "*) printf '%-34s %s\n' "$1" "${title#W11CPASTE "$count" }" ;;
    *)
      printf '%-34s no paste event seen\n' "$1"
      count=$((count - 1))
      ;;
  esac
}

printf 'file://%s\r\n' "$sandbox/cat.gif" >"$sandbox/uri-list"
printf 'copy\nfile://%s' "$sandbox/cat.gif" >"$sandbox/gnome-files"
printf '%s' 'https://static.klipy.com/ii/example/cat.gif' >"$sandbox/url"

put text/uri-list "$sandbox/uri-list"
paste_and_report 'file (text/uri-list)'
put x-special/gnome-copied-files "$sandbox/gnome-files"
paste_and_report 'file (gnome-copied-files)'
put image/gif "$sandbox/cat.gif"
paste_and_report 'raw bytes (image/gif)'
convert "$sandbox/cat.gif[0]" "$sandbox/cat.png"
put image/png "$sandbox/cat.png"
paste_and_report 'first frame (image/png), control'
put '' "$sandbox/url"
paste_and_report 'link (plain text)'
echo "gif size: $(stat -c %s "$sandbox/cat.gif") bytes"
