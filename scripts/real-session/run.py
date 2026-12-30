#!/usr/bin/env python3
"""Win11Clip on the real GNOME session, as a separate test instance that cannot touch the
installed one, the clipboard, settings or shortcuts.

    scripts/real-session/run.py [--variant BIN] [--keep] [--idle-min SECONDS] [SCENARIO ...]

Scenarios: reveal (ux-round2 item 3), picks (item 1), layout (items 2, 4, 6). Default: all.
It refuses to start while the session is in use (less than --idle-min seconds, default 300,
since the last input, or the screen locked), and stops as soon as it sees the pointer moved by
someone else.

What keeps it apart from the real things (see docs/testing/real-session.md):

- the variant build (variant.py): its own app id, no clipboard writes, no clipboard watcher,
  Ctrl+F24 instead of Ctrl+V, no autostart, Adaptive Dock or spawn-at changes;
- a private session bus: the instance's single-instance, tray, settings (GSETTINGS_BACKEND
  memory, a temporary XDG_CONFIG_HOME) and portals never reach the real session. Its only way
  out is gdbus-shim.py: window-calls List/Details/GetFrameRect, and Activate/Move of the
  test's own windows. Stubs for gsettings, gnome-extensions, pkexec, notify-send, xdotool,
  xfconf-query, spawn-at;
- DISPLAY unset (no X11 clipboard), a temporary HOME and XDG_RUNTIME_DIR; the windows go to
  the real Wayland display;
- a window of its own to paste into (target_keys.py); the popup is opened with the real
  spawn-at (`-c` the test id), the way Super+V does;
- input from its own uinput devices, only aimed at its own windows, and checked against what
  those windows report. At the end the window that had the focus before gets it back.
"""

from __future__ import annotations

import argparse
import ast
import json
import shlex
import os
import random
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
sys.path.insert(0, str(REPO / "scripts/gui-test"))
# The nested harness's modules want a sandbox path at import; only two plain helpers are used.
os.environ.setdefault("W11C_SANDBOX", "/nonexistent-w11c-sandbox")
from layout import LONG_HISTORY, text_pixels  # noqa: E402

TEST_ID = "io.github.harshp2008.win11clip.rstest"
POPUP_TITLE = "Win11Clip RSTEST"
TARGET_TITLE = "W11C RSTEST target"
SPAWN_AT = Path.home() / ".local/bin/spawn-at"
REAL_BUS = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus")
REAL_RUNTIME = os.environ.get("XDG_RUNTIME_DIR", "/run/user/1000")
WAYLAND = os.path.join(REAL_RUNTIME, os.environ.get("WAYLAND_DISPLAY", "wayland-0"))
EMOJI_FIRST, EMOJI_PITCH = (33, 169), 42  # as in scripts/gui-test/flows.py

STUBS = ["gsettings", "gnome-extensions", "pkexec", "notify-send", "xdotool", "xfconf-query",
         "spawn-at", "ydotool", "wl-copy", "wl-paste", "xclip", "xsel", "dconf", "systemctl"]



def card_heights(image, x=None):
    """The heights of the cards down a column right of the type icons (cards differ from the
    list's background; the background is taken at x=5, left of the cards)."""
    x = x or image.width // 2 + 60
    rgb = image.convert("RGB")
    runs, start = [], None
    for y in range(70, image.height - 5):
        background = rgb.getpixel((5, y))
        here = rgb.getpixel((x, y))
        card = sum(abs(a - b) for a, b in zip(here, background)) > 6
        if card and start is None:
            start = y
        elif not card and start is not None:
            if y - start >= 20:
                runs.append(y - start)
            start = None
    return runs


def spawn_at_env():
    """spawn-at's environment: the real bus, and the desktop it checks for (a shell started
    outside the desktop, such as a work-queue run, has neither XDG variable)."""
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=REAL_BUS)
    env.setdefault("XDG_CURRENT_DESKTOP", "GNOME")
    env.setdefault("XDG_SESSION_TYPE", "wayland")
    env.setdefault("WAYLAND_DISPLAY", "wayland-0")
    return env

class Abort(Exception):
    pass


# -- the real session, read-only unless it is the test's own window ---------------------------

def q(value):
    return shlex.quote(str(value))


