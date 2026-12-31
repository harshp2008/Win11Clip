"""The checks behind run.sh: Win11Clip against a throwaway clipsync group, or a scripted feed.

Every process gets an environment built from scratch (no WAYLAND_DISPLAY, no real D-Bus, no
real XDG_RUNTIME_DIR); Win11Clip itself runs in bwrap with a minimal /dev (no /dev/uinput)
and an empty /run/user/<uid>, so it cannot see your desktop, your clipsync or your bus.
"""

import base64
import io
import json
import os
import signal
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

SANDBOX = Path(os.environ["W11C_SANDBOX"])
BINARY = os.environ["W11C_BINARY"]
LAB = os.environ["W11C_LAB"]
OUT = Path(os.environ["W11C_OUT"])
MODE = os.environ["W11C_MODE"]

HOME = SANDBOX / "home"
RUN = SANDBOX / "run"
LOGS = SANDBOX / "logs"
DATA = HOME / ".local/share/win11clip"
CONFIG = HOME / ".config/win11clip"
GROUP = "w11c-live-test"  # made up; never a real group
PHONE_ID, LAPTOP_ID, RELAY_ID = "w11c-test-phone", "w11c-test-laptop", "w11c-test-relay"

procs = []
results = []

# Results go to disk as they come (Harsh, 31 Dec: readable mid-run, resumable): each check is a
# line in out/<run>-results.jsonl the moment it is made, out/<run>-summary.md is rewritten after
# it, and a finished case gets a {"case_done": ...} line. With W11C_RESUME=1 (run.sh --resume)
# the file is kept and the cases already done are skipped (run_case); otherwise it starts empty.
RUN_NAME = os.environ.get("W11C_RUN") or (
    f"tiles-{os.environ.get('W11C_THEME', 'dark')}" if MODE == "tiles" else MODE)
LIVE = OUT / f"{RUN_NAME}-results.jsonl"
LIVE_SUMMARY = OUT / f"{RUN_NAME}-summary.md"
RESUME = os.environ.get("W11C_RESUME") == "1"
case_now = None


def _earlier():
    try:
        return [json.loads(line) for line in LIVE.read_text().splitlines() if line.strip()]
    except (FileNotFoundError, ValueError):
        return []


def _record(line):
    with LIVE.open("a") as f:
        f.write(json.dumps(line) + "\n")
        f.flush()
        os.fsync(f.fileno())
    lines = _earlier()
    checks = [x for x in lines if "check" in x]
    done = [x["case_done"] for x in lines if "case_done" in x]
    failed = [x for x in checks if not x["ok"]]
    text = [f"# {RUN_NAME}: {sum(x['ok'] for x in checks)}/{len(checks)} checks passed",
            "", f"Updated {time.strftime('%Y-%m-%d %H:%M:%S')}; cases done: "
            + (", ".join(done) or "none"), ""]
    if checks:
        text.append(f"Last: {'PASS' if checks[-1]['ok'] else 'FAIL'} {checks[-1]['check']}")
    if failed:
        text += ["", "## Failed", ""] + [f"- {x.get('case') or '-'}: {x['check']} "
                                         f"({x['detail'][:160]})" for x in failed]
    LIVE_SUMMARY.write_text("\n".join(text) + "\n")


def check(name, ok, detail=""):
    line = {"check": name, "ok": bool(ok), "detail": str(detail)[:300], "case": case_now,
            "at": time.strftime("%H:%M:%S")}
    results.append(line)
    _record(line)
    print(f"   {'PASS' if ok else 'FAIL'} {name}" + (f"  ({detail})" if detail and not ok else ""),
          flush=True)
    return ok


def run_case(name, fn, *args):
    """Runs one case unless a resumed run already finished it. Returns fn's value (None when
    skipped)."""
    global case_now
    if RESUME and any(x.get("case_done") == name for x in _earlier()):
        print(f"   (skipped {name}: done in an earlier run)", flush=True)
        return None
    case_now = name
    print(f" case {name}", flush=True)
    try:
        return fn(*args)
    finally:
        _record({"case_done": name, "at": time.strftime("%H:%M:%S")})
        case_now = None


if not RESUME:
    LIVE.unlink(missing_ok=True)


def wait(predicate, timeout, step=0.1):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = predicate()
        if value:
            return value
        time.sleep(step)
    return predicate()


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


for folder in (HOME, LOGS, DATA, CONFIG, SANDBOX / "bin", SANDBOX / "state"):
    folder.mkdir(parents=True, exist_ok=True)
RUN.mkdir(mode=0o700, exist_ok=True)


def base_env(**extra):
    env = {
        "PATH": f"{SANDBOX / 'bin'}:/usr/bin:/bin",
        "HOME": str(HOME),
        "XDG_CONFIG_HOME": str(HOME / ".config"),
        "XDG_DATA_HOME": str(HOME / ".local/share"),
        "XDG_CACHE_HOME": str(HOME / ".cache"),
        "XDG_STATE_HOME": str(HOME / ".local/state"),
        "XDG_RUNTIME_DIR": str(RUN),
        "GSETTINGS_BACKEND": "memory",
        "LANG": "C.UTF-8",
        "PYTHONDONTWRITEBYTECODE": "1",
        "NO_AT_BRIDGE": "1",
    }
    env.update({k: str(v) for k, v in extra.items()})
    return env


def spawn(name, argv, env):
    log = open(LOGS / f"{name}.log", "w")
    p = subprocess.Popen(argv, env=env, stdout=log, stderr=subprocess.STDOUT,
                         stdin=subprocess.DEVNULL, start_new_session=True)
    procs.append((name, p))
    return p


