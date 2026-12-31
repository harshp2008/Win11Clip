"""Checks two settings on the real app: Always on Top off, and typing a new history size."""

import json
import sys
import time

from harness import CONFIG, DATA, OUT, Session, wait_for

SETTINGS = {
    "theme_mode": "dark", "dark_background_opacity": 0.7, "light_background_opacity": 0.7,
    "enable_dynamic_tray_icon": True, "enable_smart_actions": True, "enable_ui_polish": True,
    "max_history_size": 50, "auto_delete_interval": 0, "auto_delete_unit": "hours",
    "custom_kaomojis": [], "ui_scale": 1.0, "start_at_login": True,
}
HISTORY = [
    {"id": f"id-{i}", "content": {"type": "Text", "data": f"W11C-item-{i:02d}"},
     "timestamp": f"2026-12-24T{23 - i:02d}:00:00Z", "pinned": False, "preview": f"W11C-item-{i:02d}"}
    for i in range(12)
]
PHASE = sys.argv[1]


def saved_count():
    return len(json.loads((DATA / "history.json").read_text()))


with Session() as s:
    if PHASE == "aot":
        on = sys.argv[2] == "on"
        s.start_app("--background", history=HISTORY[:2], settings={**SETTINGS, "always_on_top": on})
        time.sleep(3.5)
        s.target("gtk4")
        time.sleep(0.5)
        s.open_tab("clipboard")
        for delay in (0.1, 1.0, 2.0):
            time.sleep(delay)
            popup = s.popup()
            print(f"always_on_top={on}: popup {'not shown' if popup is None else 'above other windows = %s' % popup['above']}", flush=True)
        s.shot(f"aot-{on}")
    else:
        s.start_app("--background", history=HISTORY, settings={**SETTINGS, "always_on_top": True})
        time.sleep(3.5)
        s.spawn("open-settings", [str(OUT.parent / "bin/win11clip-bin"), "--settings"])
        win = wait_for(lambda: next((w for w in s.windows() if w["title"].startswith("Settings")), None),
                       15, "the Settings window", 0.3)
        time.sleep(2.0)
        print("settings window", {k: win[k] for k in ("x", "y", "w", "h")})
        s.move(win["x"] + 240, win["y"] + 250)
        for _ in range(int(sys.argv[2])):
            s.eval("T.pointer.notify_discrete_scroll(T.now(), T.Clutter.ScrollDirection.DOWN, T.Clutter.ScrollSource.WHEEL)")
            time.sleep(0.12)
        time.sleep(1.0)
        s.shot("settings-scrolled")
        if PHASE == "slider":
            def scale():
                return json.loads((CONFIG / "user_settings.json").read_text())["ui_scale"]
            s.click(339, 250)  # the UI Scale slider's thumb, at 100 %
            time.sleep(0.8)
            print("after clicking the thumb: saved ui_scale =", scale())
            for _ in range(3):
                s.key(106)  # Right arrow
                time.sleep(0.3)
            time.sleep(1.0)
            print("after three Right arrows: saved ui_scale =", scale())
            s.shot("settings-slider")
        elif len(sys.argv) > 3:
            x, y = int(sys.argv[3]), int(sys.argv[4])
            print("items in history.json before typing:", saved_count())
            s.click(x, y)
            time.sleep(0.4)
            s.key(29, 30)  # Ctrl+A: select the whole field
            time.sleep(0.4)
            for digit in "200":
                s.type(digit)
                time.sleep(0.8)
                value = json.loads((CONFIG / "user_settings.json").read_text())["max_history_size"]
                print(f"typed {digit!r}: saved max_history_size={value}, items in history.json={saved_count()}", flush=True)
            s.shot("settings-after-typing")