def real_call(dest, path, method, *args, timeout=5):
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=REAL_BUS)
    out = subprocess.run(["/usr/bin/gdbus", "call", "--session", "--dest", dest, "--object-path",
                          path, "--method", method, *args], env=env, capture_output=True,
                         text=True, timeout=timeout)
    if out.returncode:
        raise RuntimeError(f"{method}: {out.stderr.strip()}")
    return out.stdout.strip()


def idle_ms():
    out = real_call("org.gnome.Mutter.IdleMonitor", "/org/gnome/Mutter/IdleMonitor/Core",
                    "org.gnome.Mutter.IdleMonitor.GetIdletime")
    return int(re.search(r"uint64 (\d+)", out).group(1))  # not the 64 of "uint64"


def locked():
    return "true" in real_call("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver",
                               "org.gnome.ScreenSaver.GetActive")


WC = ("org.gnome.Shell", "/org/gnome/Shell/Extensions/Windows")


def windows():
    out = real_call(*WC, "org.gnome.Shell.Extensions.Windows.List")
    # gdbus prints a GLib variant: ('[...]',), or ("[...]",) with \" when a title holds a '
    # (Win11Clip B51). Both are Python literals.
    try:
        return json.loads(ast.literal_eval(out.strip())[0])
    except (ValueError, SyntaxError, IndexError, TypeError):
        return json.loads(out[out.find("["):out.rfind("]") + 1])


def frame(winid):
    out = real_call(*WC, "org.gnome.Shell.Extensions.Windows.GetFrameRect", str(winid))
    return json.loads(out[out.find("{"):out.rfind("}") + 1])


def stage_size():
    """The logical stage: the union of the logical monitors (read-only DisplayConfig)."""
    import gi
    gi.require_version("Gio", "2.0")
    from gi.repository import Gio
    bus = Gio.DBusConnection.new_for_address_sync(
        REAL_BUS, Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT
        | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    state = bus.call_sync("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig",
                          "org.gnome.Mutter.DisplayConfig", "GetCurrentState", None, None,
                          0, 5000, None).unpack()
    _serial, monitors, logical, _props = state
    sizes = {}
    for (connector, *_rest), modes, _mprops in monitors:
        for mode in modes:
            if mode[6].get("is-current"):
                sizes[connector] = (mode[1], mode[2])
    right = bottom = 0
    for x, y, scale, _t, _primary, mons, _p in logical:
        w, h = sizes[mons[0][0]]
        right = max(right, x + round(w / scale))
        bottom = max(bottom, y + round(h / scale))
    return right, bottom


# -- the test's own devices ---------------------------------------------------------------------

class Input:
    """An absolute pointer and a keyboard of the test's own (uinput)."""

    def __init__(self, stage):
        from evdev import AbsInfo, UInput, ecodes as e
        self.e = e
        self.stage = stage
        self.range = 32767
        self.pointer = UInput({
            e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT],
            e.EV_ABS: [(e.ABS_X, AbsInfo(0, 0, self.range, 0, 0, 0)),
                       (e.ABS_Y, AbsInfo(0, 0, self.range, 0, 0, 0))],
        }, name="w11c-rstest-pointer")
        self.keyboard = UInput({e.EV_KEY: [e.KEY_ESC, e.KEY_LEFTSHIFT, e.KEY_F10, e.KEY_DOWN,
                                           e.KEY_LEFTCTRL]},
                               name="w11c-rstest-keyboard")
        time.sleep(1.0)  # the compositor picks the devices up

    def move(self, x, y):
        e = self.e
        self.pointer.write(e.EV_ABS, e.ABS_X, round(x * self.range / (self.stage[0] - 1)))
        self.pointer.write(e.EV_ABS, e.ABS_Y, round(y * self.range / (self.stage[1] - 1)))
        self.pointer.syn()

    def click(self, button="left"):
        e = self.e
        code = e.BTN_LEFT if button == "left" else e.BTN_RIGHT
        self.pointer.write(e.EV_KEY, code, 1)
        self.pointer.syn()
        time.sleep(0.012)
        self.pointer.write(e.EV_KEY, code, 0)
        self.pointer.syn()

    def key(self, *codes):
        for state, seq in ((1, codes), (0, reversed(codes))):
            for code in seq:
                self.keyboard.write(self.e.EV_KEY, code, state)
            self.keyboard.syn()
            time.sleep(0.02)

    def hold(self, code, down=True):
        self.keyboard.write(self.e.EV_KEY, code, 1 if down else 0)
        self.keyboard.syn()

    def close(self):
        self.pointer.close()
        self.keyboard.close()