def stop(name):
    for n, p in procs:
        if n == name and p.poll() is None:
            os.killpg(p.pid, signal.SIGTERM)
            try:
                p.wait(5)
            except subprocess.TimeoutExpired:
                os.killpg(p.pid, signal.SIGKILL)


def log_text(name):
    try:
        return (LOGS / f"{name}.log").read_text(errors="replace")
    except FileNotFoundError:
        return ""


def xvfb():
    r, w = os.pipe()
    p = subprocess.Popen(["Xvfb", "-displayfd", str(w), "-screen", "0", "1280x800x24",
                          "-nolisten", "tcp"], pass_fds=[w], stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL, start_new_session=True)
    os.close(w)
    number = os.read(r, 16).decode().strip()
    os.close(r)
    procs.append((f"xvfb{number}", p))
    return f":{number}"


def private_bus():
    p = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address=1"],
                         stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                         env=base_env(), start_new_session=True)
    procs.append(("dbus", p))
    return p.stdout.readline().decode().strip()


def request(sock, line, timeout=3):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(timeout)
        s.connect(str(sock))
        s.sendall(line.encode() + b"\n")
        data = b""
        while not data.endswith(b"\n"):
            chunk = s.recv(65536)
            if not chunk:
                break
            data += chunk
    code, _, message = data.decode().strip().partition(" ")
    return int(code), message


def xclip_set(display, data, target=None):
    argv = ["xclip", "-selection", "clipboard", "-i"]
    if target:
        argv += ["-t", target]
    subprocess.run(argv, input=data, env=base_env(DISPLAY=display), check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)


def xclip_get(display):
    r = subprocess.run(["xclip", "-selection", "clipboard", "-o"], env=base_env(DISPLAY=display),
                       capture_output=True, timeout=5)
    return r.stdout.decode(errors="replace") if r.returncode == 0 else None


def history():
    try:
        return json.loads((DATA / "history.json").read_text())
    except (FileNotFoundError, ValueError):
        return []


def find_text(text):
    return next((i for i in history() if i["content"].get("data") == text), None)


def test_png(width=120, height=80):
    from PIL import Image  # noqa: PLC0415 - only needed here

    image = Image.new("RGB", (width, height))
    image.putdata([(x * 2 % 256, y * 3 % 256, 128) for y in range(height) for x in range(width)])
    buffer = io.BytesIO()
    image.save(buffer, "PNG")
    return buffer.getvalue()


def start_app(name, display, bus, control_socket, *args):
    uid = os.getuid()
    argv = ["bwrap", "--bind", "/", "/", "--dev", "/dev", "--tmpfs", "/dev/shm",
            "--proc", "/proc", "--tmpfs", f"/run/user/{uid}", "--die-with-parent",
            "--unshare-pid", "--", BINARY, *args]
    return spawn(name, argv, base_env(
        DISPLAY=display, GDK_BACKEND="x11", XDG_SESSION_TYPE="x11",
        DBUS_SESSION_BUS_ADDRESS=bus, CLIPSYNC_CONTROL_SOCKET=control_socket,
        WEBKIT_DISABLE_COMPOSITING_MODE="1", LIBGL_ALWAYS_SOFTWARE="1", RUST_BACKTRACE="1",
        # "Set up clipsync" opens the guide with this, never a real browser: it notes the call.
        W11C_OPEN_COMMAND=str(SANDBOX / "bin/fake-open"),
        **({"W11C_SHOW_DEBUG": "1"} if MODE in ("optional", "tiles") else {})))


def seed_app(history_items=None):
    settings = {"theme_mode": "dark", "dark_background_opacity": 0.9,
                "light_background_opacity": 0.9}
    (CONFIG / "user_settings.json").write_text(json.dumps(settings))
    (CONFIG / "setup.json").write_text(json.dumps({"setupComplete": True}))
    if history_items is not None:
        (DATA / "history.json").write_text(json.dumps(history_items))


def popup_window(display):
    r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "^Win11Clip$"],
                       env=base_env(DISPLAY=display), capture_output=True, text=True)
    ids = r.stdout.split()
    return ids[-1] if ids else None


def show_popup(display, bus, control_socket):
    start_app("second-instance", display, bus, control_socket, "--clipboard")
    return wait(lambda: popup_window(display), 15)


