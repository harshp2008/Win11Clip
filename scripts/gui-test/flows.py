"""Regression tests of the paste flows, run against the real binary in a nested GNOME Shell.

    scripts/gui-test/run.sh [--binary PATH] flows.py [SCENARIO ...] [--expect-old]

Each scenario starts its own shell, app and target window. Results go to stdout and to
out/results.json in the sandbox. See docs/testing/gui-tests.md.
"""

from __future__ import annotations

import base64
import json
import os
import re
import shutil
import struct
import sys
import time
import traceback
import zlib
from pathlib import Path

from harness import CONFIG, DATA, HERE, OUT, SANDBOX, Session, wait_for

# Popup layout (offsets from the popup's top left corner, 360x400 window since round 3).
# The emoji grid has 16 px padding since round 3 (8 columns of 41 px; 12 and 42 before).
TABS = {"clipboard": (35, 43), "symbols": (82, 43), "emoji": (127, 43), "kaomoji": (173, 43)}
HISTORY_ROWS = [(180, 157), (180, 213), (180, 282)]
# The "..." button of the first item (it shows while the pointer is over the item).
MORE_BUTTON = (330, 147)
EMOJI_FIRST = (37, 169)
EMOJI_PITCH = 41
FIRST_ROW_EMOJI = ["😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂"]

KEY_ENTER, KEY_ESC, KEY_SHIFT, KEY_TAB, KEY_RIGHT = 28, 1, 42, 15, 106
KEY_CTRL, KEY_DOWN, KEY_UP, KEY_V = 29, 108, 103, 47
# Entries of the item menu opened from MORE_BUTTON (offsets from the popup's corner).
MENU_ROWS = [(220, 180), (220, 208), (220, 235)]

# An 8x6 red PNG.
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAGCAIAAABxZ0isAAAAEklEQVR4nGP4z8CAFWEXHbQSACj/P8Fu7N9hAAAAAElFTkSuQmCC"


def text_item(i, text, hour):
    return {"id": f"id-{i}", "content": {"type": "Text", "data": text},
            "timestamp": f"2026-12-24T{hour:02d}:00:00Z", "pinned": False, "preview": text}


HISTORY = [
    text_item(1, "W11C-TEST-alpha", 9),
    text_item(2, "W11C-TEST-beta", 8),
    {"id": "id-img", "content": {"type": "Image", "data": {"base64": PNG, "width": 8, "height": 6}},
     "timestamp": "2026-12-24T07:00:00Z", "pinned": False, "preview": "Image (8x6) #1"},
]

RICH_HISTORY = [
    {"id": "id-rich", "content": {"type": "RichText", "data": {"plain": "W11C-TEST-rich",
                                                             "html": "<b>W11C-TEST</b>-rich"}},
     "timestamp": "2026-12-24T09:00:00Z", "pinned": False, "preview": "W11C-TEST-rich"},
]

# A copy of Harsh's user_settings.json of 2026-12-24 (no keep_open key: an older file).
HARSH_SETTINGS = {
    "theme_mode": "system", "dark_background_opacity": 0.7, "light_background_opacity": 0.7,
    "enable_dynamic_tray_icon": True, "enable_smart_actions": True, "enable_ui_polish": True,
    "max_history_size": 50, "auto_delete_interval": 0, "auto_delete_unit": "hours",
    "custom_kaomojis": [], "ui_scale": 1.0, "always_on_top": True,
    "close_on_typing_when_unfocused": True, "start_at_login": True,
}

FAKE_CLIPSYNC = f"""#!/bin/sh
echo "$(date +%s.%N) $*" >> {OUT}/clipsync.log
"""


RUN = [0]  # index of the running scenario, for file names

# The clipsync every scenario that does not choose its own sees (run.sh --clipsync STATE):
# "stopped-clean" (the default, as before 2026-12-31: no socket, a fake `clipsync` command on
# PATH, as an installed clipsync that was stopped),
# "absent" (no socket, no command), "stopped" (a socket file nobody listens on, the command on
# PATH), "linked" (a running fake clipsync, linked) or "unlinked" (running, but Win11Clip's
# link is off). Scenarios that test a clipsync state set it themselves.
CLIPSYNC_STATE = os.environ.get("W11C_CLIPSYNC_STATE") or "stopped-clean"


class Check:
    def __init__(self, name):
        self.name, self.checks = name, []

    def __call__(self, label, ok, detail=""):
        self.checks.append({"check": label, "ok": bool(ok), "detail": str(detail)[:300]})
        print(f"    {'ok  ' if ok else 'FAIL'} {label}" + (f"  ({detail})" if detail and not ok else ""))
        return ok

    @property
    def ok(self):
        return all(c["ok"] for c in self.checks)


class Flow:
    """One scenario's session plus the helpers the scenarios share."""

    def __init__(self, s: Session, check: Check):
        self.s, self.check = s, check

    def start(self, target="gtk4", settings=None, clipsync=None, history=None, env=None):
        """clipsync: True (a running fake clipsync), False (none: no socket), or None, the
        default, which follows W11C_CLIPSYNC_STATE for the whole run (CLIPSYNC_STATE)."""
        # Each scenario starts from a fresh app state (emoji recents would move the grid).
        for folder in (DATA, CONFIG):
            shutil.rmtree(folder, ignore_errors=True)
        env = dict(env or {})
        settings = dict(settings or {})
        state = CLIPSYNC_STATE if clipsync is None and "CLIPSYNC_CONTROL_SOCKET" not in env else None
        fake = SANDBOX / "bin/clipsync"
        if state == "absent":
            fake.unlink(missing_ok=True)  # not installed: no command either
        else:
            fake.write_text(FAKE_CLIPSYNC)
            fake.chmod(0o755)
        (OUT / "clipsync.log").write_text("")
        self.t = self.s.target(target)
        if clipsync or state in ("linked", "unlinked"):
            env["CLIPSYNC_CONTROL_SOCKET"] = self.s.fake_clipsync()
        elif state == "stopped":
            env["CLIPSYNC_CONTROL_SOCKET"] = self.s.stale_clipsync_socket()
        if state == "unlinked":
            settings["clipsync_linked"] = False
        self.linked_running = "CLIPSYNC_CONTROL_SOCKET" in env and state != "unlinked" and (
            clipsync or state == "linked") and settings.get("clipsync_linked", True) is not False
        self.s.start_app("--background", history=HISTORY if history is None else history,
                         settings=settings, **env)
        time.sleep(3.5)
        self.toasts0 = len(self.s.toasts())

    def classless(self):
        """A window with no class and no title, as UScreen's evdi_helper has (Win11Clip B32)."""
        self.s.spawn("classless", [sys.executable, str(HERE / "classless.py")])
        wait_for(lambda: any(w["cls"] is None and w["title"] is None for w in self.s.windows()),
                 10, "the class-less window")

    def open(self, tab):
        popup = self.s.open_tab(tab)
        time.sleep(0.8)
        self.opens = getattr(self, "opens", 0) + 1
        self.s.shot(f"{self.check.name}-{RUN[0]}-open{self.opens}-{tab}")
        return popup

    def at(self, dx, dy):
        p = self.s.popup()
        if p is None:
            raise RuntimeError("the popup is not open")
        return p["x"] + dx, p["y"] + dy

    def click_popup(self, dx, dy, shift=False, ctrl=False, button=1):
        x, y = self.at(dx, dy)
        mods = [k for k, on in ((KEY_SHIFT, shift), (KEY_CTRL, ctrl)) if on]
        for key in mods:
            self.s.eval(f"T.keyboard.notify_key(T.now(), {key}, 1)")
        if button == 1:
            self.s.click(x, y)
        else:
            self.s.move(x, y)
            time.sleep(0.05)
            self.s.eval(f"T.pointer.notify_button(T.now(), {button}, 1)")
            time.sleep(0.03)
            self.s.eval(f"T.pointer.notify_button(T.now(), {button}, 0)")
        if mods:
            time.sleep(0.05)
            for key in mods:
                self.s.eval(f"T.keyboard.notify_key(T.now(), {key}, 0)")

    def hover_first_item(self):
        x, y = self.at(*HISTORY_ROWS[0])
        self.s.move(x - 4, y)
        time.sleep(0.1)
        self.s.move(x, y)
        time.sleep(0.4)

    def open_menu(self):
        """The first item's "..." menu, the way a mouse gets there."""
        self.hover_first_item()
        self.click_popup(*MORE_BUTTON)
        time.sleep(0.5)

    def sends(self):
        return [line for _t, line in getattr(self.s, "clipsync_requests", []) if line == "send"]

    def saved_history(self):
        try:
            return json.loads((DATA / "history.json").read_text())
        except (OSError, ValueError):
            return []

    def clipboard_into_target(self):
        """Pastes whatever is on the clipboard into the target with the shell's own keyboard."""
        self.t.focus()
        time.sleep(0.2)
        self.s.key(KEY_CTRL, KEY_V)
        return self.t.wait_text(lambda x: x != "", 3)

    def emoji(self, col, row=0):
        self.click_popup(EMOJI_FIRST[0] + EMOJI_PITCH * col, EMOJI_FIRST[1] + 40 * row)

    def visible(self):
        return self.s.popup() is not None

    def wait_hidden(self, timeout=2.0):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            if not self.visible():
                return True
            time.sleep(0.05)
        return False

    def ignore_next_calls(self):
        """Every `ignore-next` clipsync was asked for: by the `clipsync` command, or over the
        fake clipsync's control socket."""
        cli = [l for l in (OUT / "clipsync.log").read_text().splitlines() if l.endswith("ignore-next")]
        sock = [f"socket {line}" for _, line in getattr(self.s, "clipsync_requests", [])
                if line == "ignore-next"]
        return cli + sock

    def tells(self, n):
        """How many `ignore-next` to expect for n notices: n only while a running clipsync is
        linked. Without one (absent, stopped, not linked) Win11Clip asks nothing: the command
        talks to the daemon through the same socket, so it is not run (Win11Clip B74)."""
        return n if self.linked_running else 0

    def no_new_toasts(self):
        new = self.s.toasts()[self.toasts0:]
        self.check("no focus-stealing toast or attention request", not new, new)


