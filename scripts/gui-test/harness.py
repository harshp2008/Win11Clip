"""Drives the real Win11Clip binary in a nested GNOME Shell. Used through run.sh only.

Everything here runs inside run.sh's sandbox, so "the clipboard", "the keyboard" and "HOME" are
the sandbox's own.
"""

from __future__ import annotations

import json
import os
import socket
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

SANDBOX = Path(os.environ["W11C_SANDBOX"])
OUT = SANDBOX / "out"
HOME = Path(os.environ["HOME"])
HERE = Path(__file__).resolve().parent
APP_ID = "io.github.harshp2008.win11clip"
DATA = HOME / ".local/share/win11clip"
CONFIG = HOME / ".config/win11clip"
EXTENSIONS = [
    "w11c-test@win11clip.invalid",
    "window-calls@domandoman.xyz",
    "win11-clipboard-bridge@harshp2008.github.com",
    "spawn-at@harsh.local",
]
# run.sh's W11C_EXTRA_EXTENSIONS: more of a real desktop's extensions, also enabled.
EXTENSIONS += [e for e in os.environ.get("W11C_EXTRA_EXTENSIONS", "").split() if e not in EXTENSIONS]
EVENT = struct.Struct("llHHi")


def wait_for(check, timeout=10.0, what="condition", interval=0.02):
    deadline = time.monotonic() + timeout
    while True:
        value = check()
        if value:
            return value
        if time.monotonic() > deadline:
            raise TimeoutError(f"timed out after {timeout}s waiting for {what}")
        time.sleep(interval)