def xdotool(display, *args):
    subprocess.run(["xdotool", *args], env=base_env(DISPLAY=display), check=False,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def screenshot(display, name):
    path = OUT / f"{name}.png"
    subprocess.run(["import", "-display", display, "-window", "root", str(path)],
                   env=base_env(DISPLAY=display), check=False, stderr=subprocess.DEVNULL)
    return path


# -- the real clipsync --------------------------------------------------------------------------


def member_config(device_id, name, port, relay_port, token, key, image_helper=False):
    return f"""device_id = "{device_id}"
name = "{name}"
group_id = "{GROUP}"
token = "{token}"
e2e_key = "{key}"
bind = "127.0.0.1"
port = {port}
poll_interval = 0.2
clipboard_backend = "xclip"
notify_images = false
image_helper = {"true" if image_helper else "false"}
state_dir = "{SANDBOX / 'state' / device_id}"

[relay]
address = "ws://127.0.0.1:{relay_port}/"
device_id = "{RELAY_ID}"
"""


def xlib_path():
    """A folder with only python-xlib in it, for the image helper of the test daemons (their
    HOME is the sandbox, so they cannot see the user's site-packages). None if not installed."""
    found = subprocess.run(
        ["python3", "-c", "import Xlib, os; print(os.path.dirname(Xlib.__file__))"],
        capture_output=True, text=True,
        env={k: v for k, v in os.environ.items() if k != "PYTHONNOUSERSITE"})
    source = found.stdout.strip()
    if found.returncode != 0 or not source:
        return None
    target = SANDBOX / "pylib"
    if not (target / "Xlib").exists():
        import shutil  # noqa: PLC0415

        shutil.copytree(source, target / "Xlib")
    return target


def group_up(image_helper=False):
    """Relay and two test daemons; returns (laptop display, phone display, bus, laptop socket,
    phone socket, daemon starter) or None."""
    token = base64.urlsafe_b64encode(os.urandom(24)).decode()
    key = base64.b64encode(os.urandom(32)).decode()
    relay_port = free_port()
    (SANDBOX / "relay.toml").write_text(f"""token = "not-used-by-the-relay"
device_id = "{RELAY_ID}"
name = "Test relay"
role = "relay"
bind = "127.0.0.1"
port = {relay_port}
state_dir = "{SANDBOX / 'state' / 'relay'}"

[[serve_groups]]
id = "{GROUP}"
token = "{token}"
""")
    (SANDBOX / "laptop.toml").write_text(
        member_config(LAPTOP_ID, "Test laptop", free_port(), relay_port, token, key, image_helper))
    (SANDBOX / "phone.toml").write_text(
        member_config(PHONE_ID, "Test phone", free_port(), relay_port, token, key, image_helper))
    extra = xlib_path() if image_helper else None
    if image_helper and extra is None:
        check("python-xlib found for the image helper", False, "pip install python-xlib")
        return None
    pythonpath = f"{LAB}:{extra}" if extra else LAB
    wrapper = SANDBOX / "bin/clipsync"
    # --slow-cli MS: the command starts this much later, as Python does on a busy laptop.
    slow = int(os.environ.get("W11C_SLOW_CLI") or 0)
    pause = f"sleep {slow / 1000:.3f}\n" if slow else ""
    wrapper.write_text(f'#!/bin/sh\n{pause}PYTHONPATH="{LAB}" exec python3 -m clipsync.cli "$@"\n')
    wrapper.chmod(0o755)

    laptop_display, phone_display = xvfb(), xvfb()
    bus = private_bus()
    laptop_sock, phone_sock = SANDBOX / "laptop.sock", SANDBOX / "phone.sock"

    def daemon(name, config, display, sock):
        (RUN / name).mkdir(mode=0o700, exist_ok=True)
        return spawn(name, ["python3", "-m", "clipsync.daemon", "--config", str(config)],
                     base_env(PYTHONPATH=pythonpath, DISPLAY=display, CLIPSYNC_CONTROL_SOCKET=sock,
                              XDG_RUNTIME_DIR=RUN / name, DBUS_SESSION_BUS_ADDRESS=bus))

    daemon("relay", SANDBOX / "relay.toml", laptop_display, SANDBOX / "relay.sock")
    time.sleep(1)
    daemon("laptop", SANDBOX / "laptop.toml", laptop_display, laptop_sock)
    daemon("phone", SANDBOX / "phone.toml", phone_display, phone_sock)

    def both_connected():
        try:
            snaps = [json.loads(request(s, "status")[1]) for s in (laptop_sock, phone_sock)]
        except (OSError, ValueError):
            return False
        online = {d["id"] for d in snaps[0]["devices"] if d.get("online")}
        return all(s["connected"] for s in snaps) and PHONE_ID in online

    if not check("test group up: relay and two daemons connected", wait(both_connected, 30),
                 log_text("laptop")[-300:]):
        return None
    return laptop_display, phone_display, bus, laptop_sock, phone_sock, daemon


def live():
    up = group_up()
    if up is None:
        return
    laptop_display, phone_display, bus, laptop_sock, phone_sock, daemon = up

    def record_feed():
        """The laptop's feed as Win11Clip sees it, with arrival times, for the record."""
        started = time.monotonic()
        with socket.socket(socket.AF_UNIX) as s, open(OUT / "live-feed.jsonl", "w") as out:
            s.connect(str(laptop_sock))
            s.sendall(b"subscribe\n")
            for line in s.makefile():
                out.write(f"{time.monotonic() - started:7.3f} {line}")
                out.flush()

    threading.Thread(target=record_feed, daemon=True).start()
    seed_app([])
    start_app("app", laptop_display, bus, laptop_sock)
    check("Win11Clip follows the feed",
          wait(lambda: "[clipsync] feed connected" in log_text("app"), 30), log_text("app")[-400:])

    # 1. text copied on the phone arrives with its device
    started = time.monotonic()
    xclip_set(phone_display, b"W11C-LIVE text from the phone")
    item = wait(lambda: find_text("W11C-LIVE text from the phone"), 15)
    took = time.monotonic() - started
    check("text from the phone reaches the history", item, history())
    # The device can be named a moment after the item lands (late credit).
    item = wait(lambda: (find_text("W11C-LIVE text from the phone") or {}).get("source") and
                find_text("W11C-LIVE text from the phone"), 5) or item
    source = (item or {}).get("source") or {}
    check("it is credited to Test phone",
          source.get("device_id") == PHONE_ID and source.get("name") == "Test phone", source)
    results[-1]["detail"] = f"{took:.2f} s copy to history; source {source}"

    # 2. an image from the phone
    xclip_set(phone_display, test_png(), "image/png")
    def first_image():
        return next((i for i in history() if i["content"]["type"] == "Image"), None)

    check("an image from the phone reaches the history", wait(first_image, 20))
    image = wait(lambda: (first_image() or {}).get("source") and first_image(), 5) or first_image()
    check("the image is credited to Test phone",
          ((image or {}).get("source") or {}).get("device_id") == PHONE_ID, (image or {}).get("source"))
    check("the app log says where it came from",
          f"came from {PHONE_ID}" in log_text("app"), log_text("app")[-300:])

    # 3. a local copy has no source and still syncs out
    xclip_set(laptop_display, b"W11C-LIVE local copy")
    local = wait(lambda: find_text("W11C-LIVE local copy"), 10)
    check("a local copy is in the history without a source", local and "source" not in local, local)
    check("the local copy syncs to the phone (the group works both ways)",
          wait(lambda: xclip_get(phone_display) == "W11C-LIVE local copy", 15),
          xclip_get(phone_display))

    # 4. Send to devices: Ctrl+Enter on the local item after the phone sent something newer
    xclip_set(phone_display, b"W11C-LIVE phone two")
    check("a second phone text arrives", wait(lambda: find_text("W11C-LIVE phone two"), 15))
    check("it is credited to Test phone too",
          wait(lambda: ((find_text("W11C-LIVE phone two") or {}).get("source") or {})
               .get("device_id") == PHONE_ID, 5), find_text("W11C-LIVE phone two"))
    check("the local copy is still not credited to a device",
          "source" not in (find_text("W11C-LIVE local copy") or {}), find_text("W11C-LIVE local copy"))
    window = show_popup(laptop_display, bus, laptop_sock)
    check("the popup opens (second instance over the private bus)", window)
    time.sleep(1.5)
    screenshot(laptop_display, "live-popup-sources")
    texts = [i["content"].get("data") for i in history()]
    offset = texts.index("W11C-LIVE local copy") if "W11C-LIVE local copy" in texts else 1
    if window:
        xdotool(laptop_display, "windowfocus", "--sync", window)
        for _ in range(offset):
            xdotool(laptop_display, "key", "Down")
            time.sleep(0.2)
        xdotool(laptop_display, "key", "ctrl+Return")
    sent = wait(lambda: xclip_get(phone_display) == "W11C-LIVE local copy", 15)
    check("Send to devices puts the item on the phone", sent, xclip_get(phone_display))
    check("clipsync logged the send",
          wait(lambda: "send requested: sent" in log_text("laptop"), 3), log_text("laptop")[-300:])
    # The phone can have it before the app has printed clipsync's answer.
    check("the app logged clipsync's answer",
          wait(lambda: 'send to devices: Ok("sent")' in log_text("app"), 3), log_text("app")[-300:])
    # Send flow B: the popup says it in plain words, naming the real phone (send_outcome.rs).
    check("the popup says \"Sent to Test phone\"",
          wait(lambda: "send to devices, shown: Sent Sent to Test phone" in log_text("app"), 3),
          log_text("app")[-300:])
    copies = [t for t in (i["content"].get("data") for i in history()) if t == "W11C-LIVE local copy"]
    check("no duplicate history item after sending", len(copies) == 1, copies)
    # The sent item stays where it was in the list (Win11Clip B53: it moved to the top).
    texts_after = [i["content"].get("data") for i in history()]
    check("the sent item keeps its place in the history",
          texts_after.index("W11C-LIVE local copy") == offset if "W11C-LIVE local copy" in texts_after else False,
          texts_after[:4])
    time.sleep(0.5)
    screenshot(laptop_display, "live-popup-after-send")

    # 5. picker pastes (Win11Clip B44): nothing reaches the phone, the clipboard and the history
    #    are as before, and a copy right after still syncs
    picker_checks(laptop_display, phone_display, bus, laptop_sock)

    # 6. clipsync stops and comes back
    stop("laptop")
    check("clipsync stopping is noticed", wait(lambda: "feed closed" in log_text("app"), 10))
    check("Win11Clip keeps running without clipsync",
          next(p for n, p in procs if n == "app").poll() is None)
    daemon("laptop2", SANDBOX / "laptop.toml", laptop_display, laptop_sock)
    check("clipsync is found again after a restart",
          wait(lambda: log_text("app").count("[clipsync] feed connected") >= 2, 45))


def flows_out():
    """Clips the laptop's clipsync sent, from its feed (live-feed.jsonl)."""
    try:
        lines = (OUT / "live-feed.jsonl").read_text().splitlines()
    except FileNotFoundError:
        return 0
    return sum('"event":"flow"' in l.replace(" ", "") and '"dir":"out"' in l.replace(" ", "")
               for l in lines)


def window_xy(display, window):
    geometry = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window or "0"],
                              env=base_env(DISPLAY=display), capture_output=True, text=True).stdout
    values = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    return (int(values["X"]), int(values["Y"])) if "X" in values else None