# -- scenarios -------------------------------------------------------------------------------


def text_click(f: Flow):
    f.start()
    f.open("clipboard")
    f.click_popup(*HISTORY_ROWS[1])
    f.check("text arrives", f.t.wait_text(lambda x: x == "W11C-TEST-beta"), f.t.text())
    f.check("popup hides after a history paste", f.wait_hidden())
    f.check("target focused", f.s.focused() == f.t.title, f.s.focused())
    f.check("clipsync told once (if linked and running)", len(f.ignore_next_calls()) == f.tells(1), f.ignore_next_calls())
    f.no_new_toasts()


def text_enter(f: Flow):
    f.start()
    f.open("clipboard")
    f.s.key(KEY_ENTER)
    f.check("Enter pastes the first item", f.t.wait_text(lambda x: x == "W11C-TEST-alpha"), f.t.text())
    f.check("popup hides", f.wait_hidden())


def rich_paste(f: Flow, settings=None):
    """A rich text item arrives with its HTML, through Mutter (Win11Clip B22)."""
    f.start(history=RICH_HISTORY, settings=settings)
    f.open("clipboard")
    f.s.key(KEY_ENTER)
    f.check("plain text arrives", f.t.wait_text(lambda x: x == "W11C-TEST-rich"), f.t.text())
    try:
        wait_for(f.t.html, 3, "the html")
    except TimeoutError:
        pass
    f.check("with its HTML", "<b>W11C-TEST</b>-rich" in f.t.html(), repr(f.t.html()))
    f.check("popup hides", f.wait_hidden())


def rich_paste_plain(f: Flow):
    """With "Keep formatting when pasting" off, only the plain text is offered."""
    f.start(history=RICH_HISTORY, settings={"keep_formatting_on_paste": False})
    f.open("clipboard")
    f.s.key(KEY_ENTER)
    f.check("plain text arrives", f.t.wait_text(lambda x: x == "W11C-TEST-rich"), f.t.text())
    time.sleep(1.0)
    f.check("no HTML offered", f.t.html() == "", repr(f.t.html()))


def formatting_switch(f: Flow):
    """Turning "Keep formatting when pasting" off in Settings counts at once, without a restart."""
    f.start(history=RICH_HISTORY)
    f.s.spawn("settings", [str(SANDBOX / "bin/win11clip-bin"), "--settings"])
    wait_for(lambda: (f.s.window("Settings - Win11Clip") or {}).get("w"), 10, "Settings")
    window = f.s.window("Settings - Win11Clip")
    at = lambda dx, dy: (window["x"] + dx, window["y"] + dy)
    time.sleep(2)
    f.s.scroll(*at(240, 313), 3)
    time.sleep(0.8)
    f.s.shot("formatting_switch")
    f.s.click(*at(411, 401))
    settings = CONFIG / "user_settings.json"
    try:
        wait_for(lambda: json.loads(settings.read_text()).get("keep_formatting_on_paste") is False, 3, "save")
    except TimeoutError:
        pass
    f.check("the switch saves the setting off",
            json.loads(settings.read_text()).get("keep_formatting_on_paste") is False, settings.read_text())
    f.s.click(*at(408, 532))  # Done
    time.sleep(0.8)
    f.t.focus()
    f.open("clipboard")
    f.s.key(KEY_ENTER)
    f.check("plain text arrives", f.t.wait_text(lambda x: x == "W11C-TEST-rich"), f.t.text())
    time.sleep(1.0)
    f.check("no HTML, without a restart", f.t.html() == "", repr(f.t.html()))


def image_click(f: Flow):
    f.start()
    f.open("clipboard")
    f.click_popup(*HISTORY_ROWS[2])
    f.check("image arrives", f.t.wait_text(lambda x: x == "image 8x6"), f.t.text())
    f.check("popup hides", f.wait_hidden())
    f.check("clipsync told once (if linked and running)", len(f.ignore_next_calls()) == f.tells(1), f.ignore_next_calls())


def terminal_shift(f: Flow):
    f.start(target="vte")
    f.open("clipboard")
    f.click_popup(*HISTORY_ROWS[0], shift=True)
    f.check("Shift+click pastes into the terminal", f.t.wait_text(lambda x: x == "W11C-TEST-alpha"), repr(f.t.text()))
    f.check("popup hides", f.wait_hidden())
    # Codes the app's keyboard sent: Ctrl+Shift+V.
    codes = sorted({c for _t, c, v in f.s.keys if v == 1})
    f.check("Ctrl+Shift+V sent", codes == [29, 42, 47], codes)


def open_and_escape(f: Flow):
    """What Super+V runs (minus spawn-at's placement): open, then Escape closes."""
    f.start()
    popup = f.open("clipboard")
    f.check("popup opens focused", popup and popup["focus"], popup)
    f.check("popup is kept above", (f.s.popup() or {}).get("above"), f.s.popup())
    # GNOME hands the focus back by itself, so a target that was never saved does not show in the
    # other checks: ask the app's log (Win11Clip B24).
    saved = [line for line in f.s.app_log().splitlines() if "Saved target window" in line]
    f.check("the target window is saved on the shortcut's path", saved, f.s.app_log()[-300:])
    f.s.key(KEY_ESC)
    f.check("Escape hides the popup", f.wait_hidden())
    time.sleep(0.3)
    f.check("focus goes back to the target", f.s.focused() == f.t.title, f.s.focused())
    f.no_new_toasts()


