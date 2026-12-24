"""Screenshots of the clipboard tab with the pointer over an item, dark and light theme.

    scripts/gui-test/run.sh --keep shots.py LABEL [menu]

Writes out/rowhover-<theme>-<LABEL>.png (the popup only) in the sandbox; with `menu` also
out/menu-<theme>-<LABEL>.png with the item's "..." menu open. A fake clipsync is running, so
Send to devices is offered. Used for the before/after pictures in docs/img/rowhover/.
"""

from __future__ import annotations

import sys
import time

from PIL import Image

from flows import MORE_BUTTON, Check, Flow, RUN
from harness import OUT, Session


def text_item(i, text, minutes_ago, source=None):
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - minutes_ago * 60))
    item = {"id": f"id-{i}", "content": {"type": "Text", "data": text}, "timestamp": stamp,
            "pinned": False, "preview": text}
    if source:
        item["source"] = source
    return item


PHONE = {"device_id": "test-phone", "name": "Test phone", "kind": "phone", "color": 2}
HISTORY = [
    text_item(1, "Meeting moved to 4 pm, room 3B on the second floor. Bring the printed slides.", 2, PHONE),
    text_item(2, "git log --oneline --graph --decorate -20", 7),
    text_item(3, "https://example.org/a-rather-long-recipe-link-for-sourdough-bread", 31),
    text_item(4, "Shopping: milk, eggs, bread, coffee", 80),
]


def crop(path, popup):
    image = Image.open(path)
    box = (popup["x"], popup["y"], popup["x"] + popup["w"], popup["y"] + popup["h"])
    image.crop(box).save(path)


def main():
    label = sys.argv[1]
    want_menu = "menu" in sys.argv[2:]
    for theme in ("dark", "light"):
        RUN[0] += 1
        with Session() as s:
            f = Flow(s, Check(f"shots-{theme}"))
            f.start(settings={"theme_mode": theme}, clipsync=True, history=HISTORY)
            f.open("clipboard")
            time.sleep(1.0)
            x, y = f.at(180, 157)
            s.move(x - 4, y)
            time.sleep(0.1)
            s.move(x, y)
            time.sleep(0.6)
            popup = s.popup()
            crop(s.shot(f"rowhover-{theme}-{label}"), popup)
            if want_menu:
                # The "..." button sits at the item's top right (after this branch's change).
                x, y = f.at(*MORE_BUTTON)
                s.click(x, y)
                time.sleep(0.6)
                crop(s.shot(f"menu-{theme}-{label}"), s.popup())
            print(f"{theme}: popup {popup['w']}x{popup['h']}")
    print("written to", OUT)


if __name__ == "__main__":
    main()