# One pick per tab: after a pick, the tab's "recently used" row moves its grid down. Fast
# bursts of picks are the nested-shell tests' job (scripts/gui-test/flows.py).
PICKS = [("--symbols", 0), ("--kaomoji", 0), ("--emoji", 0)]


def picker_checks(laptop_display, phone_display, bus, laptop_sock):
    before = b"W11C-LIVE copy before the picks"
    xclip_set(laptop_display, before)
    check("a copy before the picks reaches the phone",
          wait(lambda: xclip_get(phone_display) == before.decode(), 15), xclip_get(phone_display))
    wait(lambda: find_text(before.decode()), 5)
    time.sleep(1)
    history_before = [i["content"].get("data") for i in history()]
    out_before = flows_out()
    armed_before = log_text("laptop").count("ignore-next armed")
    seen_on_phone = set()
    stop_watch = threading.Event()

    def watch_phone():
        while not stop_watch.is_set():
            value = xclip_get(phone_display)
            if value is not None:
                seen_on_phone.add(value)
            time.sleep(0.05)

    watcher = threading.Thread(target=watch_phone, daemon=True)
    watcher.start()
    pastes_before = log_text("app").count("[SimulatePaste] Sending Paste")
    def pastes():
        return log_text("app").count("[SimulatePaste] Sending Paste")

    for flag, index in PICKS:
        # Xvfb has no window manager: a show right after a hide is sometimes missed, so a pick
        # is tried again until the app reports its paste.
        for _ in range(3):
            count = pastes()
            start_app("second-instance", laptop_display, bus, laptop_sock, flag)
            window = wait(lambda: popup_window(laptop_display), 15)
            xy = window_xy(laptop_display, window) if window else None
            if not xy:
                continue
            time.sleep(0.8)  # the tab is drawn
            screenshot(laptop_display, f"live-pick{flag}-{index}")
            # Grid offsets as in scripts/gui-test/flows.py (EMOJI_FIRST, EMOJI_PITCH).
            xdotool(laptop_display, "mousemove", str(xy[0] + 33 + 42 * index), str(xy[1] + 169),
                    "click", "1")
            # The pick hides the popup (no keep-open on X11); the next pick comes right after,
            # before this one's clipboard is put back (1 s).
            if wait(lambda: pastes() > count, 3):
                wait(lambda: not popup_window(laptop_display), 5)
                break
    # Then wait for the restore of the last one.
    time.sleep(2.5)
    stop_watch.set()
    watcher.join(timeout=2)
    picked = pastes() - pastes_before
    armed = log_text("laptop").count("ignore-next armed") - armed_before
    check(f"{picked} picks were pasted (clipsync was told about each write)",
          picked == len(PICKS) and armed >= picked, f"picks {picked}, armed {armed}")
    check("no pick reached the phone", seen_on_phone == {before.decode()}, sorted(seen_on_phone))
    check("the laptop's clipsync sent nothing during the picks", flows_out() == out_before,
          f"flows out {out_before} -> {flows_out()}")
    check("the clipboard holds what it held before the picks",
          xclip_get(laptop_display) == before.decode(), repr(xclip_get(laptop_display)))
    check("the app put the clipboard back", "[Picks] clipboard put back" in log_text("app"),
          log_text("app")[-300:])
    history_after = [i["content"].get("data") for i in history()]
    check("the history is unchanged by the picks", history_after == history_before,
          f"{history_before[:4]} -> {history_after[:4]}")
    # A real copy right after (inside clipsync's 3 s ignore window) must still sync: no
    # notice may be left armed.
    after = b"W11C-LIVE copy right after the picks"
    xclip_set(laptop_display, after)
    check("a copy right after the picks still syncs",
          wait(lambda: xclip_get(phone_display) == after.decode(), 15), xclip_get(phone_display))