def click_away(f: Flow):
    """The pointer has been over the popup; clicking another window still closes it."""
    f.start()
    f.open("clipboard")
    x, y = f.at(180, 300)
    for step in range(5):
        f.s.move(x + step * 3, y + step * 3)
        time.sleep(0.05)
    time.sleep(0.3)
    # Leave the way a real mouse does: through the popup's left edge, in small steps.
    p = f.s.popup()
    for px in range(p["x"] + 40, p["x"] - 60, -8):
        f.s.move(px, y)
        time.sleep(0.02)
    time.sleep(0.3)
    f.t.focus()
    f.check("clicking another window closes the popup", f.wait_hidden())


def click_away_classless(f: Flow):
    """B30's check also needs the window list: with a class-less window on screen (B32)."""
    f.classless()
    f.start(settings=HARSH_SETTINGS)
    popup = f.open("clipboard")
    f.check("popup opens focused", popup and popup["focus"], popup)
    f.check("popup is kept above", (f.s.popup() or {}).get("above"), f.s.popup())
    x, y = f.at(180, 300)
    f.s.move(x, y)
    time.sleep(0.3)
    f.t.focus()
    f.check("clicking another window closes the popup", f.wait_hidden())


def ctrl_click_sends(f: Flow):
    """Ctrl+click on an item sends it to devices instead of pasting; the popup stays."""
    f.start(clipsync=True)
    f.open("clipboard")
    time.sleep(1.0)  # the feed's snapshot reaches the page
    f.click_popup(*HISTORY_ROWS[1], ctrl=True)
    time.sleep(1.0)
    f.check("clipsync was asked to send once", len(f.sends()) == 1, f.s.clipsync_requests)
    f.check("nothing was pasted", f.t.text() == "", repr(f.t.text()))
    f.check("the popup stays open", f.visible())
    f.check("the sent item is on the clipboard", f.clipboard_into_target() == "W11C-TEST-beta", f.t.text())


def ctrl_enter_sends_selected(f: Flow):
    """Arrow keys select an item, Ctrl+Enter sends that one, Enter pastes."""
    f.start(clipsync=True)
    f.open("clipboard")
    time.sleep(1.0)
    f.s.key(KEY_DOWN)
    time.sleep(0.2)
    f.s.key(KEY_CTRL, KEY_ENTER)
    time.sleep(1.0)
    f.check("Ctrl+Enter asks clipsync to send", len(f.sends()) == 1, f.s.clipsync_requests)
    f.check("Ctrl+Enter pastes nothing", f.t.text() == "", repr(f.t.text()))
    f.check("the popup stays open after Ctrl+Enter", f.visible())
    f.check("the selected (second) item was sent", f.clipboard_into_target() == "W11C-TEST-beta", f.t.text())


def ctrl_click_without_clipsync_pastes(f: Flow):
    """Without clipsync there is no Send to devices: Ctrl+click pastes as before."""
    f.start(clipsync=False)
    f.open("clipboard")
    f.click_popup(*HISTORY_ROWS[1], ctrl=True)
    f.check("Ctrl+click pastes", f.t.wait_text(lambda x: x == "W11C-TEST-beta"), f.t.text())
    f.check("popup hides", f.wait_hidden())


def menu_actions(f: Flow):
    """The "..." menu: Send to devices, Delete, Pin; Escape closes the menu, not the popup.
    Pin last: a pinned item adds section headers, which moves the rows."""
    f.start(clipsync=True)
    f.open("clipboard")
    time.sleep(1.0)
    f.open_menu()
    f.click_popup(*MENU_ROWS[1])  # Send to devices
    time.sleep(1.0)
    f.check("menu Send to devices asks clipsync to send", len(f.sends()) == 1, f.s.clipsync_requests)
    f.check("the popup stays open after Send", f.visible())
    f.open_menu()
    f.s.key(KEY_ESC)
    time.sleep(0.4)
    f.check("Escape closes the menu, the popup stays", f.visible())
    f.open_menu()
    f.click_popup(*MENU_ROWS[2])  # Delete
    time.sleep(0.6)
    ids = [i["id"] for i in f.saved_history()]
    f.check("menu Delete removes the item", "id-1" not in ids and len(ids) == 2, ids)
    f.check("the popup stays open after Delete", f.visible())
    f.open_menu()  # now on id-2, the first item
    f.click_popup(*MENU_ROWS[0])  # Pin
    time.sleep(0.6)
    pinned = [i["id"] for i in f.saved_history() if i.get("pinned")]
    f.check("menu Pin pins the item", pinned == ["id-2"], pinned)
    f.check("the popup stays open after Pin", f.visible())
    f.check("nothing was pasted by the menu", f.t.text() == "", repr(f.t.text()))
    f.s.key(KEY_ESC)
    f.check("Escape again hides the popup", f.wait_hidden())


def menu_without_clipsync(f: Flow):
    """Without clipsync the menu has Pin and Delete only (Send to devices is hidden)."""
    f.start(clipsync=False)
    f.open("clipboard")
    f.open_menu()
    f.s.key(KEY_DOWN)  # Pin -> the second entry, which is Delete without clipsync
    time.sleep(0.1)
    f.s.key(KEY_ENTER)
    time.sleep(0.6)
    ids = [i["id"] for i in f.saved_history()]
    f.check("the second entry is Delete", "id-1" not in ids and len(ids) == 2, ids)
    f.check("no clipsync request", not getattr(f.s, "clipsync_requests", []))


def right_click_menu(f: Flow):
    """Right-click opens the same menu; keyboard picks an entry; a click elsewhere only closes it."""
    f.start(clipsync=True)
    f.open("clipboard")
    time.sleep(1.0)
    f.click_popup(*HISTORY_ROWS[0], button=3)
    time.sleep(0.5)
    f.check("right-click pastes nothing", f.t.text() == "", repr(f.t.text()))
    f.s.key(KEY_DOWN)  # Send to devices
    time.sleep(0.1)
    f.s.key(KEY_ENTER)
    time.sleep(1.0)
    f.check("right-click menu, Down, Enter sends", len(f.sends()) == 1, f.s.clipsync_requests)
    # Open it again and click another item: the menu closes, nothing is pasted.
    f.click_popup(*HISTORY_ROWS[0], button=3)
    time.sleep(0.5)
    f.click_popup(*HISTORY_ROWS[2])
    time.sleep(0.8)
    f.check("a click outside the menu pastes nothing", f.t.text() == "", repr(f.t.text()))
    f.check("the popup stays open", f.visible())
    f.click_popup(*HISTORY_ROWS[2])
    f.check("the next click pastes as usual", f.t.wait_text(lambda x: x == "image 8x6"), f.t.text())


def drag_handle(f: Flow):
    """Dragging the popup by its handle moves it and does not close it (upstream #12)."""
    f.start()
    before = f.open("clipboard")
    x, y = f.at(180, 16)
    f.s.move(x, y)
    time.sleep(0.1)
    f.s.eval("T.pointer.notify_button(T.now(), 1, 1)")
    for step in range(1, 21):
        f.s.move(x + step * 6, y + step * 4)
        time.sleep(0.02)
    f.s.eval("T.pointer.notify_button(T.now(), 1, 0)")
    time.sleep(0.5)
    after = f.s.popup()
    f.check("popup still open after the drag", after, after)
    f.check("popup moved", after and (after["x"], after["y"]) != (before["x"], before["y"]), (before, after))


