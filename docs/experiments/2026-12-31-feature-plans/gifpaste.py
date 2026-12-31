"""What a Chromium app on GNOME Wayland receives for each way of putting a GIF on the clipboard."""

import os
import subprocess
import time

from harness import HERE, OUT, SANDBOX, Session, wait_for

PAGE = """<!DOCTYPE html><meta charset="utf-8"><title>W11CPASTE ready</title>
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
"""

with Session(extensions=[]) as s:
    gif = SANDBOX / "cat.gif"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=64x64:rate=4",
                    "-t", "1", str(gif)], check=True)
    subprocess.run(["convert", f"{gif}[0]", str(SANDBOX / "cat.png")], check=True)
    (SANDBOX / "paste.html").write_text(PAGE)

    s.spawn("chrome", [
        "google-chrome", "--ozone-platform=wayland", "--no-sandbox", "--no-first-run",
        "--no-default-browser-check", "--disable-sync", "--disable-background-networking",
        "--password-store=basic", "--use-mock-keychain", "--disable-gpu",
        f"--user-data-dir={SANDBOX}/chrome", f"file://{SANDBOX}/paste.html",
    ])

    def chrome_window():
        return next((w for w in s.windows() if (w["title"] or "").startswith("W11CPASTE")), None)

    win = wait_for(chrome_window, 40, "the Chrome window", 0.3)
    time.sleep(1.5)
    s.click(win["x"] + 200, win["y"] + 300)
    time.sleep(0.5)

    holders = []
    count = 0

    def put(tool, mime, data):
        if tool == "wl-copy":
            args = ["wl-copy", "--foreground"] + (["--type", mime] if mime else [])
        else:
            args = ["xclip", "-selection", "clipboard", "-loops", "0", "-quiet"] + (["-t", mime] if mime else [])
        proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        proc.stdin.write(data)
        proc.stdin.close()
        holders.append(proc)
        time.sleep(0.8)

    def paste_and_report(label):
        global count
        w = chrome_window()
        if not w["focus"]:
            s.click(w["x"] + 200, w["y"] + 300)
            time.sleep(0.3)
        s.key(29, 47)  # Ctrl+V
        want = f"W11CPASTE {count + 1} "
        try:
            title = wait_for(lambda: (t := chrome_window()["title"]).startswith(want) and t, 5, label, 0.2)
            count += 1
            print(f"{label:<44} {title[len(want):]}", flush=True)
        except TimeoutError:
            print(f"{label:<44} no paste event seen", flush=True)

    uri = f"file://{gif}\r\n".encode()
    cases = [
        ("file (text/uri-list)", "text/uri-list", uri),
        ("file (gnome-copied-files)", "x-special/gnome-copied-files", f"copy\nfile://{gif}".encode()),
        ("raw bytes (image/gif)", "image/gif", gif.read_bytes()),
        ("first frame (image/png), control", "image/png", (SANDBOX / "cat.png").read_bytes()),
        ("link (plain text)", None, b"https://static.klipy.com/ii/example/cat.gif"),
    ]
    for tool in ("wl-copy", "xclip"):
        for label, mime, data in cases:
            put(tool, mime, data)
            paste_and_report(f"{tool}: {label}")

    both = subprocess.Popen(
        ["python3", str(HERE / "both.py"), f"file://{gif}", "https://static.klipy.com/ii/example/cat.gif"],
        env={**os.environ, "GDK_BACKEND": "x11"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    holders.append(both)
    time.sleep(1.5)
    paste_and_report("both at once: file + link")
    targets = subprocess.run(["xclip", "-selection", "clipboard", "-o", "-t", "TARGETS"],
                             capture_output=True, text=True, timeout=5).stdout.split()
    print("targets offered:", targets)

    for proc in holders:
        if proc.poll() is None:
            proc.kill()
    print(f"gif size: {gif.stat().st_size} bytes")