# -- a slow image: the loading tile from clipsync's incoming feed --------------------------------


def noisy_png(side):
    """A PNG that does not compress: about side * side * 3 bytes."""
    from PIL import Image  # noqa: PLC0415

    image = Image.frombytes("RGB", (side, side), os.urandom(side * side * 3))
    buffer = io.BytesIO()
    image.save(buffer, "PNG", compress_level=1)
    return buffer.getvalue()


def slow():
    """A large image from the phone: clipsync's `incoming` entry must give Win11Clip a loading
    tile within TILE_WITHIN s of the copy, and the image must then take the tile's place.

    The daemons use the image helper (python-xlib, copied into the sandbox): without it an image
    over 1 MB on plain X11 is refused (clipsync B77), which is not what is tested here."""
    tile_within = float(os.environ.get("W11C_TILE_WITHIN", "1.0"))
    side = int(os.environ.get("W11C_SIDE", "1400"))
    up = group_up(image_helper=True)
    if up is None:
        return
    laptop_display, phone_display, bus, laptop_sock, phone_sock, _daemon = up
    _code, status = request(laptop_sock, "status")
    check("the laptop's clipsync has the incoming feed",
          json.loads(status).get("features", {}).get("incoming", 0) >= 1, status[:200])

    feed_lines = []

    def record_feed():
        with socket.socket(socket.AF_UNIX) as s:
            s.connect(str(laptop_sock))
            s.sendall(b"subscribe\n")
            for line in s.makefile():
                feed_lines.append((time.monotonic(), json.loads(line)))

    threading.Thread(target=record_feed, daemon=True).start()
    seed_app([])
    start_app("app", laptop_display, bus, laptop_sock)
    check("Win11Clip follows the feed",
          wait(lambda: "[clipsync] feed connected" in log_text("app"), 30), log_text("app")[-400:])
    window = show_popup(laptop_display, bus, laptop_sock)
    check("the popup opens", window)
    time.sleep(1.0)

    png = noisy_png(side)
    marks = []  # (time, log line) for the placeholder lines, as they appear

    def watch_log():
        seen = 0
        while not stop_watch.is_set():
            lines = [l for l in log_text("app").splitlines() if "[clipsync] placeholders:" in l]
            for line in lines[seen:]:
                marks.append((time.monotonic(), line))
            seen = len(lines)
            time.sleep(0.02)

    stop_watch = threading.Event()
    threading.Thread(target=watch_log, daemon=True).start()
    time.sleep(0.3)
    marks.clear()
    copied = time.monotonic()
    xclip_set(phone_display, png, "image/png")
    shots = {}
    for at in (0.5, 1.0, 1.5):
        time.sleep(max(0.0, copied + at - time.monotonic()))
        shots[at] = screenshot(laptop_display, f"slow-{at:.1f}s")

    def landed():
        return next((i for i in history() if i["content"]["type"] == "Image"), None)

    item = wait(landed, 60)
    landed_at = time.monotonic() - copied
    stop_after = time.monotonic() + 3
    wait(lambda: any(" 0 arriving, 0 failed" in l for _, l in marks), 5)
    time.sleep(max(0.0, stop_after - time.monotonic()))
    screenshot(laptop_display, "slow-after")
    stop_watch.set()

    ours = [(t - copied, e) for t, e in feed_lines if e.get("event") == "incoming"]
    first_incoming = ours[0][0] if ours else None
    shown = next((t - copied for t, l in marks if " 1 arriving" in l), None)
    gone = next((t - copied for t, l in marks if " 0 arriving, 0 failed" in l and
                 shown is not None and t - copied > shown), None)
    states = [e["state"] for _, e in ours]
    check(f"an incoming entry for the image within {tile_within:.1f} s",
          first_incoming is not None and first_incoming <= tile_within,
          f"first at {first_incoming}")
    check(f"Win11Clip shows the loading tile within {tile_within:.1f} s of the copy",
          shown is not None and shown <= tile_within, f"tile at {shown}; marks {marks[:4]}")
    check("the entry goes sending, forwarding, writing, arrived under one id",
          states == ["sending", "forwarding", "writing", "arrived"] and
          len({e["id"] for _, e in ours}) == 1, states)
    check("the image reaches the history", item, history()[:1])
    check("it is credited to Test phone",
          wait(lambda: ((landed() or {}).get("source") or {}).get("device_id") == PHONE_ID, 5),
          (landed() or {}).get("source"))
    check("the image takes the tile's place (no tile left, no failure)",
          gone is not None and not any("failed" in l and " 0 failed" not in l for _, l in marks),
          marks)
    (OUT / "slow-feed.json").write_text(json.dumps({
        "png_bytes": len(png), "side": side, "tile_within_s": tile_within,
        "first_incoming_s": first_incoming, "tile_shown_s": shown, "tile_gone_s": gone,
        "landed_s": landed_at, "events": [[round(t, 3), e] for t, e in ours],
        "placeholder_lines": [[round(t - copied, 3), l.split("] ", 1)[-1]] for t, l in marks],
    }, indent=1))
    check("timings recorded (slow-feed.json)", True)
    results[-1]["detail"] = (f"{len(png) / 1e6:.2f} MB PNG; entry {first_incoming:.2f} s, tile "
                             f"{shown} s, landed {landed_at:.2f} s, tile gone {gone} s"
                             if first_incoming is not None else "no entry")