def tab_switch(f: Flow):
    """--clipboard while the emoji tab is open switches the tab in place."""
    f.start()
    f.open("emoji")
    f.s.open_tab("clipboard")
    time.sleep(0.6)
    f.check("popup still visible after the switch", f.visible())
    f.check("popup focused after the switch", f.s.popup_focused())
    f.s.key(KEY_ENTER)
    f.check("the clipboard tab is active (Enter pastes the first item)",
            f.t.wait_text(lambda x: x == "W11C-TEST-alpha"), f.t.text())
    f.no_new_toasts()


def tab_click(f: Flow):
    """Clicking the tab bar switches tabs without closing."""
    f.start()
    f.open("clipboard")
    for tab in ("emoji", "symbols", "kaomoji", "clipboard"):
        f.click_popup(*TABS[tab])
        time.sleep(0.3)
    f.check("popup still open after clicking through every tab", f.visible())
    f.click_popup(*HISTORY_ROWS[0])
    f.check("history paste still works after tab clicks", f.t.wait_text(lambda x: x == "W11C-TEST-alpha"), f.t.text())


def emoji_single(f: Flow):
    f.start()
    f.open("emoji")
    f.emoji(0)
    f.check("one emoji arrives", f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0]), f.t.text())
    f.check("clipsync told once (if linked and running)", len(f.ignore_next_calls()) == f.tells(1), f.ignore_next_calls())


def emoji_multi(f: Flow):
    """The bug: several emojis in a row, the window stays open."""
    f.start()
    three_emojis(f)


def emoji_multi_classless(f: Flow):
    """Harsh's desktop: a window without class or title on screen, his settings file (B32)."""
    f.classless()
    f.start(settings=HARSH_SETTINGS)
    three_emojis(f)
    f.check("the app could read the window list", "JSON parse error" not in f.s.app_log())


def three_emojis(f: Flow):
    f.open("emoji")
    want = ""
    for col in range(3):
        f.emoji(col)
        want += FIRST_ROW_EMOJI[col]
        got = f.t.wait_text(lambda x, w=want: x == w)
        f.check(f"emoji {col + 1} arrives", got, f.t.text())
        time.sleep(0.15)
        f.check(f"popup still open after emoji {col + 1}", f.visible())
        if not f.visible():
            break
    f.check("popup has keyboard focus again", f.s.popup_focused(), f.s.focused())
    f.check("clipsync told once per emoji (if linked and running)", len(f.ignore_next_calls()) == f.tells(3), f.ignore_next_calls())
    f.no_new_toasts()
    f.s.shot("emoji_multi")
    # Clicking the target ends the session like any focus loss.
    f.t.focus()
    f.check("clicking the target window closes the popup", f.wait_hidden())


def rapid_clicks(f: Flow, intervals_ms):
    """Clicks the first row's emojis in turn, one click per interval, timed inside the shell
    (a gdbus call per click would be slower than the clicks). Every pick must arrive, in
    order, and the popup must stay open the whole time."""
    f.open("emoji")
    points, want = [], ""
    for i, gap in enumerate(intervals_ms):
        col = i % len(FIRST_ROW_EMOJI)
        x, y = f.at(EMOJI_FIRST[0] + EMOJI_PITCH * col, EMOJI_FIRST[1])
        points.append([x, y, int(gap)])
        want += FIRST_ROW_EMOJI[col]
    f.s.eval(
        f"const pts = {json.dumps(points)}; T.rapidDone = false; let i = 0;"
        "const click = () => {"
        "  const [x, y, gap] = pts[i];"
        "  T.pointer.notify_absolute_motion(T.now(), x, y);"
        "  T.pointer.notify_button(T.now(), 1, 1);"
        "  T.GLib.timeout_add(T.GLib.PRIORITY_DEFAULT, 8, () => {"
        "    T.pointer.notify_button(T.now(), 1, 0); return T.GLib.SOURCE_REMOVE; });"
        "  i++;"
        "  if (i < pts.length) T.GLib.timeout_add(T.GLib.PRIORITY_DEFAULT, gap, () => { click(); return T.GLib.SOURCE_REMOVE; });"
        "  else T.rapidDone = true;"
        "};"
        "click();"
    )
    closed_at = None
    deadline = time.monotonic() + 15 + 0.4 * len(intervals_ms)
    while time.monotonic() < deadline:
        if closed_at is None and not f.visible():
            closed_at = len(f.t.text())
        if f.s.eval("return T.rapidDone") and f.t.text() == want:
            break
        time.sleep(0.1)
    got = f.t.wait_text(lambda x: x == want, 3) or f.t.text()
    f.check(f"all {len(intervals_ms)} picks arrive, in order", got == want,
            f"got {len(got)} of {len(want)} chars: {got!r}")
    f.check("popup stayed open during the clicks", closed_at is None,
            f"closed after {closed_at} chars")
    f.check("popup still open at the end", f.visible())
    f.check("popup has keyboard focus at the end", wait_for(f.s.popup_focused, 3, "popup focus")
            if f.visible() else False, f.s.focused())
    f.no_new_toasts()
    f.s.shot(f"{f.check.name}-{RUN[0]}-end")


def rapid_varied(f: Flow, classless=True):
    import random
    rng = random.Random(RUN[0])
    if classless:
        f.classless()
    f.start(settings=HARSH_SETTINGS)
    rapid_clicks(f, [rng.randint(50, 100) for _ in range(20)])


def emoji_rapid_varied(f: Flow):
    """Harsh's fast clicks: 20 picks 50 to 100 ms apart, with a class-less window and his settings."""
    rapid_varied(f)


def emoji_rapid_30ms(f: Flow):
    """50 picks 30 ms apart, with a class-less window and his settings."""
    f.classless()
    f.start(settings=HARSH_SETTINGS)
    rapid_clicks(f, [30] * 50)


def percentile(values, q):
    """The q-th percentile (0..100) by linear interpolation; None for no values."""
    if not values:
        return None
    ordered = sorted(values)
    k = (len(ordered) - 1) * q / 100
    lo, hi = int(k), min(int(k) + 1, len(ordered) - 1)
    return ordered[lo] + (ordered[hi] - ordered[lo]) * (k - lo)


def click_latencies(clicks_ms, timeline, picks):
    """For each click, ms from the click to the first time the target held every pick up to it
    (None if never). `picks` are the expected texts in click order."""
    out, want = [], ""
    for click, pick in zip(clicks_ms, picks):
        want += pick
        seen = next((t for t, text in timeline if text.startswith(want)), None)
        out.append(None if seen is None else round(seen - click, 1))
    return out


