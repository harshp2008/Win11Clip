"""Peak memory of the app with large pictures in its history (Win11Clip B59).

    scripts/gui-test/run.sh [--binary PATH] memory.py [MB ...]      (default: 40 10)

The history starts as builds before the picture store wrote it (base64 inside history.json), with
one random picture per size. Each phase reports the peak of the app's process tree (the app, its
WebKit processes and helpers): PSS summed over the tree, sampled every 20 ms, and the app
process's own peak RSS (VmHWM, reset at the start of the phase).
"""

import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

from flows import HISTORY_ROWS, SANDBOX, Check, Flow, Session, inline_image_item, noise_png, text_item

MB = 1_000_000


def tree(root):
    parents = {}
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            text = stat.read_text()
        except OSError:
            continue
        parents[int(stat.parent.name)] = int(text.rsplit(")", 1)[1].split()[1])
    found = [root]
    for pid in found:
        found += [child for child, parent in parents.items() if parent == pid]
    return found


def kb(path, field):
    try:
        for line in Path(path).read_text().splitlines():
            if line.startswith(field + ":"):
                return int(line.split()[1])
    except OSError:
        pass
    return 0


class Peak:
    """Samples the process tree of `pid` while a phase runs."""

    def __init__(self, pid):
        self.pid, self.pss, self.done = pid, 0, False
        for p in tree(pid):
            try:
                Path(f"/proc/{p}/clear_refs").write_text("5")
            except OSError:
                pass
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def run(self):
        while not self.done:
            self.pss = max(self.pss, sum(kb(f"/proc/{p}/smaps_rollup", "Pss") for p in tree(self.pid)))
            time.sleep(0.02)

    def stop(self):
        self.done = True
        self.thread.join()
        return {"tree_pss_mb": round(self.pss * 1024 / MB), "app_peak_rss_mb": round(kb(f"/proc/{self.pid}/status", "VmHWM") * 1024 / MB)}


def helper_peak(tab="clipboard"):
    """What a Super+V costs: the second instance, which hands over to the running app and exits.
    Measured by /usr/bin/time: a child of this script would start at this script's size."""
    report = SANDBOX / "helper-rss"
    subprocess.run(["/usr/bin/time", "-f", "%M", "-o", str(report), str(SANDBOX / "bin/win11clip-bin"), f"--{tab}"],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20, check=True)
    return round(int(report.read_text().split()[-1]) * 1024 / MB)


def main(sizes):
    pictures = []
    for size in sizes:
        side = int((size * MB / 3) ** 0.5)
        pictures.append((noise_png(side, side), side))
    history = [inline_image_item(i + 1, png, side, side) for i, (png, side) in enumerate(pictures)]
    history += [text_item(i, f"W11C-TEST-{i}", i) for i in range(3, 8)]
    results = {"picture_bytes": [len(png) for png, _ in pictures]}

    with Session() as s:
        f = Flow(s, Check("memory"))

        def phase(name, act, settle=3):
            peak = Peak(s.app.pid)
            out = None
            try:
                out = act()
            except Exception as error:  # a build that cannot do a step still gets measured
                out = f"failed: {error!r}"
            time.sleep(settle)
            results[name] = peak.stop()
            if out is not None:
                results[name]["result"] = out
            print("PHASE", name, results[name], flush=True)

        def first_start():
            f.start(history=history)

        # The app must exist before it can be sampled: start it, then watch the start-up.
        f.start(history=[])
        s.app.terminate()
        s.app.wait(10)
        s.start_app("--background", history=history, settings={})
        phase("first_start", lambda: None, settle=8)
        loaded = len(f.saved_history())
        if loaded != len(history):
            raise SystemExit(f"the history did not load: {loaded} of {len(history)} items")

        def open_twice():
            f.open("clipboard")
            s.key(1)  # Escape
            time.sleep(1)
            f.open("clipboard")

        phase("open_popup", open_twice)

        def paste_first_picture():
            f.click_popup(*HISTORY_ROWS[0])
            want = "image %dx%d" % (pictures[0][1], pictures[0][1])
            return "pasted" if f.t.wait_text(lambda x: x == want, 20) else f"target got {f.t.text()!r}"

        phase("paste_largest", paste_first_picture)

        def copy_new_picture():
            side = pictures[-1][1]
            path = SANDBOX / "copy.png"
            path.write_bytes(noise_png(side, side))
            with path.open("rb") as source:  # s.spawn takes no stdin
                owner = subprocess.Popen(["wl-copy", "--foreground", "--type", "image/png"], stdin=source,
                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            owner.name = "wl-copy"
            s.procs.append(owner)
            time.sleep(8)
            return f"history has {len(f.saved_history())} items"

        phase("copy_picture", copy_new_picture)

        results["helper_super_v_peak_rss_mb"] = helper_peak()
        s.app.terminate()
        s.app.wait(10)
        time.sleep(2)

        s.start_app("--background", settings={})
        phase("later_start", lambda: None, settle=8)
        phase("later_open_popup", open_twice)
        results["later_helper_super_v_peak_rss_mb"] = helper_peak()
        results["history_items_at_end"] = len(f.saved_history())
        data = Path(os.environ["HOME"]) / ".local/share/win11clip/history.json"
        results["history_json_mb"] = round(data.stat().st_size / MB, 2)

    print("RESULT", json.dumps(results))


if __name__ == "__main__":
    main([float(a) for a in sys.argv[1:]] or [40, 10])