# -- a scripted feed (placeholders) --------------------------------------------------------------

SNAPSHOT = {"event": "snapshot", "v": 1, "time": 1,
            "you": {"id": LAPTOP_ID, "name": "Test laptop", "kind": "laptop"},
            "connected": True, "paused": False, "hub": None,
            "devices": [
                {"id": PHONE_ID, "name": "Test phone", "kind": "phone", "color": 2, "online": True},
                {"id": "w11c-test-tablet", "name": "Test tablet", "kind": "tablet", "color": 1,
                 "online": True},
                {"id": LAPTOP_ID, "name": "Test laptop", "kind": "laptop", "color": 0,
                 "online": True, "self": True}],
            "rules": {"paused": False, "send_to": {}, "receive_from": {}}}


def fake():
    sock_path = SANDBOX / "fake.sock"
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(sock_path))
    server.listen(4)
    subscribers = []

    def serve():
        while True:
            try:
                conn, _ = server.accept()
            except OSError:
                return
            line = conn.makefile().readline().strip()
            if line == "subscribe":
                conn.sendall((json.dumps(SNAPSHOT) + "\n").encode())
                subscribers.append(conn)
            else:
                conn.sendall(b"4 not in the fake\n")
                conn.close()

    threading.Thread(target=serve, daemon=True).start()

    def flow(sender, mime, size):
        line = json.dumps({"event": "flow", "v": 1, "dir": "in", "from": sender, "mime": mime,
                           "bytes": size, "time": 2}) + "\n"
        for conn in subscribers:
            conn.sendall(line.encode())

    def text_item(i, text, minutes, source=None):
        stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - minutes * 60))
        item = {"id": f"id-{i}", "content": {"type": "Text", "data": text}, "timestamp": stamp,
                "pinned": False, "preview": text}
        if source:
            item["source"] = source
        return item

    phone = {"device_id": PHONE_ID, "name": "Test phone", "kind": "phone", "color": 2}
    tablet = {"device_id": "w11c-test-tablet", "name": "Test tablet", "kind": "tablet", "color": 1}
    seed_app([
        text_item(1, "Meeting moved to 4 pm", 2, phone),
        text_item(2, "git log --oneline -5", 7),
        text_item(3, "https://example.org/recipe", 31, tablet),
        text_item(4, "Shopping: milk, eggs, bread", 80),
    ])
    display = xvfb()
    bus = private_bus()
    start_app("app", display, bus, sock_path)
    check("Win11Clip follows the scripted feed",
          wait(lambda: "[clipsync] feed connected" in log_text("app"), 30), log_text("app")[-400:])
    window = show_popup(display, bus, sock_path)
    check("the popup opens", window)
    time.sleep(1.5)
    screenshot(display, "fake-sources")
    flow(PHONE_ID, "image/png", 3 * 1024 * 1024)
    time.sleep(1.5)
    screenshot(display, "fake-placeholder-arriving")
    # 15 s + 2 s per MiB: 21 s for 3 MiB
    time.sleep(21)
    screenshot(display, "fake-placeholder-failed")
    # The emoji tab, for the UI ideas doc (tab offsets as in scripts/gui-test/flows.py).
    geometry = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window or "0"],
                              env=base_env(DISPLAY=display), capture_output=True, text=True).stdout
    values = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    if "X" in values:
        x, y = int(values["X"]), int(values["Y"])
        xdotool(display, "mousemove", str(x + 127), str(y + 43), "click", "1")
        time.sleep(1.5)
        screenshot(display, "fake-emoji-tab")
    check("screenshots taken", all((OUT / f"{n}.png").exists() for n in
                                     ("fake-sources", "fake-placeholder-arriving",
                                      "fake-placeholder-failed")))
    server.close()