def rate_clicks(f: Flow, gap_ms, n=10):
    """`n` clicks `gap_ms` apart on the first row (timed inside the shell): every pick must
    arrive, once and in order; records the latency from each click to its text in the target."""
    f.classless()
    f.start(settings=HARSH_SETTINGS, env={"W11C_SHOW_DEBUG": "1"})
    # A show while the app is still starting saves no target window (Win11Clip B47, open).
    wait_for(lambda: "Background enforcer finished" in f.s.app_log(), 15, "the background start")
    f.open("emoji")
    time.sleep(0.5)
    points, picks = [], []
    for i in range(n):
        col = i % len(FIRST_ROW_EMOJI)
        x, y = f.at(EMOJI_FIRST[0] + EMOJI_PITCH * col, EMOJI_FIRST[1])
        points.append([x, y, gap_ms])
        picks.append(FIRST_ROW_EMOJI[col])
    want = "".join(picks)
    f.s.eval(
        f"const pts = {json.dumps(points)}; T.rapidDone = false; T.clickTimes = []; let i = 0;"
        "const click = () => {"
        "  const [x, y, gap] = pts[i];"
        "  T.pointer.notify_absolute_motion(T.now(), x, y);"
        "  T.clickTimes.push(T.now() / 1000);"
        "  T.pointer.notify_button(T.now(), 1, 1);"
        "  T.GLib.timeout_add(T.GLib.PRIORITY_DEFAULT, 8, () => {"
        "    T.pointer.notify_button(T.now(), 1, 0); return T.GLib.SOURCE_REMOVE; });"
        "  i++;"
        "  if (i < pts.length) T.GLib.timeout_add(T.GLib.PRIORITY_DEFAULT, gap, () => { click(); return T.GLib.SOURCE_REMOVE; });"
        "  else T.rapidDone = true;"
        "};"
        "click();"
    )
    closed = False
    deadline = time.monotonic() + 15 + 0.4 * n
    while time.monotonic() < deadline:
        if not f.visible():
            closed = True
        if f.s.eval("return T.rapidDone") and f.t.text() == want:
            break
        time.sleep(0.05)
    got = f.t.wait_text(lambda x: x == want, 3) or f.t.text()
    time.sleep(0.3)
    clicks = json.loads(f.s.eval("return JSON.stringify(T.clickTimes)"))
    lat = click_latencies(clicks, f.t.timeline(), picks)
    arrived = [v for v in lat if v is not None]
    steps = len(f.t.timeline())
    stats = {"gap_ms": gap_ms, "clicks": n, "chars": len(got), "text_changes": steps,
             "p50": percentile(arrived, 50), "p95": percentile(arrived, 95),
             "max": max(arrived) if arrived else None, "latencies": lat,
             "clicks_ms": clicks, "timeline": f.t.timeline()}
    (OUT / f"latency-{f.check.name}-{RUN[0]}.json").write_text(json.dumps(stats, ensure_ascii=False))
    f.check(f"all {n} picks arrive once, in order", got == want,
            f"got {len(got)} of {len(want)} chars: {got!r}")
    f.check("popup stayed open", not closed and f.visible())
    f.check(f"latency click to text: p50 {stats['p50']} ms, p95 {stats['p95']} ms, "
            f"max {stats['max']} ms, {steps} text changes", True)


def emoji_rate_50(f: Flow):
    """10 clicks 50 ms apart: all arrive in order; latency per click recorded."""
    rate_clicks(f, 50)


def emoji_rate_100(f: Flow):
    """10 clicks 100 ms apart: all arrive in order; latency per click recorded."""
    rate_clicks(f, 100)


def emoji_rate_200(f: Flow):
    """10 clicks 200 ms apart: all arrive in order; latency per click recorded."""
    rate_clicks(f, 200)


FIRST_FRAMES = 8
# Below the tab bar (offsets in the popup's own image): what tells the tabs apart in a frame
# (the tab bar itself carries a keyboard focus ring that comes and goes).
CONTENT_BOX = (0, 62, 360, 105)


def frame_label(frame, ref_old, ref_new):
    """'blank' (nothing visible yet), 'old' or 'new': which tab a captured frame shows.
    Frames of a map animation are smaller and fading, so the visible part is scaled back to the
    popup's size first; then the content below the tab bar is compared."""
    from PIL import Image, ImageChops, ImageStat
    image = Image.open(frame).convert("RGBA")
    alpha = image.getchannel("A")
    box = alpha.point(lambda v: 255 if v > 40 else 0).getbbox()
    if box is None or ImageStat.Stat(alpha).mean[0] < 25:
        return "blank"
    old, new = (Image.open(r).convert("RGBA") for r in (ref_old, ref_new))
    visible = image.crop(box).resize(new.size)

    def distance(ref):
        a, b = visible.crop(CONTENT_BOX), ref.crop(CONTENT_BOX)
        return sum(ImageStat.Stat(ImageChops.difference(a, b)).mean[:3]) / 3

    return "old" if distance(old) < distance(new) else "new"


def first_frames(f: Flow, old_tab, new_tab, k, spawn_at=True):
    """Hides the popup on `old_tab`, opens it on `new_tab` (through spawn-at, as Super+V does)
    and sorts the first frames the compositor paints: each is compared with the popup's image on
    the old tab (taken before it hid) and on the new tab (taken once it settled). Frames where
    nothing is visible yet are fine; the first visible one must be the new tab."""
    ref_old = OUT / f"{f.check.name}-{RUN[0]}-{k}-ref-{old_tab}.png"
    f.s.eval(f"return T.windowImage('Win11Clip', {json.dumps(str(ref_old))})")
    f.s.key(KEY_ESC)
    f.check(f"{k}: popup hides", f.wait_hidden())
    time.sleep(0.6)
    prefix = OUT / f"{f.check.name}-{RUN[0]}-{k}-{new_tab}"
    f.s.eval(f"T.capture('Win11Clip', {FIRST_FRAMES}, {json.dumps(str(prefix))})")
    f.s.open_tab(new_tab, spawn_at=spawn_at)
    wait_for(lambda: f.s.eval("return T.captured") >= FIRST_FRAMES, 5, "the first frames")
    time.sleep(0.8)
    ref_new = OUT / f"{f.check.name}-{RUN[0]}-{k}-ref-{new_tab}.png"
    f.s.eval(f"return T.windowImage('Win11Clip', {json.dumps(str(ref_new))})")
    labels = [frame_label(f"{prefix}-{i}.png", ref_old, ref_new) for i in range(FIRST_FRAMES)]
    times = f.s.eval("return T.captureTimes")
    print(f"      frames {k}: " + ", ".join(f"{label}@{t:.1f}" for label, t in zip(labels, times)))
    shown = [label for label in labels if label != "blank"]
    f.check(f"{k}: first visible frame is the {new_tab} tab ({old_tab} before)",
            shown[:1] == ["new"], labels)
    f.check(f"{k}: no frame of the {old_tab} tab", "old" not in labels, labels)


def tab_first_frame(f: Flow):
    """Super+V after the emoji tab (and Super+. after the clipboard tab), through spawn-at as
    his binding does: the first frame on screen must already be the asked-for tab, every time
    (the tab flash, issue 5)."""
    f.start(settings=HARSH_SETTINGS, env={"W11C_SHOW_DEBUG": "1"})
    f.open("emoji")
    for k, (old, new) in enumerate([("emoji", "clipboard"), ("clipboard", "emoji")] * 3):
        first_frames(f, old, new, k)


def first_show_after_start(f: Flow):
    """The first Super+. after the app started in the background, as at login (B41). The
    background start maps the popup for a moment and hides it again; the fallback of that map
    used to make the hidden content visible, so this first show had no wait and showed
    WebKit's old picture (the clipboard tab). Found by the real-session test."""
    f.start(settings=HARSH_SETTINGS, env={"W11C_SHOW_DEBUG": "1"})
    wait_for(lambda: "Background enforcer finished" in f.s.app_log(), 15, "the background start")
    time.sleep(1.0)
    prefix = OUT / f"{f.check.name}-{RUN[0]}-emoji"
    # The first show after a start is slower: up to 30 frames, so the reveal is in them.
    f.s.eval(f"T.capture('Win11Clip', 30, {json.dumps(str(prefix))})")
    f.s.open_tab("emoji", spawn_at=True)
    # The stage paints only when something changes: take what came until it settles.
    wait_for(lambda: f.s.eval("return T.captured") >= 1, 8, "the first frame")
    last, still = -1, 0
    while still < 4:
        time.sleep(0.25)
        now = f.s.eval("return T.captured")
        still, last = (still + 1, now) if now == last else (0, now)
    frames = last
    ref_new = OUT / f"{f.check.name}-{RUN[0]}-ref-emoji.png"
    f.s.eval(f"return T.windowImage('Win11Clip', {json.dumps(str(ref_new))})")
    f.s.open_tab("clipboard", spawn_at=True)  # in place: the clipboard tab, for comparison
    time.sleep(1.0)
    ref_old = OUT / f"{f.check.name}-{RUN[0]}-ref-clipboard.png"
    f.s.eval(f"return T.windowImage('Win11Clip', {json.dumps(str(ref_old))})")
    labels = [frame_label(f"{prefix}-{i}.png", ref_old, ref_new) for i in range(frames)]
    print("      frames: " + ", ".join(labels))
    shown = [label for label in labels if label != "blank"]
    f.check("first visible frame is the emoji tab", shown[:1] == ["new"], labels)
    f.check("no frame of the clipboard tab", "old" not in labels, labels)
    log = f.s.app_log()
    f.check("the start's hidden map did not make the content visible",
            "content opacity 1 (fallback)" not in log.split("window.show() called")[0], "")