class Session:
    """A nested GNOME Shell with the app's extensions, plus the redirected virtual keyboard."""

    def __init__(self, extensions=None, size="1280x800"):
        self.procs = []
        self.keys = []  # (monotonic seconds, evdev code, value) as the app sent them
        self.extensions = EXTENSIONS if extensions is None else ["w11c-test@win11clip.invalid", *extensions]
        self.size = size

    # -- processes -------------------------------------------------------------

    def spawn(self, name, args, **env):
        log = open(OUT / f"{name}.log", "a")
        proc = subprocess.Popen(args, stdout=log, stderr=subprocess.STDOUT, env={**os.environ, **env})
        proc.name = name
        self.procs.append(proc)
        return proc

    def __enter__(self):
        settings = HOME / ".config/glib-2.0/settings"
        settings.mkdir(parents=True, exist_ok=True)
        (settings / "keyfile").write_text(
            "[org/gnome/shell]\n"
            f"enabled-extensions={self.extensions!r}\n"
            "disable-user-extensions=false\n"
            "welcome-dialog-last-shown-version='999'\n"
            "[org/gnome/desktop/interface]\nenable-animations=true\ncolor-scheme='prefer-dark'\n"
        )
        os.environ["GSETTINGS_BACKEND"] = "keyfile"
        # A "system bus" with nothing on it: the shell must not reach the real logind.
        config = SANDBOX / "empty-bus.conf"
        config.write_text(
            "<busconfig><type>session</type>"
            f"<listen>unix:path={SANDBOX}/system-bus.sock</listen>"
            '<policy context="default"><allow send_destination="*" eavesdrop="true"/>'
            '<allow eavesdrop="true"/><allow own="*"/></policy></busconfig>'
        )
        system = subprocess.Popen(
            ["dbus-daemon", f"--config-file={config}", "--nofork", "--print-address=1"],
            stdout=subprocess.PIPE, text=True,
        )
        self.procs.append(system)
        os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = system.stdout.readline().strip()
        threading.Thread(target=self._relay_keys, daemon=True).start()
        self.shell = self.spawn(
            "gnome-shell",
            ["gnome-shell", "--headless", "--wayland", "--virtual-monitor", self.size],
        )
        try:
            wait_for(self._shell_ready, 40, "the nested GNOME Shell", 0.2)
            # The shell starts in the overview; hiding it only sticks once it has fully opened.
            wait_for(self._overview_closed, 15, "the overview to close", 0.2)
        except Exception:
            print((OUT / "gnome-shell.log").read_text()[-3000:], file=sys.stderr)
            raise
        os.environ["WAYLAND_DISPLAY"] = self.eval("return T.GLib.getenv('WAYLAND_DISPLAY')") or "wayland-0"
        os.environ["DISPLAY"] = self.eval("return T.GLib.getenv('DISPLAY')") or ":0"
        # Mutter's Xwayland wants its cookie; without it every X11 client (arboard too) fails.
        xauth = self.eval("return T.GLib.getenv('XAUTHORITY')")
        if xauth:
            os.environ["XAUTHORITY"] = xauth
        return self

    def __exit__(self, *_):
        for server in (getattr(self, "_server", None), getattr(self, "_clipsync_server", None)):
            if server:
                server.close()
        for proc in reversed(self.procs):
            if proc.poll() is None:
                proc.terminate()
        for proc in reversed(self.procs):
            try:
                proc.wait(3)
            except subprocess.TimeoutExpired:
                proc.kill()

    def _shell_ready(self):
        if self.shell.poll() is not None:
            raise RuntimeError(f"gnome-shell exited with {self.shell.returncode}")
        try:
            return self.eval("return T.Main.layoutManager._startingUp === false")
        except RuntimeError:
            return False

    def _overview_closed(self):
        if self.eval("return T.Main.overview.visible || T.Main.modalCount > 0"):
            self.eval("T.Main.overview.hide()")
            return False
        return True

    # -- the shell -------------------------------------------------------------

    def eval(self, code):
        done = subprocess.run(
            ["gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
             "/org/win11clip/Test", "--method", "org.win11clip.Test.Eval", "--", json.dumps(code)],
            capture_output=True, text=True,
        )
        if done.returncode:
            raise RuntimeError(done.stderr.strip())
        import ast
        reply = json.loads(ast.literal_eval(done.stdout.strip())[0])
        if "error" in reply:
            raise RuntimeError(reply["error"])
        return reply["ok"]

    def windows(self):
        return self.eval(
            "return global.get_window_actors().map(a => a.meta_window).map(w => {"
            "const r = w.get_frame_rect(); return {id: w.get_id(), cls: w.get_wm_class(), title: w.get_title(),"
            "focus: w.has_focus(), above: w.is_above(), x: r.x, y: r.y, w: r.width, h: r.height, pid: w.get_pid()}})"
        )

    def window(self, title):
        return next((w for w in self.windows() if w["title"] == title), None)

    def focused(self):
        return self.eval("return global.display.focus_window ? global.display.focus_window.get_title() : null")

    def focus_log(self, clear=False):
        log = self.eval("return T.focusLog")
        if clear:
            self.eval("T.focusLog.length = 0")
        return log

    def toasts(self):
        return self.eval("return T.toasts")

    def move(self, x, y):
        self.eval(f"T.pointer.notify_absolute_motion(T.now(), {x}, {y})")

    def click(self, x, y):
        self.move(x, y)
        time.sleep(0.05)
        self.eval("T.pointer.notify_button(T.now(), 1, 1)")
        time.sleep(0.03)
        self.eval("T.pointer.notify_button(T.now(), 1, 0)")

    def scroll(self, x, y, steps):
        """Mouse-wheel steps at (x, y): positive scrolls down."""
        self.move(x, y)
        time.sleep(0.05)
        direction = "DOWN" if steps > 0 else "UP"
        for _ in range(abs(steps)):
            self.eval(f"T.pointer.notify_discrete_scroll(T.now(), T.Clutter.ScrollDirection.{direction},"
                      " T.Clutter.ScrollSource.WHEEL)")
            time.sleep(0.05)

    def key(self, *codes):
        """Press evdev key codes together, then release them."""
        for state, seq in ((1, codes), (0, reversed(codes))):
            for code in seq:
                self.eval(f"T.keyboard.notify_key(T.now(), {code}, {state})")
        time.sleep(0.02)

    def type(self, text):
        for char in text:
            self.eval(
                f"const k = T.Clutter.unicode_to_keysym({ord(char)});"
                "T.keyboard.notify_keyval(T.now(), k, 1); T.keyboard.notify_keyval(T.now(), k, 0)"
            )

    def shot(self, name):
        path = OUT / f"{name}.png"
        self.eval(f"T.shot({json.dumps(str(path))})")
        wait_for(lambda: Path(f"{path}.done").exists(), 5, "screenshot")
        Path(f"{path}.done").unlink()
        return path

    # -- the app's virtual keyboard ---------------------------------------------

    def _relay_keys(self):
        # One socket per session: a later session must not record into an earlier one.
        path = os.environ["W11C_TEST_UINPUT_SOCKET"]
        Path(path).unlink(missing_ok=True)
        server = self._server = socket.socket(socket.AF_UNIX)
        server.bind(path)
        server.listen()
        while True:
            conn, _ = server.accept()
            threading.Thread(target=self._relay_one, args=(conn,), daemon=True).start()

    def _relay_one(self, conn):
        buffer = b""
        frame = []
        while data := conn.recv(4096):
            buffer += data
            # UI_DEV_SETUP goes through ioctl; older setups write a struct first. Only events here.
            while len(buffer) >= EVENT.size:
                _s, _u, kind, code, value = EVENT.unpack(buffer[: EVENT.size])
                buffer = buffer[EVENT.size:]
                if kind == 1:
                    frame.append((code, value))
                    self.keys.append((time.monotonic(), code, value))
                elif kind == 0 and frame:
                    self.eval("".join(f"T.keyboard.notify_key(T.now(), {c}, {v});" for c, v in frame))
                    frame = []

    # -- a fake clipsync control socket ------------------------------------------

    def fake_clipsync(self):
        """A control socket like clipsync's: `subscribe` gets a snapshot with one phone, every
        other request (`ignore-next`, `send`) is answered with self.clipsync_reply ("0 sent";
        set it to try clipsync's other answers) and recorded in self.clipsync_requests. Pass
        the returned path as CLIPSYNC_CONTROL_SOCKET. stop_fake_clipsync() stops it, as if
        clipsync quit."""
        path = SANDBOX / "clipsync-control.sock"
        path.unlink(missing_ok=True)
        server = socket.socket(socket.AF_UNIX)
        server.bind(str(path))
        server.listen(8)
        self.clipsync_requests = []
        self.clipsync_reply = "0 sent"
        snapshot = {"event": "snapshot", "v": 1, "time": 1,
                    "you": {"id": "test-laptop", "name": "Test laptop", "kind": "laptop"},
                    "connected": True, "paused": False, "hub": None,
                    "devices": [{"id": "test-phone", "name": "Test phone", "kind": "phone", "color": 2,
                                 "online": True},
                                {"id": "test-laptop", "name": "Test laptop", "kind": "laptop", "color": 0,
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
                    keep.append(conn)  # the feed stays open
                    continue
                self.clipsync_requests.append((time.monotonic(), line))
                # `status` (asked before a send) always answers; the rest get clipsync_reply.
                reply = '0 {"connected":true}' if line == "status" else self.clipsync_reply
                conn.sendall((reply + "\n").encode())
                conn.close()

        threading.Thread(target=serve, daemon=True).start()
        self._clipsync_server = server
        self._clipsync_feeds = keep
        self._clipsync_path = path
        return str(path)

    def stop_fake_clipsync(self):
        """clipsync quits: the feed connections close and the socket goes away."""
        self._clipsync_server.close()
        for conn in self._clipsync_feeds:
            try:
                conn.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            conn.close()
        self._clipsync_path.unlink(missing_ok=True)

    def stale_clipsync_socket(self):
        """A socket file that nothing listens on, as a stopped or crashed clipsync leaves it:
        connecting is refused. Pass the returned path as CLIPSYNC_CONTROL_SOCKET."""
        path = SANDBOX / "clipsync-stale.sock"
        path.unlink(missing_ok=True)
        dead = socket.socket(socket.AF_UNIX)
        dead.bind(str(path))
        dead.close()
        return str(path)

    # -- the app ---------------------------------------------------------------

    def start_app(self, *args, name="app", settings=None, history=None, **env):
        CONFIG.mkdir(parents=True, exist_ok=True)
        DATA.mkdir(parents=True, exist_ok=True)
        if settings is not None:
            base = {"theme_mode": "dark", "dark_background_opacity": 0.7, "light_background_opacity": 0.7}
            (CONFIG / "user_settings.json").write_text(json.dumps({**base, **settings}))
        if history is not None:
            (DATA / "history.json").write_text(json.dumps(history))
        (CONFIG / "setup.json").write_text(json.dumps({"setupComplete": True}))
        self.app = self.spawn(
            name, [str(SANDBOX / "bin/win11clip-bin"), *args],
            LD_PRELOAD=str(SANDBOX / "uinput_shim.so"), RUST_BACKTRACE="1", **env,
        )
        return self.app

    def open_tab(self, tab, timeout=8, spawn_at=False):
        """What the shortcut does. Without `spawn_at` the second instance is started directly
        (no placement); with it, through spawn-at exactly as Harsh's Super+V binding does
        (`spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c APP_ID win11clip --TAB`)."""
        command = [str(SANDBOX / "bin/win11clip-bin"), f"--{tab}"]
        if spawn_at:
            command = [str(SANDBOX / "bin/spawn-at.real"), "spawn", "--anchor", "cursor", "-o", "-15", "-15",
                       "-m", "10", "-c", APP_ID, *command]
        with open(OUT / "second-instance.log", "a") as log:
            log.write(f"--- {time.monotonic():.3f} {' '.join(command[-2:])}\n")
            log.flush()
            subprocess.run(command, timeout=10, stdout=log, stderr=subprocess.STDOUT)
        return wait_for(self.popup_focused, timeout, "the popup to be focused")

    def popup(self):
        return next((w for w in self.windows() if w["title"] == "Win11Clip"), None)

    def popup_focused(self):
        popup = self.popup()
        return popup if popup and popup["focus"] else None

    def app_log(self):
        return (OUT / "app.log").read_text()

    # -- windows to paste into --------------------------------------------------

    def target(self, kind, title=None):
        return Target(self, kind, title or f"target-{kind}")


class Target:
    """A window of its own that writes what it contains to a file on every change."""

    def __init__(self, session, kind, title):
        self.session, self.title = session, title
        self.file = OUT / f"{title}.txt"
        self.file.write_text("")
        Path(str(self.file) + ".timeline").write_text("")
        Path(str(self.file) + ".html").unlink(missing_ok=True)
        env = {"GDK_BACKEND": "x11"} if kind.endswith("-x11") else {"GDK_BACKEND": "wayland"}
        self.proc = session.spawn(
            title, [sys.executable, str(HERE / "target.py"), kind.removesuffix("-x11"), title, str(self.file)], **env
        )
        wait_for(lambda: (session.window(title) or {}).get("w"), 15, f"window {title}")
        self.focus()

    def focus(self):
        window = self.session.window(self.title)
        self.session.click(window["x"] + window["w"] // 2, window["y"] + window["h"] - 40)
        wait_for(lambda: self.session.focused() == self.title, 5, f"{self.title} to be focused")

    def text(self):
        return self.file.read_text()

    def html(self):
        """The text/html the clipboard offered at the last paste (gtk4 target), or ""."""
        path = Path(str(self.file) + ".html")
        return path.read_text(errors="replace") if path.exists() else ""

    def timeline(self):
        """Every change of the text so far: [(CLOCK_MONOTONIC ms, text)]."""
        path = Path(str(self.file) + ".timeline")
        if not path.exists():
            return []
        return [tuple(json.loads(line)) for line in path.read_text().splitlines() if line.strip()]

    def wait_text(self, check, timeout=4):
        try:
            return wait_for(lambda: check(self.text()) and self.text(), timeout, "text", 0.02)
        except TimeoutError:
            return None

    def close(self):
        self.proc.terminate()
        self.proc.wait(5)