# -- clipsync is optional: absent, and installed but stopped -------------------------------------


def clipsync_lines(name):
    return [l for l in log_text(name).splitlines() if "[clipsync]" in l]


def link_buttons(log="app"):
    """The clipsync buttons Settings drew last: {name: (x, y)} and the view height."""
    lines = [l for l in log_text(log).splitlines() if "clipsync link: " in l and "view=" in l]
    if not lines:
        return {}, 0, ""
    text = lines[-1].split("clipsync link: ", 1)[1].split(" (mono=")[0]
    view = int(text.split("view=", 1)[1].split()[0])
    found = {}
    for part in text.split("buttons=", 1)[1].split():
        name, _, at = part.partition("=")
        x, _, y = at.partition(",")
        found[name] = (int(x), int(y))
    return found, view, text


def settings_shot(display, name):
    """A screenshot of the Settings window alone."""
    path = screenshot(display, name)
    window = settings_window(display)
    xy = window_xy(display, window) if window else None
    geometry = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window or "0"],
                              env=base_env(DISPLAY=display), capture_output=True, text=True).stdout
    values = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    try:
        from PIL import Image  # noqa: PLC0415

        w, h = int(values["WIDTH"]), int(values["HEIGHT"])
        Image.open(path).crop((xy[0], xy[1], xy[0] + w, xy[1] + h)).save(path)
    except (KeyError, ValueError, OSError, ImportError, TypeError):
        pass
    return path


def settings_window(display):
    r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "Settings"],
                       env=base_env(DISPLAY=display), capture_output=True, text=True)
    ids = r.stdout.split()
    return ids[-1] if ids else None


def click_link_button(display, name, log="app"):
    """Scrolls Settings until the button is on screen, then clicks it."""
    window = wait(lambda: settings_window(display), 15)
    if not window:
        return False
    xy = window_xy(display, window)
    for _ in range(12):
        found, view, _text = link_buttons(log)
        if name in found and 0 < found[name][1] < view - 10:
            x, y = found[name]
            xdotool(display, "mousemove", str(xy[0] + x), str(xy[1] + y), "click", "1")
            return True
        xdotool(display, "mousemove", str(xy[0] + 200), str(xy[1] + 200))
        for _ in range(5):
            xdotool(display, "click", "5")
        time.sleep(5.5)  # Settings looks again every 5 s while shown
    return False


def fake_opener():
    path = SANDBOX / "bin/fake-open"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f'#!/bin/sh\necho "$*" >> {SANDBOX / "fake-open.log"}\n')
    path.chmod(0o755)


def settings_case(label, name, display, bus, sock, linked):
    """Settings' clipsync group without a running clipsync: what it found, the one step it
    offers, and (not installed, not linked) that "Set up clipsync" asks before it opens
    anything; Cancel is clicked, so nothing is opened or installed."""
    fake_opener()
    start_app(f"settings-{label}", display, bus, sock, "--settings")
    found = "absent" if label == "absent" else "stopped"
    state = f"linked={'true' if linked else 'false'} found={found}"
    check(f"{label}: Settings says clipsync is {found}",
          wait(lambda: state in link_buttons(name)[2], 20), link_buttons(name)[2])
    wait(lambda: settings_window(display), 10)
    time.sleep(0.5)
    settings_shot(display, f"optional-settings-{label}-{'linked' if linked else 'unlinked'}")
    buttons = link_buttons(name)[0]
    want = "clipsync-unlink" if linked else {"absent": "clipsync-setup"}.get(label, "clipsync-check")
    check(f"{label}: Settings offers {want.split('-', 1)[1]}", want in buttons, sorted(buttons))
    if want == "clipsync-setup":
        check(f"{label}: Set up clipsync is one click", click_link_button(display, want, name))
        check(f"{label}: it asks before it opens the guide",
              wait(lambda: "clipsync-open-guide" in link_buttons(name)[0], 5), link_buttons(name)[2])
        settings_shot(display, f"optional-settings-{label}-setup-asks")
        check(f"{label}: Cancel closes the question",
              click_link_button(display, "clipsync-cancel", name)
              and wait(lambda: "clipsync-open-guide" not in link_buttons(name)[0], 5))
        opened = SANDBOX / "fake-open.log"
        check(f"{label}: nothing was opened (no browser, no installer)",
              not opened.exists() or not opened.read_text().strip())
    stop(f"settings-{label}")