def tab_first_frame_direct(f: Flow):
    """The same without spawn-at (the second instance started directly)."""
    f.start(settings=HARSH_SETTINGS)
    f.open("emoji")
    for k, (old, new) in enumerate([("emoji", "clipboard"), ("clipboard", "emoji")] * 2):
        first_frames(f, old, new, k, spawn_at=False)


def emoji_same_twice(f: Flow):
    f.start()
    f.open("emoji")
    f.emoji(1)
    f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[1])
    time.sleep(0.15)
    f.emoji(1)
    f.check("the same emoji twice arrives twice", f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[1] * 2), f.t.text())
    # The clipboard already holds it the second time: clipsync would see no change.
    f.check("ignore-next only for the first (if linked and running)", len(f.ignore_next_calls()) == f.tells(1), f.ignore_next_calls())


def emoji_keyboard(f: Flow):
    """Enter on the focused emoji, three times, with arrow keys between."""
    f.start()
    f.open("emoji")
    f.emoji(0)  # puts keyboard focus in the grid
    f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0])
    time.sleep(0.2)
    for _ in range(2):
        f.s.key(KEY_RIGHT)
        time.sleep(0.1)
        f.s.key(KEY_ENTER)
        time.sleep(0.5)
    f.check("arrow + Enter keeps placing emojis", f.t.wait_text(lambda x: x == "".join(FIRST_ROW_EMOJI[:3])), f.t.text())
    f.check("popup still open", f.visible())
    f.s.key(KEY_ESC)
    f.check("Escape closes it", f.wait_hidden())


def emoji_terminal(f: Flow):
    """Shift+click an emoji into a terminal (Win11Clip B25)."""
    f.start(target="vte")
    f.open("emoji")
    f.click_popup(EMOJI_FIRST[0], EMOJI_FIRST[1], shift=True)
    f.check("emoji arrives in the terminal", f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0]), repr(f.t.text()))


def emoji_then_history(f: Flow):
    """After placing emojis, a history paste still closes the popup as before."""
    f.start()
    f.open("emoji")
    f.emoji(0)
    f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0])
    time.sleep(0.2)
    f.click_popup(*TABS["clipboard"])
    time.sleep(0.4)
    f.click_popup(*HISTORY_ROWS[0])
    f.check("history item arrives after the emoji",
            f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0] + "W11C-TEST-alpha"), f.t.text())
    f.check("popup hides after the history paste", f.wait_hidden())


def emoji_setting_off(f: Flow):
    """With the setting off, a pick closes the popup like before."""
    f.start(settings={"keep_open_after_picker_paste": False})
    f.open("emoji")
    f.emoji(0)
    f.check("emoji arrives", f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0]), f.t.text())
    f.check("popup hides (old behaviour)", f.wait_hidden())


def reopen_after_keep_open(f: Flow):
    """Super+V again after an emoji session: still opens, pastes and closes normally."""
    f.start()
    f.open("emoji")
    f.emoji(0)
    f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[0])
    f.s.key(KEY_ESC)
    f.wait_hidden()
    time.sleep(0.3)
    f.open("clipboard")
    f.s.key(KEY_ENTER)
    f.check("history paste after reopening", f.t.wait_text(lambda x: x.endswith("W11C-TEST-alpha")), f.t.text())
    f.check("popup hides", f.wait_hidden())


# -- Send flow B: hold Ctrl to send (2026-12-30) ----------------------------------------------
# The page logs "send cue: row=N ..." whenever the cue moves (-1: none) and "send notice: STATE
# TEXT" after a send, with W11C_SHOW_DEBUG=1.

KEY_F = 33
CUE_LINE = re.compile(r"send cue: row=(-?\d+)")
NOTICE_LINE = re.compile(r"send notice: (\w+) (.*?)(?: \(mono=[^)]*\))?$", re.M)
DEBUG = {"W11C_SHOW_DEBUG": "1"}


def cues(f: Flow, since=0):
    return [int(m) for m in CUE_LINE.findall(f.s.app_log()[since:])]


def last_cue(f: Flow):
    rows = cues(f)
    return rows[-1] if rows else None


def wait_cue(f: Flow, row, timeout=1.5):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if last_cue(f) == row:
            return True
        time.sleep(0.05)
    return False


def notices(f: Flow):
    return NOTICE_LINE.findall(f.s.app_log())


def hold(f: Flow, key):
    f.s.eval(f"T.keyboard.notify_key(T.now(), {key}, 1)")


def release(f: Flow, key):
    f.s.eval(f"T.keyboard.notify_key(T.now(), {key}, 0)")


def hover_row(f: Flow, row):
    x, y = f.at(*HISTORY_ROWS[row])
    f.s.move(x - 4, y)
    time.sleep(0.1)
    f.s.move(x, y)
    time.sleep(0.3)


def no_cue_while_holding(f: Flow, label):
    """Hover the second row and hold Ctrl for 0.5 s: no row may show the cue."""
    hover_row(f, 1)
    since = len(f.s.app_log())
    hold(f, KEY_CTRL)
    time.sleep(0.5)
    shown = [r for r in cues(f, since) if r >= 0]
    f.check(f"{label}: holding Ctrl shows no cue", not shown, shown)
    f.s.click(*f.at(*HISTORY_ROWS[1]))
    time.sleep(0.05)
    release(f, KEY_CTRL)
    f.check(f"{label}: Ctrl+click pastes", f.t.wait_text(lambda x: x == "W11C-TEST-beta"), f.t.text())
    f.check(f"{label}: the popup hides", f.wait_hidden())
    log = f.s.app_log()
    f.check(f"{label}: nothing failed in the app", "panicked" not in log, log[-300:])