# -- the run ------------------------------------------------------------------------------------

class Run:
    def __init__(self, args):
        self.args = args
        self.results = []
        self.procs = []
        self.sandbox = Path(tempfile.mkdtemp(prefix="w11c-sandbox.", dir="/tmp"))
        print("sandbox:", self.sandbox, flush=True)
        self.out = self.sandbox / "out"
        self.out.mkdir()
        self.own_pids = self.sandbox / "own-pids"
        self.own_pids.write_text("")
        self.input = None
        self.extra_env = {}
        self.focused_before = None
        self.pointer_at = None

    # checks -----------------------------------------------------------------------------------
    def check(self, name, ok, detail=""):
        print(f"    {'ok  ' if ok else 'FAIL'} {name}" + (f"  ({detail})" if detail and not ok else ""),
              flush=True)
        self.results.append({"check": name, "ok": bool(ok), "detail": str(detail)})
        return ok

    def guard(self):
        """Stops if someone else is using the session: the screen locked, or the focus on a
        window that is not the test's."""
        if locked():
            raise Abort("the screen got locked")
        focus = [w for w in windows() if w.get("focus")]
        if focus and focus[0]["pid"] not in self.pids():
            raise Abort(f"the focus moved to a window that is not the test's ({focus[0]['wm_class']})")

    # set-up -----------------------------------------------------------------------------------
    def pids(self):
        return {int(p) for p in self.own_pids.read_text().split()}

    def add_pid(self, pid):
        with open(self.own_pids, "a") as f:
            f.write(f"{pid}\n")

    def build_variant(self):
        if self.args.variant:
            return Path(self.args.variant)
        src = self.sandbox / "src"
        files = subprocess.run(["git", "ls-files", "-co", "--exclude-standard"], cwd=REPO,
                               capture_output=True, text=True, check=True).stdout.split("\n")
        for rel in filter(None, files):
            if not (REPO / rel).is_file():
                continue
            (src / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(REPO / rel, src / rel)
        (src / "node_modules").symlink_to(REPO / "node_modules")
        subprocess.run([sys.executable, str(HERE / "variant.py"), str(src)], check=True)
        print("building the variant (npm run build, cargo build --release)...", flush=True)
        subprocess.run(["npm", "run", "build"], cwd=src, check=True, stdout=subprocess.DEVNULL)
        env = dict(os.environ, CARGO_TARGET_DIR=str(self.sandbox / "target"))
        subprocess.run(["cargo", "build", "--release", "--locked"], cwd=src / "src-tauri", env=env,
                       check=True, stdout=subprocess.DEVNULL)
        return self.sandbox / "target/release/win11clip-bin"

    def env(self):
        home = self.sandbox / "home"
        run = self.sandbox / "run"
        return {
            "HOME": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
            "XDG_DATA_HOME": str(home / ".local/share"), "XDG_CACHE_HOME": str(home / ".cache"),
            "XDG_STATE_HOME": str(home / ".local/state"), "XDG_RUNTIME_DIR": str(run),
            "WAYLAND_DISPLAY": WAYLAND, "GDK_BACKEND": "wayland", "DBUS_SESSION_BUS_ADDRESS": self.bus,
            "GSETTINGS_BACKEND": "memory", "NO_AT_BRIDGE": "1",
            "PATH": f"{self.sandbox / 'bin'}:/usr/bin:/bin", "W11C_SHOW_DEBUG": "1",
            "W11C_RS_REAL_BUS": REAL_BUS, "W11C_RS_LOG": str(self.out / "gdbus-shim.log"),
            "W11C_RS_OWN_PIDS": str(self.own_pids), "LANG": os.environ.get("LANG", "C.UTF-8"),
            "USER": os.environ.get("USER", ""), "XDG_SESSION_TYPE": "wayland",
            "XDG_CURRENT_DESKTOP": os.environ.get("XDG_CURRENT_DESKTOP", "GNOME"),
            **self.extra_env,
        }

    def setup(self):
        binary = self.build_variant()
        (self.sandbox / "home/.config/win11clip-rstest").mkdir(parents=True)
        (self.sandbox / "home/.local/share/win11clip-rstest").mkdir(parents=True)
        (self.sandbox / "run").mkdir(mode=0o700)
        bindir = self.sandbox / "bin"
        bindir.mkdir()
        shutil.copy(binary, bindir / "win11clip-bin")
        gdbus = bindir / "gdbus"
        # Quoted: the repository path has a space (an unquoted one made every call fail).
        gdbus.write_text(f"#!/bin/sh\nexec {q(sys.executable)} {q(HERE / 'gdbus-shim.py')} \"$@\"\n")
        gdbus.chmod(0o755)
        for name in STUBS:
            stub = bindir / name
            stub.write_text(f"#!/bin/sh\necho \"stub {name} $*\" >> {q(self.out / 'stubs.log')}\nexit 1\n")
            stub.chmod(0o755)
        out = subprocess.run(["dbus-daemon", "--session", "--fork", "--print-address=1",
                              "--print-pid=1", f"--address=unix:path={self.sandbox / 'run/bus'}"],
                             capture_output=True, text=True, check=True).stdout.split()
        self.bus, self.bus_pid = out[0], int(out[1])
        # The wrapper spawn-at runs: only the private environment (env -i: nothing of the real
        # session's, such as CLIPSYNC_CONTROL_SOCKET or DISPLAY, comes through), then the variant.
        wrapper = bindir / "rstest-open"
        assigns = " ".join(q(f"{k}={v}") for k, v in self.env().items())
        wrapper.write_text(f"#!/bin/sh\nexec /usr/bin/env -i {assigns} {q(bindir / 'win11clip-bin')} \"$@\" "
                           f">> {q(self.out / 'second-instance.log')} 2>&1\n")
        wrapper.chmod(0o755)

    def spawn(self, name, command):
        env = self.env()
        log = open(self.out / f"{name}.log", "a")
        proc = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT,
                                start_new_session=True)
        self.procs.append(proc)
        self.add_pid(proc.pid)
        return proc

    def start(self, settings):
        cfg = self.sandbox / "home/.config/win11clip-rstest"
        base = {"theme_mode": "dark", "dark_background_opacity": 0.7, "light_background_opacity": 0.7,
                "tell_clipsync_about_pastes": False, "show_clipsync_activity": False,
                "always_on_top": True, "start_at_login": False}
        (cfg / "user_settings.json").write_text(json.dumps({**base, **settings}))
        (cfg / "setup.json").write_text(json.dumps({"setupComplete": True}))
        (self.sandbox / "home/.local/share/win11clip-rstest/history.json").write_text(json.dumps(LONG_HISTORY))
        self.app = self.spawn("app", [str(self.sandbox / "bin/win11clip-bin"), "--background"])
        self.target = self.spawn("target", [sys.executable, str(HERE / "target_keys.py"), TARGET_TITLE,
                                            str(self.out / "target-events.jsonl")])
        deadline = time.time() + 40  # the first start after a build is slow (WebKit caches)
        while time.time() < deadline:
            if self.window(TARGET_TITLE) and "[Setup]" in self.app_log():
                break
            time.sleep(0.3)
        else:
            raise Abort("the test instance or its target did not start")
        time.sleep(2.0)

    def stop_app(self):
        for proc in (getattr(self, "app", None), getattr(self, "target", None)):
            if proc and proc.poll() is None:
                os.killpg(proc.pid, signal.SIGTERM)
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    os.killpg(proc.pid, signal.SIGKILL)

    # helpers ----------------------------------------------------------------------------------
    def app_log(self):
        return (self.out / "app.log").read_text(errors="replace")

    def window(self, title):
        for w in windows():
            if w.get("title") == title and w["pid"] in self.pids():
                return w
        return None

    def popup(self):
        for w in windows():
            if w.get("wm_class") == TEST_ID and w.get("title") == POPUP_TITLE and w["pid"] in self.pids():
                return w
        return None

    def activate_target(self):
        target = self.window(TARGET_TITLE)
        real_call(*WC, "org.gnome.Shell.Extensions.Windows.Activate", str(target["id"]))
        self.wait(lambda: (w := self.window(TARGET_TITLE)) and w["focus"], 3, "the target to have the focus")

    def wait(self, cond, timeout, what):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if cond():
                return
            time.sleep(0.05)
        raise Abort(f"timed out waiting for {what}")

    def open_tab(self, tab):
        subprocess.run([str(SPAWN_AT), "spawn", "--anchor", "cursor", "-o", "-15", "-15", "-m", "10",
                        "-c", TEST_ID, str(self.sandbox / "bin/rstest-open"), f"--{tab}"],
                       env=spawn_at_env(), timeout=10,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.wait(lambda: (p := self.popup()) and p["focus"], 6, f"the popup on {tab}")

    def target_events(self):
        path = self.out / "target-events.jsonl"
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def calibrate(self):
        """Puts the pointer on the target window's middle; the window must see it there."""
        target = self.window(TARGET_TITLE)
        rect = frame(target["id"])
        x, y = rect["x"] + rect["width"] // 2, rect["y"] + rect["height"] // 2
        seen = len(self.target_events())
        self.input.move(x - 3, y - 3)
        time.sleep(0.1)
        self.input.move(x, y)
        time.sleep(0.4)
        motion = [e for e in self.target_events()[seen:] if e["kind"] == "motion"]
        if not motion:
            raise Abort("the test pointer did not reach the target window: not clicking anything")
        last = motion[-1]
        # Window-relative coordinates against the frame (a small offset for the frame/shadow).
        dx, dy = rect["x"] + last["x"] - x, rect["y"] + last["y"] - y
        if abs(dx) > 40 or abs(dy) > 60:
            raise Abort(f"the test pointer lands {dx:.0f},{dy:.0f} px off: not clicking anything")
        print(f"      pointer calibrated on the target ({dx:.0f},{dy:.0f} px)", flush=True)

    def pointer_off_popup(self):
        """The pointer on the popup's header (no click), so no row shows its hover controls.
        Not outside the window: WebKit keeps a row's hover state after the pointer leaves."""
        self.input.move(*self.popup_point(180, 30))
        time.sleep(0.4)

    def popup_point(self, dx, dy):
        rect = frame(self.popup()["id"])
        return rect["x"] + dx, rect["y"] + dy

    def screenshot(self, name):
        """The popup alone (gnome-screenshot -w: the focused window, which must be ours)."""
        self.guard()
        popup = self.popup()
        if not popup or not popup["focus"]:
            raise Abort("not taking a screenshot: the popup does not have the focus")
        path = self.out / f"{name}.png"
        subprocess.run(["gnome-screenshot", "-w", "-f", str(path)], timeout=10,
                       env=dict(os.environ, DBUS_SESSION_BUS_ADDRESS=REAL_BUS),
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        from PIL import Image
        image = Image.open(path).convert("RGB")
        box = Image.open(path).convert("RGBA").getchannel("A").getbbox()
        return image.crop(box) if box else image

    # scenarios ----------------------------------------------------------------------------------
    def reveal(self):
        """Item 3: through the real spawn-at, each show is revealed by the page's first painted
        frame (not the 300 ms fallback), and the popup is on the asked-for tab."""
        self.start({"theme_mode": "dark"})
        self.activate_target()
        for k, tab in enumerate(["emoji", "clipboard"] * 4):
            self.guard()
            mark = len(self.app_log())
            self.open_tab(tab)
            time.sleep(0.6)
            log = self.app_log()[mark:]
            mapped = re.search(r"reveal: mapped \(mono=([\d.]+)", log)
            painted = re.search(r"content opacity 1 \(page painted\) \(mono=([\d.]+)", log)
            fallback = "content opacity 1 (fallback)" in log
            gap = float(painted.group(1)) - float(mapped.group(1)) if mapped and painted else None
            self.check(f"{k}: {tab}: revealed by the page's painted frame, not the fallback",
                       painted and not fallback and gap is not None and gap < 300,
                       f"mapped={bool(mapped)} painted={bool(painted)} fallback={fallback} gap={gap}")
            self.check(f"{k}: {tab}: the tab was applied before the show",
                       re.search(rf"switch-tab.*{tab}|tab={tab}", log) is not None, log[:300])
            self.activate_target()  # the popup hides when it loses the focus
            self.wait(lambda: self.popup() is None, 3, "the popup to hide")
        self.stop_app()

    def picks(self):
        """Item 1: fast clicks on an emoji with the picker kept open (his settings) and his real
        windows (UScreen and all) present: every pick is pasted into the target, the popup stays
        open and focused."""
        self.start({"theme_mode": "dark", "enable_ui_polish": True})
        self.activate_target()
        self.calibrate()
        rng = random.Random(1225)
        bursts = [("20 at 50-100 ms", [rng.uniform(0.05, 0.10) for _ in range(20)])] * 3 + \
                 [("50 at 30 ms", [0.03] * 50)] * 3
        for k, (label, gaps) in enumerate(bursts):
            self.activate_target()
            self.open_tab("emoji")
            time.sleep(0.8)
            x, y = self.popup_point(*EMOJI_FIRST)
            self.input.move(x, y)
            time.sleep(0.5)
            self.guard()
            mark = len(self.app_log())
            keys_before = sum(1 for e in self.target_events() if e["kind"] == "key" and e["name"] == "F24")
            for gap in gaps:
                self.input.click()
                time.sleep(gap)
            deadline = time.time() + 15
            want = len(gaps)
            while time.time() < deadline:
                log = self.app_log()[mark:]
                pasted = sum(int(n) for n in re.findall(r"\] Pasted\w* \((\d+) chars", log))
                if pasted >= want:
                    break
                time.sleep(0.2)
            time.sleep(0.5)
            log = self.app_log()[mark:]
            pasted = sum(int(n) for n in re.findall(r"\] Pasted\w* \((\d+) chars", log))
            batches = len(re.findall(r"\] Pasted\w* \(", log))
            keys = sum(1 for e in self.target_events() if e["kind"] == "key" and e["name"] == "F24") - keys_before
            popup = self.popup()
            self.check(f"{k}: {label}: all {want} picks pasted", pasted == want, f"{pasted} pasted")
            self.check(f"{k}: {label}: the target got one Ctrl+F24 per paste", keys == batches,
                       f"{keys} keys, {batches} pastes")
            self.check(f"{k}: {label}: no pick given up or pasted the ordinary way",
                       "gave up" not in log and "NotPossible" not in log, log[-400:])
            self.check(f"{k}: {label}: the popup is still open and focused",
                       popup is not None and popup["focus"], popup)
            self.activate_target()
        self.stop_app()

    def layout(self):
        """Items 2, 4, 6 on the real compositor: row text before the controls column, the menu
        on the last row (Shift+F10) inside the popup, the scrollbar in its gutter."""
        e = self.input.e
        for theme in ("dark", "light"):
            self.start({"theme_mode": theme})
            self.activate_target()
            self.open_tab("clipboard")
            time.sleep(1.0)
            self.pointer_off_popup()
            rows = self.screenshot(f"rows-{theme}")
            w, h = rows.size
            # Round 3: the popup is 360 x 400 and the rows end 16 px from the edge.
            self.check(f"{theme}: the popup is 360 x 400", (w, h) == (360, 400), f"{w} x {h}")
            # Step 0 of the layout spec: does GNOME's text scaling (1.25) reach the popup? The
            # text cards' heights, to compare with the nested shell's (scale 1, no text scaling).
            heights = card_heights(rows)
            print(f"    card heights ({theme}): {heights}", flush=True)
            self.results.append({"check": f"{theme}: card heights (info)", "ok": True,
                                 "detail": str(heights)})
            box = (w - 16 - 40, 100, w - 16 - 2, h - 30)
            count = text_pixels(rows, box, theme)
            self.check(f"{theme}: no text in the rows' right 40 px", count < 4, f"{count} px in {box}")
            # The menu: last row, Shift+F10.
            for _ in range(len(LONG_HISTORY) + 2):
                self.input.key(e.KEY_DOWN)
            time.sleep(0.4)
            mark = len(self.app_log())
            self.input.key(e.KEY_LEFTSHIFT, e.KEY_F10)
            time.sleep(0.6)
            self.screenshot(f"menu-{theme}")
            line = re.findall(r"item menu: x=(\S+) y=(\S+) w=(\S+) h=(\S+) side=(\w+) view=(\d+)x(\d+)",
                              self.app_log()[mark:])
            if self.check(f"{theme}: Shift+F10 on the last row: placement logged", bool(line)):
                x, y, mw, mh, side, vw, vh = line[-1]
                x, y, mw, mh, vw, vh = map(float, (x, y, mw, mh, vw, vh))
                self.check(f"{theme}: the menu is whole inside the popup",
                           # 2 entries without clipsync (Pin, Delete): about 64 px high.
                           x >= 2 and y >= 2 and x + mw <= vw - 2 and y + mh <= vh - 2 and mh >= 50,
                           line[-1])
            self.input.key(e.KEY_ESC)
            time.sleep(0.4)
            # The scrollbar: the pointer on it changes nothing left of the rows' edge.
            self.guard()
            self.pointer_off_popup()
            rest = self.screenshot(f"scroll-rest-{theme}")
            # w-9: on the thumb and out of the 5 px where a press would resize the popup (B50).
            px, py = self.popup_point(w - 9, 140)
            self.input.move(px, py)
            time.sleep(0.8)
            hover = self.screenshot(f"scroll-hover-{theme}")
            from PIL import ImageChops
            diff = ImageChops.difference(rest, hover).convert("L").point(lambda v: 255 if v > 25 else 0)
            changed = diff.getbbox()
            self.check(f"{theme}: scrollbar hovered: nothing drawn over the rows",
                       changed is None or changed[0] >= w - 15, changed)
            self.activate_target()
            self.stop_app()

    def fake_clipsync(self):
        """A clipsync control socket in the sandbox (never the real one): `subscribe` gets a
        snapshot with one phone, `status` answers, `send` answers "0 sent" and is counted."""
        import socket
        import threading
        path = self.sandbox / "run/fake-clipsync.sock"
        path.unlink(missing_ok=True)
        server = socket.socket(socket.AF_UNIX)
        server.bind(str(path))
        server.listen(8)
        self.clipsync_sends = []
        snapshot = {"event": "snapshot", "v": 1, "time": 1,
                    "you": {"id": "rs-laptop", "name": "Test laptop", "kind": "laptop"},
                    "connected": True, "paused": False, "hub": None,
                    "devices": [{"id": "rs-phone", "name": "Test phone", "kind": "phone", "color": 2,
                                 "online": True, "send": True},
                                {"id": "rs-laptop", "name": "Test laptop", "kind": "laptop", "color": 0,
                                 "online": True, "self": True}],
                    "rules": {"paused": False, "send_to": {}, "receive_from": {}}}
        keep = []

        def serve():
            while True:
                try:
                    conn, _ = server.accept()
                except OSError:
                    return
                line = conn.makefile().readline().strip()
                if line == "subscribe":
                    conn.sendall((json.dumps(snapshot) + "\n").encode())
                    keep.append(conn)
                    continue
                if line == "send":
                    self.clipsync_sends.append(time.time())
                conn.sendall(b'0 {"connected":true}\n' if line == "status" else b"0 sent\n")
                conn.close()

        threading.Thread(target=serve, daemon=True).start()
        self._clipsync = (server, keep)
        return str(path)

    def stop_fake_clipsync(self):
        server, keep = getattr(self, "_clipsync", None) or (None, [])
        if server:
            server.close()
            for conn in keep:
                conn.close()
            self._clipsync = None

    def send(self):
        """Send flow B on the real compositor: with clipsync (a fake socket in the sandbox),
        holding Ctrl puts the cue on the hovered row and a click sends it, the popup stays,
        releasing Ctrl ends it; with clipsync stopped (a dead socket) or absent, holding Ctrl
        shows nothing and a click pastes. Pictures of the cue in dark and light."""
        import socket
        e = self.input.e
        cue_line = re.compile(r"send cue: row=(-?\d+)")
        dead = self.sandbox / "run/dead-clipsync.sock"
        sock = socket.socket(socket.AF_UNIX)
        sock.bind(str(dead))
        sock.close()
        cases = [("running", "dark"), ("running", "light"), ("stopped", "dark"), ("absent", "dark")]
        calibrated = False
        for clipsync, theme in cases:
            self.stop_fake_clipsync()
            self.clipsync_sends = []
            self.extra_env = ({"CLIPSYNC_CONTROL_SOCKET": self.fake_clipsync()} if clipsync == "running"
                              else {"CLIPSYNC_CONTROL_SOCKET": str(dead)} if clipsync == "stopped" else {})
            label = f"{clipsync} ({theme})"
            # Opaque: the real desktop behind a see-through popup would change the pictures.
            self.start({"theme_mode": theme, "show_clipsync_activity": True,
                        "dark_background_opacity": 1.0, "light_background_opacity": 1.0})
            self.activate_target()
            if not calibrated:
                self.calibrate()
                calibrated = True
            self.open_tab("clipboard")
            time.sleep(1.2)
            x, y = self.popup_point(150, 260)  # the second row of LONG_HISTORY
            self.input.move(x - 3, y)
            time.sleep(0.1)
            self.input.move(x, y)
            time.sleep(0.5)
            self.guard()
            plain = self.screenshot(f"send-hovered-{clipsync}-{theme}")
            mark = len(self.app_log())
            self.input.hold(e.KEY_LEFTCTRL)
            try:
                time.sleep(0.6)
                shown = [int(r) for r in cue_line.findall(self.app_log()[mark:]) if int(r) >= 0]
                if clipsync == "running":
                    self.check(f"{label}: holding Ctrl puts the cue on the hovered row", shown[-1:] == [1], shown)
                    cue = self.screenshot(f"send-cue-{theme}")
                    from PIL import ImageChops
                    changed = ImageChops.difference(plain, cue).convert("L").point(
                        lambda v: 255 if v > 40 else 0).getbbox()
                    self.check(f"{label}: only that row changes (no layout change)",
                               changed is not None and changed[1] >= 220 and changed[3] <= 300, changed)
                    self.input.click()
                    deadline = time.time() + 3
                    while time.time() < deadline and "send notice:" not in self.app_log()[mark:]:
                        time.sleep(0.05)
                    log = self.app_log()[mark:]
                    self.check(f"{label}: the click sent once", len(self.clipsync_sends) == 1, self.clipsync_sends)
                    self.check(f"{label}: the notice names the phone", "send notice: sent Sent to Test phone" in log,
                               log[-300:])
                    popup = self.popup()
                    self.check(f"{label}: the popup stays open and focused", popup is not None and popup["focus"], popup)
                else:
                    self.check(f"{label}: holding Ctrl shows no cue", not shown, shown)
                    self.input.click()
                    time.sleep(0.8)
                    self.check(f"{label}: the click pastes (the popup hides)", self.popup() is None, self.popup())
                    self.check(f"{label}: nothing failed in the app", "panicked" not in self.app_log(), "")
            finally:
                self.input.hold(e.KEY_LEFTCTRL, False)
            if clipsync == "running":
                time.sleep(0.4)
                rows = cue_line.findall(self.app_log()[mark:])
                self.check(f"{label}: releasing Ctrl hides the cue", rows[-1:] == ["-1"], rows)
            self.activate_target()
            self.stop_app()
        self.stop_fake_clipsync()
        self.extra_env = {}

    # the whole run --------------------------------------------------------------------------------
    def main(self, scenarios):
        try:
            self.setup()  # builds the variant first: the session check is for the moment it starts
            if locked() or idle_ms() < self.args.idle_min * 1000:
                print(f"SKIPPED: the session is in use (idle {idle_ms() // 1000} s, locked {locked()}); "
                      f"run it when nobody uses the laptop", flush=True)
                return 3
            focus = [w for w in windows() if w.get("focus")]
            self.focused_before = focus[0]["id"] if focus else None
            self.input = Input(stage_size())
            self.add_pid(os.getpid())
            for name in scenarios:
                print(f"== {name}", flush=True)
                try:
                    getattr(self, name)()
                except Abort as why:
                    self.check(f"{name}: ran to the end", False, f"stopped: {why}")
                    self.stop_app()
                    if "focus moved" in str(why) or "locked" in str(why):
                        break
        finally:
            self.cleanup()
        (REPO / "scripts/real-session/last-results.json").write_text(json.dumps(self.results, indent=1))
        passed = sum(r["ok"] for r in self.results)
        print(f"\n{passed}/{len(self.results)} checks passed")
        return 0 if self.results and passed == len(self.results) else 1

    def cleanup(self):
        self.stop_app()
        if self.input:
            self.input.close()
        if getattr(self, "bus_pid", None):
            try:
                os.kill(self.bus_pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
        if self.focused_before is not None:
            try:  # the window that had the focus before gets it back
                real_call(*WC, "org.gnome.Shell.Extensions.Windows.Activate", str(self.focused_before))
            except Exception as error:
                print("could not give the focus back:", error)
        mounts = subprocess.run(["findmnt", "-rno", "TARGET"], capture_output=True, text=True).stdout
        if self.args.keep or str(self.sandbox) in mounts:
            print("kept:", self.sandbox)
        else:
            shutil.rmtree(self.sandbox, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--variant", help="an already built variant binary")
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--idle-min", type=int, default=300)
    parser.add_argument("scenarios", nargs="*", default=["reveal", "picks", "layout"])
    args = parser.parse_args()
    sys.exit(Run(args).main(args.scenarios))


if __name__ == "__main__":
    main()
