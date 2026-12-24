"""Regression tests of the paste flows, run against the real binary in a nested GNOME Shell.

    scripts/gui-test/run.sh [--binary PATH] flows.py [SCENARIO ...] [--expect-old]

Each scenario starts its own shell, app and target window. Results go to stdout and to
out/results.json in the sandbox. See docs/testing/gui-tests.md.
"""

from __future__ import annotations

import json
import shutil
import sys
import time
import traceback

from harness import CONFIG, DATA, HERE, OUT, SANDBOX, Session, wait_for

# Popup layout (offsets from the popup's top left corner, 360x480 window).
TABS = {"clipboard": (35, 43), "symbols": (82, 43), "emoji": (127, 43), "kaomoji": (173, 43)}
HISTORY_ROWS = [(180, 157), (180, 213), (180, 282)]
EMOJI_FIRST = (33, 169)
EMOJI_PITCH = 42
FIRST_ROW_EMOJI = ["😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂"]

KEY_ENTER, KEY_ESC, KEY_SHIFT, KEY_TAB, KEY_RIGHT = 28, 1, 42, 15, 106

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

    def start(self, target="gtk4", settings=None):
        # Each scenario starts from a fresh app state (emoji recents would move the grid).
        for folder in (DATA, CONFIG):
            shutil.rmtree(folder, ignore_errors=True)
        fake = SANDBOX / "bin/clipsync"
        fake.write_text(FAKE_CLIPSYNC)
        fake.chmod(0o755)
        (OUT / "clipsync.log").write_text("")
        self.t = self.s.target(target)
        self.s.start_app("--background", history=HISTORY, settings=settings or {})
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

    def click_popup(self, dx, dy, shift=False):
        x, y = self.at(dx, dy)
        if shift:
            self.s.eval(f"T.keyboard.notify_key(T.now(), {KEY_SHIFT}, 1)")
        self.s.click(x, y)
        if shift:
            time.sleep(0.05)
            self.s.eval(f"T.keyboard.notify_key(T.now(), {KEY_SHIFT}, 0)")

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
        return [l for l in (OUT / "clipsync.log").read_text().splitlines() if l.endswith("ignore-next")]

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
    f.check("clipsync ignore-next called once", len(f.ignore_next_calls()) == 1, f.ignore_next_calls())
    f.no_new_toasts()


def text_enter(f: Flow):
    f.start()
    f.open("clipboard")
    f.s.key(KEY_ENTER)
    f.check("Enter pastes the first item", f.t.wait_text(lambda x: x == "W11C-TEST-alpha"), f.t.text())
    f.check("popup hides", f.wait_hidden())


def image_click(f: Flow):
    f.start()
    f.open("clipboard")
    f.click_popup(*HISTORY_ROWS[2])
    f.check("image arrives", f.t.wait_text(lambda x: x == "image 8x6"), f.t.text())
    f.check("popup hides", f.wait_hidden())
    f.check("clipsync ignore-next called once", len(f.ignore_next_calls()) == 1, f.ignore_next_calls())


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
    f.check("clipsync ignore-next called once", len(f.ignore_next_calls()) == 1, f.ignore_next_calls())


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
    f.check("clipsync ignore-next once per emoji", len(f.ignore_next_calls()) == 3, f.ignore_next_calls())
    f.no_new_toasts()
    f.s.shot("emoji_multi")
    # Clicking the target ends the session like any focus loss.
    f.t.focus()
    f.check("clicking the target window closes the popup", f.wait_hidden())


def emoji_same_twice(f: Flow):
    f.start()
    f.open("emoji")
    f.emoji(1)
    f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[1])
    time.sleep(0.15)
    f.emoji(1)
    f.check("the same emoji twice arrives twice", f.t.wait_text(lambda x: x == FIRST_ROW_EMOJI[1] * 2), f.t.text())
    # The clipboard already holds it the second time: clipsync would see no change.
    f.check("ignore-next only for the first", len(f.ignore_next_calls()) == 1, f.ignore_next_calls())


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


SCENARIOS = {fn.__name__: fn for fn in [
    text_click, text_enter, image_click, terminal_shift, open_and_escape, click_away, drag_handle, tab_switch, tab_click,
    emoji_single, emoji_multi, emoji_same_twice, emoji_keyboard, emoji_terminal,
    emoji_then_history, emoji_setting_off, reopen_after_keep_open,
    emoji_multi_classless, click_away_classless,
]}


def main():
    # NAME or NAME:COUNT (repeat a scenario, for flaky ones).
    names = []
    for arg in [a for a in sys.argv[1:] if not a.startswith("--")] or list(SCENARIOS):
        name, _, count = arg.partition(":")
        names += [name] * int(count or 1)
    results = []
    for run, name in enumerate(names):
        RUN[0] = run
        print(f"== {name}", flush=True)
        check = Check(name)
        started = time.monotonic()
        try:
            with Session() as s:
                SCENARIOS[name](Flow(s, check))
                (OUT / f"{name}.app.log").write_text(s.app_log())
        except Exception as error:  # a broken scenario is a failure, not a crash of the run
            check("scenario ran to the end", False, f"{error!r}")
            traceback.print_exc()
        (OUT / "app.log").unlink(missing_ok=True)
        results.append({"scenario": name, "ok": check.ok, "seconds": round(time.monotonic() - started, 1),
                        "checks": check.checks})
        print(f"   {'PASS' if check.ok else 'FAIL'} {name}", flush=True)
    (OUT / "results.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
    passed = sum(r["ok"] for r in results)
    print(f"\n{passed}/{len(results)} scenarios passed")
    sys.exit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