def ctrl_hold_cue_sends(f: Flow):
    """Hold Ctrl: the hovered row shows the cue and follows the pointer; a click sends it,
    nothing is pasted, the popup stays; releasing Ctrl hides the cue and a click pastes."""
    f.start(clipsync=True, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    hover_row(f, 1)
    f.check("no cue before Ctrl", (last_cue(f) or -1) < 0, last_cue(f))
    hold(f, KEY_CTRL)
    f.check("holding Ctrl puts the cue on the hovered row", wait_cue(f, 1), cues(f))
    hover_row(f, 0)
    f.check("the cue follows the pointer", wait_cue(f, 0), cues(f))
    hover_row(f, 1)
    f.s.click(*f.at(*HISTORY_ROWS[1]))
    time.sleep(1.0)
    f.check("the click sends once", len(f.sends()) == 1, f.s.clipsync_requests)
    f.check("the click pastes nothing", f.t.text() == "", repr(f.t.text()))
    f.check("the popup stays open", f.visible())
    f.check("the cue stays while Ctrl is held", last_cue(f) == 1, cues(f))
    release(f, KEY_CTRL)
    f.check("releasing Ctrl hides the cue", wait_cue(f, -1), cues(f))
    f.check("the notice names the device in plain words",
            ("sent", "Sent to Test phone") in notices(f), notices(f))
    order = [i["id"] for i in f.saved_history()]
    f.check("the sent item stays in its place (no row moves)", order == ["id-1", "id-2", "id-img"], order)
    f.check("the hovered row was sent", f.clipboard_into_target() == "W11C-TEST-beta", f.t.text())
    f.open("clipboard")
    time.sleep(0.5)
    f.click_popup(*HISTORY_ROWS[0])
    f.check("without Ctrl a click pastes", f.t.wait_text(lambda x: x.endswith("W11C-TEST-alpha")), f.t.text())
    f.check("the popup hides after the paste", f.wait_hidden())


def ctrl_hold_keyboard(f: Flow):
    """No row hovered: the cue is on the selected row; Ctrl+Down moves it; Enter (Ctrl still
    held) sends that row."""
    f.start(clipsync=True, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    f.s.move(*f.at(300, 43))  # the tab bar, no row under the pointer
    time.sleep(0.3)
    hold(f, KEY_CTRL)
    f.check("the cue is on the selected (first) row", wait_cue(f, 0), cues(f))
    for state in (1, 0):
        f.s.eval(f"T.keyboard.notify_key(T.now(), {KEY_DOWN}, {state})")
    f.check("Ctrl+Down moves the selection and the cue", wait_cue(f, 1), cues(f))
    for state in (1, 0):
        f.s.eval(f"T.keyboard.notify_key(T.now(), {KEY_ENTER}, {state})")
    time.sleep(1.0)
    release(f, KEY_CTRL)
    f.check("Ctrl+Enter sends", len(f.sends()) == 1, f.s.clipsync_requests)
    f.check("nothing pasted", f.t.text() == "", repr(f.t.text()))
    f.check("the selected row was sent", f.clipboard_into_target() == "W11C-TEST-beta", f.t.text())


def ctrl_hold_clipsync_absent(f: Flow):
    """No clipsync at all (no socket): holding Ctrl shows nothing, Ctrl+click pastes."""
    f.start(clipsync=False, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    no_cue_while_holding(f, "absent")


def ctrl_hold_clipsync_stopped(f: Flow):
    """clipsync stopped, its socket file left behind: as if absent."""
    f.start(env={**DEBUG, "CLIPSYNC_CONTROL_SOCKET": f.s.stale_clipsync_socket()})
    f.open("clipboard")
    time.sleep(1.0)
    no_cue_while_holding(f, "stopped")
    f.open("clipboard")
    f.open_menu()
    f.s.key(KEY_DOWN)
    time.sleep(0.1)
    f.s.key(KEY_ENTER)
    time.sleep(0.6)
    ids = [i["id"] for i in f.saved_history()]
    # The paste above moved id-2 to the top; the menu is the first row's.
    f.check("stopped: the menu has no Send to devices (second entry is Delete)",
            "id-2" not in ids and len(ids) == 2, ids)


def ctrl_hold_clipsync_quits(f: Flow):
    """clipsync quits while the popup is open: the cue stops showing, Ctrl+click pastes."""
    f.start(clipsync=True, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    hover_row(f, 1)
    hold(f, KEY_CTRL)
    f.check("running: the cue shows", wait_cue(f, 1), cues(f))
    release(f, KEY_CTRL)
    wait_cue(f, -1)
    f.s.stop_fake_clipsync()
    time.sleep(1.5)
    no_cue_while_holding(f, "after clipsync quit")
    f.check("after clipsync quit: no send was asked", not f.sends(), f.s.clipsync_requests)


def send_notice_words(f: Flow):
    """clipsync's other answers come out in plain words, never as "clipsync: ..."."""
    f.start(clipsync=True, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    cases = [
        ("1 not connected; it will be sent after reconnecting",
         ("later", "Not connected: it goes out when clipsync reconnects")),
        ("1 paused: nothing is sent (clipsync pause off)",
         ("failed", "Not sent: sending is paused in clipsync")),
        ("0 sent", ("sent", "Sent to Test phone")),
    ]
    for reply, want in cases:
        f.s.clipsync_reply = reply
        before = len(notices(f))
        f.click_popup(*HISTORY_ROWS[0], ctrl=True)
        wait_for(lambda: len(notices(f)) > before, 3, "the send notice")
        got = notices(f)[before:]
        f.check(f"{reply!r} reads {want[1]!r}", got[:1] == [want], got)
        time.sleep(1.8)  # the row's icon goes back to "..."
    f.check("no raw clipsync text in any notice", not any("clipsync:" in t for _s, t in notices(f)), notices(f))
    f.check("nothing pasted", f.t.text() == "", repr(f.t.text()))
    f.check("the popup stays open", f.visible())


def ctrl_f_with_send_mode(f: Flow):
    """With clipsync on, Ctrl+F still opens the search, and the cue does not show for that
    hold; typing filters and Enter pastes the match."""
    f.start(clipsync=True, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    hover_row(f, 1)
    since = len(f.s.app_log())
    hold(f, KEY_CTRL)
    f.s.key(KEY_F)
    time.sleep(0.5)
    shown = [r for r in cues(f, since) if r >= 0]
    release(f, KEY_CTRL)
    f.check("Ctrl+F shows no send cue", not shown, shown)
    f.s.type("beta")
    time.sleep(0.4)
    f.s.key(KEY_DOWN)  # from the search box to the first match
    time.sleep(0.2)
    f.s.key(KEY_ENTER)
    f.check("Ctrl+F opened the search: typing, Down and Enter paste the match",
            f.t.wait_text(lambda x: x == "W11C-TEST-beta"), f.t.text())
    f.check("no send", not f.sends(), f.s.clipsync_requests)


def shift_click_with_clipsync(f: Flow):
    """Shift+click still pastes into a terminal while clipsync runs (Shift is not Ctrl)."""
    f.start(target="vte", clipsync=True, env=DEBUG)
    f.open("clipboard")
    time.sleep(1.0)
    f.click_popup(*HISTORY_ROWS[0], shift=True)
    f.check("Shift+click pastes into the terminal", f.t.wait_text(lambda x: x == "W11C-TEST-alpha"), repr(f.t.text()))
    f.check("popup hides", f.wait_hidden())
    codes = sorted({c for _t, c, v in f.s.keys if v == 1})
    f.check("Ctrl+Shift+V sent", codes == [29, 42, 47], codes)
    f.check("no send", not f.sends(), f.s.clipsync_requests)


# A noise picture of this size is about 18 MB as PNG: more than one X11 request can carry
# (16 MiB), which is where pasting used to fail silently (Win11Clip B23).
BIG = (3000, 2000)


def noise_png(width, height):
    """An RGB PNG of random pixels, which do not compress."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\x00" + os.urandom(width * 3) for _ in range(height))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b"")


def inline_image_item(i, png, width, height):
    """An image as the builds before the image store saved it: inside history.json."""
    return {"id": f"id-{i}",
            "content": {"type": "Image", "data": {"base64": base64.b64encode(png).decode(), "width": width, "height": height}},
            "timestamp": "2026-12-24T10:00:00Z", "pinned": False, "preview": f"Image ({width}x{height}) #{i}"}


def big_image_click(f: Flow):
    """An old history with a picture over 16 MB: it moves into a file and pastes."""
    png = noise_png(*BIG)
    f.check("the test picture is over 16 MiB", len(png) > 16 * 1024 * 1024, len(png))
    f.start(history=[inline_image_item(1, png, *BIG), text_item(1, "W11C-TEST-alpha", 9)], env=DEBUG)
    history = f.saved_history()
    data = history[0]["content"]["data"] if history else {}
    f.check("the history holds no picture", data.get("base64") == "" and data.get("file"),
            (DATA / "history.json").stat().st_size)
    f.check("the picture is a file, byte for byte",
            data.get("file") and (DATA / "images" / data["file"]).read_bytes() == png)
    f.check("the old history is backed up", (DATA / "history.json.before-images").exists())
    f.open("clipboard")
    time.sleep(0.5)
    f.click_popup(*HISTORY_ROWS[0])
    want = "image %dx%d" % BIG
    f.check("the picture arrives", f.t.wait_text(lambda x: x == want, 15), f.t.text())
    f.check("popup hides", f.wait_hidden())
    f.check("clipsync told once (if linked and running)", len(f.ignore_next_calls()) == f.tells(1), f.ignore_next_calls())


def big_image_copy(f: Flow):
    """A picture over 16 MB copied in another program enters the history as a file, and pastes
    again after something else was on the clipboard."""
    png = noise_png(*BIG)
    path = OUT / "copied.png"
    path.write_bytes(png)
    f.start()
    f.s.spawn("xclip", ["xclip", "-selection", "clipboard", "-t", "image/png", "-i", str(path)])

    def copied():
        items = f.saved_history()
        data = items[0]["content"]["data"] if items and items[0]["content"]["type"] == "Image" else {}
        return data if isinstance(data, dict) and data.get("width") == BIG[0] else None

    data = wait_for(copied, 30, "the copied picture in the history")
    f.check("it is a file of over 16 MiB", (DATA / "images" / data["file"]).stat().st_size > 16 * 1024 * 1024)
    f.check("with a thumbnail", data.get("thumb_file") and (DATA / "images" / data["thumb_file"]).exists(), data)
    f.check("the history file stays small", (DATA / "history.json").stat().st_size < 4000,
            (DATA / "history.json").stat().st_size)
    # Something else takes the clipboard, then the picture is pasted from the list.
    f.s.spawn("xclip2", ["xclip", "-selection", "clipboard", "-i", "/etc/hostname"])
    time.sleep(1.5)
    f.open("clipboard")
    time.sleep(0.5)
    rows = f.saved_history()
    index = next(i for i, item in enumerate(rows) if item["content"]["type"] == "Image"
                 and item["content"]["data"]["width"] == BIG[0])
    f.click_popup(*HISTORY_ROWS[index])
    want = "image %dx%d" % BIG
    f.check("the picture arrives", f.t.wait_text(lambda x: x == want, 15), (index, f.t.text()))


def image_file_gone_says_so(f: Flow):
    """A paste that cannot be done says why instead of doing nothing."""
    f.start(history=[inline_image_item(1, noise_png(64, 48), 64, 48)], env=DEBUG)
    data = f.saved_history()[0]["content"]["data"]
    (DATA / "images" / data["file"]).unlink()
    f.open("clipboard")
    time.sleep(0.5)
    f.click_popup(*HISTORY_ROWS[0])
    time.sleep(1.0)
    f.check("the notice says why", "paste notice: the picture's file is missing" in f.s.app_log())
    f.check("the popup stays open", f.visible())
    f.check("nothing pasted", f.t.text() == "", repr(f.t.text()))


SCENARIOS = {fn.__name__: fn for fn in [
    text_click, text_enter, rich_paste, rich_paste_plain, formatting_switch, image_click, big_image_click, big_image_copy, image_file_gone_says_so, terminal_shift, open_and_escape, click_away, drag_handle, tab_switch, tab_click,
    emoji_single, emoji_multi, emoji_same_twice, emoji_keyboard, emoji_terminal,
    emoji_then_history, emoji_setting_off, reopen_after_keep_open,
    emoji_multi_classless, click_away_classless, emoji_rapid_varied, emoji_rapid_30ms,
    emoji_rate_50, emoji_rate_100, emoji_rate_200, tab_first_frame,
    tab_first_frame_direct,
    first_show_after_start,
    ctrl_click_sends, ctrl_enter_sends_selected, ctrl_click_without_clipsync_pastes,
    menu_actions, menu_without_clipsync, right_click_menu,
    ctrl_hold_cue_sends, ctrl_hold_keyboard, ctrl_hold_clipsync_absent, ctrl_hold_clipsync_stopped,
    ctrl_hold_clipsync_quits, send_notice_words, ctrl_f_with_send_mode, shift_click_with_clipsync,
]}


def main():
    # NAME or NAME:COUNT (repeat a scenario, for flaky ones).
    names = []
    for arg in [a for a in sys.argv[1:] if not a.startswith("--")] or list(SCENARIOS):
        name, _, count = arg.partition(":")
        names += [name] * int(count or 1)
    results = []
    # Each scenario's result goes to disk as soon as it is known (results.jsonl, and
    # summary.md rewritten), in W11C_RESULTS when run.sh --results DIR gives one (outside the
    # sandbox, so it outlives the run); with --resume the scenarios already there are skipped.
    live_dir = Path(os.environ.get("W11C_RESULTS") or OUT)
    live = live_dir / f"gui-{CLIPSYNC_STATE}-results.jsonl"
    summary = live_dir / f"gui-{CLIPSYNC_STATE}-summary.md"
    resume = os.environ.get("W11C_RESUME") == "1"
    if not resume:
        live.unlink(missing_ok=True)
    def earlier():
        try:
            return [json.loads(x) for x in live.read_text().splitlines() if x.strip()]
        except (FileNotFoundError, ValueError):
            return []
    done = {}
    for line in earlier():
        done[line["scenario"]] = done.get(line["scenario"], 0) + 1
    print(f"results: {live} (clipsync: {CLIPSYNC_STATE})", flush=True)
    for run, name in enumerate(names):
        RUN[0] = run
        if done.get(name):
            done[name] -= 1
            print(f"== {name} (done in an earlier run, skipped)", flush=True)
            continue
        print(f"== {name}", flush=True)
        check = Check(name)
        started = time.monotonic()
        try:
            with Session() as s:
                try:
                    SCENARIOS[name](Flow(s, check))
                finally:
                    # Also when the scenario threw: that is when the log is wanted.
                    if (OUT / "app.log").exists():
                        (OUT / f"{name}.app.log").write_text(s.app_log())
                        (OUT / f"{name}-{run}.app.log").write_text(s.app_log())
        except Exception as error:  # a broken scenario is a failure, not a crash of the run
            check("scenario ran to the end", False, f"{error!r}")
            traceback.print_exc()
        (OUT / "app.log").unlink(missing_ok=True)
        results.append({"scenario": name, "ok": check.ok, "seconds": round(time.monotonic() - started, 1),
                        "checks": check.checks})
        with live.open("a") as f:
            f.write(json.dumps({**results[-1], "clipsync": CLIPSYNC_STATE,
                                "at": time.strftime("%H:%M:%S")}, ensure_ascii=False) + "\n")
        every = earlier()
        failed = [r["scenario"] for r in every if not r["ok"]]
        summary.write_text(
            f"# GUI scenarios, clipsync {CLIPSYNC_STATE}: {sum(r['ok'] for r in every)}/{len(every)} passed\n\n"
            f"Updated {time.strftime('%H:%M:%S')}, last: {name} {'PASS' if check.ok else 'FAIL'}; "
            f"{len(names) - run - 1} to go\n" + (f"\nFailed: {', '.join(failed)}\n" if failed else ""))
        print(f"   {'PASS' if check.ok else 'FAIL'} {name}", flush=True)
    (OUT / "results.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
    every = earlier()
    passed = sum(r["ok"] for r in every)
    checks = [c for r in every for c in r["checks"]]
    print(f"\n{passed}/{len(every)} scenarios passed ({sum(c['ok'] for c in checks)}/{len(checks)} checks)"
          + (" with the earlier runs" if resume else ""))
    sys.exit(0 if passed == len(every) else 1)


if __name__ == "__main__":
    main()