def optional_case(label, display, bus, sock, settings, linked):
    """Win11Clip for about 45 s without a running clipsync: a copy, the popup, Ctrl held over a
    row, a paste. Returns the app's log name."""
    name = f"app-{label}"
    (CONFIG / "user_settings.json").write_text(json.dumps(settings))
    calls = SANDBOX / "clipsync-calls"
    before_calls = calls.read_text().count("\n") if calls.exists() else 0
    start_app(name, display, bus, sock)
    check(f"{label}: Win11Clip starts", wait(lambda: "Watcher" in log_text(name)
                                             or "[Startup]" in log_text(name)
                                             or len(log_text(name)) > 200, 30),
          log_text(name)[-300:])
    xclip_set(display, f"W11C-OPT {label} one".encode())
    check(f"{label}: a copy reaches the history",
          wait(lambda: find_text(f"W11C-OPT {label} one"), 10), [i.get("preview") for i in history()][:3])
    xclip_set(display, f"W11C-OPT {label} two".encode())
    wait(lambda: find_text(f"W11C-OPT {label} two"), 10)
    window = show_popup(display, bus, sock)
    check(f"{label}: the popup opens", window)
    time.sleep(1.5)
    if window:
        xy = window_xy(display, window)
        if xy:
            # Hold Ctrl over the second row: no send cue without clipsync.
            xdotool(display, "mousemove", str(xy[0] + 150), str(xy[1] + 160))
            time.sleep(0.3)
            xdotool(display, "keydown", "ctrl")
            time.sleep(0.6)
            screenshot(display, f"optional-{label}-ctrl")
            xdotool(display, "keyup", "ctrl")
    def pastes():
        return log_text(name).count("[SimulatePaste] Sending Paste")

    def paste_once(window):
        # Xvfb has no window manager: a show right after a hide is sometimes missed, so the
        # paste is tried again (as the picker checks do) until the app reports it.
        count = pastes()
        for _ in range(3):
            if window:
                xdotool(display, "windowfocus", "--sync", window)
                xdotool(display, "key", "Down")
                time.sleep(0.2)
                xdotool(display, "key", "Return")
            if wait(lambda: pastes() > count, 4):
                return True
            window = show_popup(display, bus, sock)
            time.sleep(1)
        return False

    check(f"{label}: a paste from the popup goes on", paste_once(window), log_text(name)[-300:])
    # Long enough for the feed's retries (1, 2, 5, 10 s ...) and a second paste.
    time.sleep(3)
    check(f"{label}: a second paste goes on", paste_once(show_popup(display, bus, sock)),
          log_text(name)[-300:])
    time.sleep(25)
    lines = clipsync_lines(name)
    cue = [l for l in log_text(name).splitlines() if "send cue: row=" in l and "row=-1" not in l]
    after_calls = calls.read_text().count("\n") if calls.exists() else 0
    results_case = {"pastes": pastes(), "clipsync log lines": len(lines), "clipsync command runs": after_calls - before_calls,
                    "send cue shown": len(cue)}
    # Linked with a socket file left behind: one line that clipsync is not running, never one
    # per paste (Win11Clip B73). Not linked: nothing at all.
    allowed = 1 if label == "stopped" and linked else 0
    check(f"{label}: at most {allowed} clipsync log line", len(lines) <= allowed, lines[:5])
    check(f"{label}: the clipsync command was not run", after_calls == before_calls,
          f"{after_calls - before_calls} runs")
    check(f"{label}: no send cue while Ctrl is held", not cue, cue[:3])
    settings_case(label, name, display, bus, sock, linked)
    check(f"{label}: Win11Clip is still running",
          next(p for n, p in procs if n == name).poll() is None)
    print(f"   {label}: {results_case}", flush=True)
    stop(name)
    stop("second-instance")
    time.sleep(1)
    return results_case


def optional():
    """clipsync absent (no socket, no command), then installed but stopped (a socket file left
    behind with nobody listening, and a `clipsync` command on PATH that fails as the real one
    does without its daemon and notes each run). Settings as given by W11C_SETTINGS (JSON)."""
    seed_app([])
    settings = {"theme_mode": "dark", "dark_background_opacity": 0.9,
                "light_background_opacity": 0.9, **json.loads(os.environ.get("W11C_SETTINGS") or "{}")}
    # A file without the key is one from before the link: it counts as linked.
    linked = settings.get("clipsync_linked", True) is not False
    display = xvfb()
    bus = private_bus()
    summary = {}
    missing = SANDBOX / "no-clipsync" / "control.sock"
    summary["absent"] = run_case("absent", optional_case, "absent", display, bus, missing, settings, linked)
    # Installed but stopped.
    calls = SANDBOX / "clipsync-calls"
    fake_cli = SANDBOX / "bin/clipsync"
    fake_cli.write_text(f'#!/bin/sh\necho "$@" >> "{calls}"\n'
                        'echo "clipsync is not running" >&2\nexit 2\n')
    fake_cli.chmod(0o755)
    stale = SANDBOX / "stale" / "control.sock"
    stale.parent.mkdir(mode=0o700, exist_ok=True)
    leftover = socket.socket(socket.AF_UNIX)
    leftover.bind(str(stale))
    leftover.close()  # the file stays; nobody listens
    summary["stopped"] = run_case("stopped", optional_case, "stopped", display, bus, stale, settings, linked)
    # Stopped cleanly: clipsync removed its socket; the command is still on PATH.
    summary["stopped-clean"] = run_case("stopped-clean", optional_case, "stopped-clean", display, bus,
                                        missing, settings, linked)
    (OUT / f"{RUN_NAME}-summary.json").write_text(json.dumps(summary, indent=1))


def tiles_mode():
    """--tiles: the cases in tiles.py, run in this module's globals (python3 -I does not put
    this folder on sys.path)."""
    path = Path(__file__).with_name("tiles.py")
    exec(compile(path.read_text(), str(path), "exec"), globals())  # noqa: S102
    globals()["tiles"]()


try:
    started = time.monotonic()
    {"live": live, "slow": slow, "fake": fake, "optional": optional,
     "tiles": tiles_mode}[MODE]()
finally:
    for name, p in reversed(procs):
        if p.poll() is None:
            try:
                os.killpg(p.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
    time.sleep(0.5)
    for name, p in procs:
        if p.poll() is None:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
    for name in [n for n, _ in procs if not n.startswith("xvfb")] + ["second-instance"]:
        text = log_text(name)
        if text:
            (OUT / f"{RUN_NAME}-{name}.log").write_text(text)
    (OUT / f"{RUN_NAME}-results.json").write_text(json.dumps(results, indent=1))
    passed = sum(r["ok"] for r in results)
    print(f"{passed}/{len(results)} checks passed in {time.monotonic() - started:.0f} s")
    every = [x for x in _earlier() if "check" in x]
    if RESUME:
        print(f"with the earlier runs: {sum(x['ok'] for x in every)}/{len(every)}")
    print(f"results: {LIVE}  summary: {LIVE_SUMMARY}")
    sys.exit(0 if every and all(x["ok"] for x in every) else 1)
