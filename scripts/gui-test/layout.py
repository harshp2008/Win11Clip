"""Layout checks and pictures of the clipboard list: row text, the "..." menu, the scrollbar.

    scripts/gui-test/run.sh [--binary PATH] [--keep] layout.py [SCENARIO ...]
    scripts/gui-test/run.sh --keep layout.py shots LABEL
    scripts/gui-test/run.sh --keep layout.py image-shots LABEL
    scripts/gui-test/run.sh --keep layout.py send-shots LABEL

Each scenario runs once per theme (dark, light) with a long history like Harsh's (long lines,
names without spaces, more rows than fit). `shots LABEL` only takes the pictures:
out/layout-<what>-<theme>-<LABEL>.png, cropped to the popup. See docs/testing/gui-tests.md.
"""

from __future__ import annotations

import json
import re
import sys
import time
import traceback

from PIL import Image, ImageChops

from flows import RUN, Check, Flow
from harness import OUT, Session, wait_for

KEY_ESC, KEY_DOWN, KEY_SHIFT, KEY_F10 = 1, 108, 42, 68


def text_item(i, text, minutes_ago, pinned=False):
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - minutes_ago * 60))
    return {"id": f"id-{i}", "content": {"type": "Text", "data": text}, "timestamp": stamp,
            "pinned": pinned, "preview": text}


# The rows of Harsh's screenshot (24 Dec), plus a word with no break at all.
LONG_HISTORY = [
    text_item(1, "Win11Clip: a test build is ready for you to try. Install it with the backup script and tell me what you see", 1),
    text_item(2, "CLIPSYNC-TEST-old-to-main-141037", 3),
    text_item(3, "😄", 4),
    text_item(4, "CLIPSYNC-TEST-old-to-phone-140943", 6),
    text_item(5, "W11C" + "X" * 80, 9),
    text_item(6, "https://example.org/a-rather-long-recipe-link-for-sourdough-bread-with-a-starter", 12),
    text_item(7, "short", 15),
    text_item(8, "git log --oneline --graph --decorate -20", 20),
    text_item(9, "Shopping: milk, eggs, bread, coffee", 30),
    text_item(10, "CLIPSYNC-TEST-main-to-old-135501", 40),
    text_item(11, "Meeting moved to 4 pm, room 3B on the second floor. Bring the printed slides.", 50),
    text_item(12, "last item in the list", 60),
]

THEMES = ("dark", "light")
# The rows' inset on each side: 16 px since round 3 (B49, overlay scrollbar), 12 before.
ROW_INSET = 16


def popup_image(f: Flow, name):
    """The popup's own picture (its window actor: no pointer drawn over it), as RGB on the
    desktop's background colour."""
    path = OUT / f"{name}.png"
    if not f.s.eval(f"return T.windowImage('Win11Clip', {json.dumps(str(path))})"):
        raise RuntimeError("no popup to picture")
    image = Image.open(path).convert("RGBA")
    box = image.getchannel("A").getbbox()
    if box:
        image = image.crop(box)
    flat = Image.new("RGBA", image.size, (40, 40, 40, 255))
    flat.alpha_composite(image)
    image = flat.convert("RGB")
    image.save(path)
    return image


def start(f: Flow, theme):
    f.start(settings={"theme_mode": theme}, clipsync=True, history=LONG_HISTORY,
            env={"W11C_SHOW_DEBUG": "1"})
    f.open("clipboard")
    time.sleep(1.0)
    # The pointer on the tab bar: no row is hovered.
    f.s.move(*f.at(300, 43))
    time.sleep(0.4)


def changed_box(before, after, threshold=40):
    """The box of the pixels that changed clearly between two pictures, or None."""
    diff = ImageChops.difference(before, after).convert("L").point(lambda v: 255 if v > threshold else 0)
    return diff.getbbox()


# -- 2: the text ends before the controls' column ---------------------------------------------

def text_pixels(image, box, theme):
    """Pixels in `box` that look like text: near white on dark, near black on light."""
    region = image.crop(box)
    count = 0
    for r, g, b in region.getdata():
        if (theme == "dark" and min(r, g, b) > 175) or (theme == "light" and max(r, g, b) < 80):
            count += 1
    return count


def row_text_column(f: Flow, theme):
    start(f, theme)
    image = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-rows")
    w, h = image.size
    # The controls' column: the last 40 px of a row (rows end ROW_INSET px before the popup's
    # edge), Harsh's red line. Below the tab bar and the search box, above the footer.
    box = (w - ROW_INSET - 40, 100, w - ROW_INSET - 2, h - 30)
    count = text_pixels(image, box, theme)
    f.check(f"{theme}: no text in the rows' right 40 px when no row is hovered", count < 4,
            f"{count} text pixels in {box}")


# -- 4: the menu stays inside the popup -------------------------------------------------------

MENU_LINE = re.compile(r"item menu: x=(\S+) y=(\S+) w=(\S+) h=(\S+) side=(\w+) view=(\d+)x(\d+)")


def menu_place(f: Flow, theme, name, open_menu):
    """Opens a menu; returns where the page put it, from its log line (W11C_SHOW_DEBUG).
    Builds before ux-round2 fix 4 log nothing, and a picture diff cannot find the menu (opening
    it also moves the selection): those fail with "no placement logged". The pictures are kept
    for the eye."""
    seen = len(MENU_LINE.findall(f.s.app_log()))
    before = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-{name}-closed")
    open_menu()
    time.sleep(0.6)
    after = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-{name}-open")
    f.s.key(KEY_ESC)  # closes the menu only
    time.sleep(0.4)
    lines = MENU_LINE.findall(f.s.app_log())[seen:]
    if lines:
        x, y, w, h, side, vw, vh = lines[-1]
        x, y, w, h = float(x), float(y), float(w), float(h)
        return (x, y, x + w, y + h), side, (int(vw), int(vh))
    return None, "no placement logged (a build before fix 4?)", after.size


def selected_row_top(image, x, from_y):
    """The top of the selected row's accent ring, looking down the column x from from_y."""
    for y in range(from_y, image.height):
        r, g, b = image.getpixel((x, y))
        if b > 170 and r < 90 and b - g > 50:
            return y
    return None


def check_menu(f: Flow, theme, name, box, side, size, avoid_top=None):
    w, h = size
    if box is None:
        f.check(f"{theme}: {name}: the menu's placement was logged", False, side)
        return
    left, top, right, bottom = box
    f.check(f"{theme}: {name}: menu fully inside the popup", left >= 2 and top >= 2 and right <= w - 2
            and bottom <= h - 2, f"menu {box}, opened {side}, popup {w}x{h}")
    # Three entries (Pin, Send to devices, Delete): about 100 px.
    f.check(f"{theme}: {name}: whole menu (three entries)", bottom - top >= 90, f"menu {box}")
    if avoid_top is not None:
        f.check(f"{theme}: {name}: opens above the row, not over it", bottom <= avoid_top + 1,
                f"menu bottom {bottom}, row top {avoid_top}")


def menu_near_bottom(f: Flow, theme):
    start(f, theme)
    w = f.s.popup()["w"]
    h = f.s.popup()["h"]

    # Right-click near the bottom right corner: the menu must go up and to the left.
    def right_click():
        f.click_popup(w - 30, h - 45, button=3)
    box, side, size = menu_place(f, theme, "right-click", right_click)
    check_menu(f, theme, "right-click at the bottom right", box, side, size)

    # The "..." of a row near the bottom: hover it, find its button (it shows on hover). A few
    # heights, as one may fall in the gap between two rows (the popup is 400 high since round 3).
    f.s.move(*f.at(300, 43))
    time.sleep(0.5)
    plain = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-plain")
    # The button is the strongest change in the right column of the hovered row.
    column = (w - 60, 90, w - 4, h - 20)
    icon, hover_y = None, None
    for hover_y in (h - 60, h - 75, h - 45, h - 90):
        f.s.move(*f.at(150, hover_y))
        time.sleep(0.5)
        hovered = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-hover-bottom")
        icon = changed_box(plain.crop(column), hovered.crop(column), 90)
        if icon is not None:
            break
    if icon is None:
        f.check(f"{theme}: found the bottom row's '...' button", False, "no icon")
        return
    bx = column[0] + (icon[0] + icon[2]) // 2
    by = column[1] + (icon[1] + icon[3]) // 2

    def more_button():
        f.s.move(*f.at(150, hover_y))
        time.sleep(0.4)
        f.click_popup(bx, by)
    box, side, size = menu_place(f, theme, "more-button", more_button)
    row_top = selected_row_top(hovered, w // 2, 200)
    check_menu(f, theme, "'...' of a row near the bottom", box, side, size, avoid_top=row_top)

    # The keyboard: the last row selected (the list scrolled to the bottom), Shift+F10.
    f.s.move(*f.at(300, 43))
    for _ in range(len(LONG_HISTORY) + 2):
        f.s.key(KEY_DOWN)
        time.sleep(0.05)
    time.sleep(0.4)

    def shift_f10():
        f.s.key(KEY_SHIFT, KEY_F10)
    box, side, size = menu_place(f, theme, "shift-f10", shift_f10)
    check_menu(f, theme, "Shift+F10 on the last row", box, side, size)


# -- 6 (round 2) and B49 (round 3): the scrollbar never covers the rows ---------------------------------------------------

def scrollbar_gutter(f: Flow, theme):
    start(f, theme)
    w, h = f.s.popup()["w"], f.s.popup()["h"]
    # Show the scrollbar first (an overlay scrollbar only appears on movement), pointer away.
    f.s.scroll(*f.at(150, 300), 1)
    f.s.scroll(*f.at(150, 300), -1)
    f.s.move(*f.at(300, 43))
    time.sleep(0.3)
    rest = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-rest")
    # Hover the scrollbar (an overlay scrollbar widens), then press and hold on it (no scroll).
    # At w-9: on the thumb, out of the 5 px where a press resizes the popup (B50).
    f.s.move(*f.at(w - 9, 140))
    time.sleep(0.8)
    hover = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-hover")
    f.s.eval("T.pointer.notify_button(T.now(), 1, 1)")
    time.sleep(0.6)
    held = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-drag")
    f.s.eval("T.pointer.notify_button(T.now(), 1, 0)")
    time.sleep(0.3)
    # A drag on the strip beside the thumb scrolls the list (round 3: the strip is the target).
    f.s.move(*f.at(w - 9, 140))
    f.s.eval("T.pointer.notify_button(T.now(), 1, 1)")
    for step in range(1, 6):
        f.s.move(*f.at(w - 9, 140 + step * 20))
        time.sleep(0.05)
    time.sleep(0.3)
    dragged = popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-dragged")
    f.s.eval("T.pointer.notify_button(T.now(), 1, 0)")
    moved = changed_box(rest, dragged, 25)
    f.check(f"{theme}: dragging the thumb scrolls the list", moved is not None and moved[0] < 40,
            f"changed {moved}")
    # Rows end 16 px before the edge (round 3; 12 in round 2); their border and focus ring
    # reach w-15. The scrollbar may only draw to the right of that, in the rows' inset.
    for label, image in (("hovered", hover), ("pressed", held)):
        box = changed_box(rest, image, 25)
        f.check(f"{theme}: scrollbar {label}: nothing drawn over the rows",
                box is None or box[0] >= w - 15, f"changed {box}, popup width {w}")
    # And the thumb is there, right of the rows: the strip has a thumb (light and dark parts).
    strip = [sum(rest.getpixel((w - 8, y))) / 3 for y in range(70, h - 10)]
    f.check(f"{theme}: a scrollbar thumb is drawn right of the rows", max(strip) - min(strip) > 12,
            f"luminance {min(strip):.0f}..{max(strip):.0f} at x={w - 8}")
    # Round 3 (B49): thin at rest, thicker hovered (an overlay bar, GNOME and macOS style).
    y = 70 + max(range(len(strip)), key=lambda i: abs(strip[i] - strip[-1]))
    rest_w, hover_w = thumb_width(rest, w, y), thumb_width(hover, w, y)
    f.check(f"{theme}: the thumb is thin at rest", 2 <= rest_w <= 5, f"{rest_w} px at y={y}")
    f.check(f"{theme}: the thumb grows on hover", hover_w >= rest_w + 3 and hover_w <= 9,
            f"{rest_w} px at rest, {hover_w} px hovered, at y={y}")


def thumb_width(image, w, y):
    """How many pixels of row y, in the 16 px strip at the right edge, differ from the list's
    background (taken at w-4, between the thumb and the window's border)."""
    background = image.getpixel((w - 4, y))
    return sum(1 for x in range(w - 16, w - 4)
               if sum(abs(a - b) for a, b in zip(image.getpixel((x, y)), background)) > 30)


def shots(label):
    """The pictures for docs/img/ (ux-round2/, round3/), both themes."""
    for theme in THEMES:
        RUN[0] += 1
        with Session() as s:
            f = Flow(s, Check(f"shots-{theme}"))
            start(f, theme)
            w, h = s.popup()["w"], s.popup()["h"]
            popup_image(f, f"layout-rows-{theme}-{label}")
            s.move(*f.at(150, 157))
            time.sleep(0.5)
            popup_image(f, f"layout-hover-{theme}-{label}")
            f.click_popup(w - 30, h - 45, button=3)
            time.sleep(0.5)
            popup_image(f, f"layout-menu-{theme}-{label}")
            s.key(KEY_ESC)
            time.sleep(0.3)
            # The scrollbar at rest (after a scroll, pointer on the header), hovered, pressed.
            s.scroll(*f.at(150, 300), 1)
            s.scroll(*f.at(150, 300), -1)
            s.move(*f.at(300, 43))
            time.sleep(0.4)
            popup_image(f, f"layout-scrollbar-idle-{theme}-{label}")
            s.move(*f.at(w - 9, 140))
            time.sleep(0.8)
            popup_image(f, f"layout-scrollbar-hover-{theme}-{label}")
            s.eval("T.pointer.notify_button(T.now(), 1, 1)")
            time.sleep(0.6)
            popup_image(f, f"layout-scrollbar-{theme}-{label}")
            s.eval("T.pointer.notify_button(T.now(), 1, 0)")
            # The emoji grid's scrollbar, at rest and hovered.
            s.move(*f.at(300, 43))
            f.click_popup(127, 43)
            time.sleep(0.8)
            s.scroll(*f.at(150, 300), 1)
            s.scroll(*f.at(150, 300), -1)
            s.move(*f.at(300, 43))
            time.sleep(0.4)
            popup_image(f, f"layout-emoji-scrollbar-idle-{theme}-{label}")
            s.move(*f.at(w - 9, 200))
            time.sleep(0.8)
            popup_image(f, f"layout-emoji-scrollbar-hover-{theme}-{label}")
    print("written to", OUT)


# -- round 3, part 4: image rows and the popup's size (layout spec 2026-12) ---------------------

def picture_png(w, h, alpha=False):
    """A picture with something to see in it (bands and a disc), as base64 PNG."""
    import base64
    import io
    from PIL import ImageDraw
    image = Image.new("RGBA", (w, h), (40, 110, 180, 0 if alpha else 255))
    draw = ImageDraw.Draw(image)
    draw.rectangle([0, h * 2 // 3, w, h], fill=(47, 107, 79, 255))
    draw.ellipse([w * 0.6, h * 0.1, w * 0.6 + min(w, h) * 0.3, h * 0.1 + min(w, h) * 0.3],
                 fill=(255, 210, 122, 255))
    buffer = io.BytesIO()
    image.save(buffer, "PNG")
    return base64.b64encode(buffer.getvalue()).decode()


# The layout spec's table: (w, h, alpha).
PICTURES = [(555, 669, False), (1920, 1080, False), (1500, 500, False), (1000, 400, False),
            (2000, 200, False), (16, 16, False), (600, 600, True), (8000, 6000, False)]
# The frame's width: the row's content width (about 270 at 360 px; measured by the row).
FRAME_W, FRAME_MAX, FRAME_MIN = 270, 96, 40


def image_item(i, w, h, alpha, minutes_ago):
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - minutes_ago * 60))
    return {"id": f"img-{i}", "content": {"type": "Image", "data": {
        "base64": picture_png(w, h, alpha), "width": w, "height": h}},
        "timestamp": stamp, "pinned": False, "preview": f"Image ({w}x{h}) #{1000 + i}"}


def expected_frame_h(w, h, frame_w=FRAME_W):
    """thumbGeometry.ts's frame height, for a frame frame_w wide."""
    scale = min(frame_w / w, FRAME_MAX / h, 2)
    if scale >= 2:
        return max(FRAME_MIN, min(FRAME_MAX, round(h * scale)))
    if w / h >= frame_w / FRAME_MAX:
        return max(FRAME_MIN, round(frame_w / (w / h)))
    return FRAME_MAX


IMAGE_HISTORY = [image_item(i, w, h, a, 2 + i) for i, (w, h, a) in enumerate(PICTURES)]


def start_images(f: Flow, theme):
    f.start(settings={"theme_mode": theme}, clipsync=True, history=IMAGE_HISTORY,
            env={"W11C_SHOW_DEBUG": "1"})
    f.open("clipboard")
    time.sleep(1.5)
    f.s.move(*f.at(300, 43))
    time.sleep(0.4)


def image_rows(f: Flow, theme):
    start_images(f, theme)
    popup = f.s.popup()
    f.check(f"{theme}: the popup is 360 x 400", (popup["w"], popup["h"]) == (360, 400),
            f"{popup['w']} x {popup['h']}")
    # Rows below the fold report when scrolled into view: scroll to the end and back.
    for _ in range(12):
        f.s.scroll(*f.at(150, 250), 3)
        time.sleep(0.15)
    time.sleep(0.5)
    popup_image(f, f"{f.check.name}-{theme}-{RUN[0]}-end")
    reports = {}
    for line in f.s.app_log().splitlines():
        m = re.search(r"image row: (\d+)x(\d+) frame=(\d+)x(\d+) card=(\d+) icon=(\w+) footer=(.*?)"
                      r"(?: \(mono=|$)", line)
        if m:
            reports[(int(m[1]), int(m[2]))] = m
    for w, h, _alpha in PICTURES:
        m = reports.get((w, h))
        if not f.check(f"{theme}: {w}x{h}: the row reported its layout", m is not None,
                       f"reports for {sorted(reports)}"):
            continue
        frame_w, frame_h, card = int(m[3]), int(m[4]), int(m[5])
        want = expected_frame_h(w, h, frame_w)
        f.check(f"{theme}: {w}x{h}: no type icon", m[6] == "none", m[6])
        # The frame is the row's whole content width (no icon): 268 to 272 at 360 px.
        f.check(f"{theme}: {w}x{h}: frame about {FRAME_W} wide, {want} high",
                abs(frame_w - FRAME_W) <= 2 and abs(frame_h - want) <= 1, f"{frame_w} x {frame_h}")
        # Card = frame + 8 + 8 padding + gap, footer line and borders (36 at the 14 px root).
        f.check(f"{theme}: {w}x{h}: card = frame + 34 to 38", 34 <= card - frame_h <= 38,
                f"card {card}, frame {frame_h}")
        f.check(f"{theme}: {w}x{h}: the footer has the size", f"{w} × {h}" in m[7], m[7])
    log = f.s.app_log()
    f.check(f"{theme}: old items got thumbnails after the load", "[Thumbnails]" in log,
            "no [Thumbnails] line")


def image_shots(label):
    """Pictures of the image rows (top, and scrolled), both themes."""
    for theme in THEMES:
        RUN[0] += 1
        with Session() as s:
            f = Flow(s, Check(f"image-shots-{theme}"))
            start_images(f, theme)
            popup_image(f, f"layout-images-top-{theme}-{label}")
            for step in range(1, 4):
                s.scroll(*f.at(150, 250), 3)
                time.sleep(0.4)
                popup_image(f, f"layout-images-{step}-{theme}-{label}")
    print("written to", OUT)


# -- Send flow B (2026-12-30): the cue and the send's feedback move no row ---------------------

KEY_CTRL = 29
CUE_LINE = re.compile(r"send cue: row=(-?\d+)(?: left=(\d+) top=(\d+) right=(\d+) bottom=(\d+))?")
NOTICE_LINE = re.compile(r"send notice: (\w+) (.*?)(?: \(mono=[^)]*\))?$", re.M)
# The bottom notice: absolute, 12 px from the bottom, one or two lines.
NOTICE_ZONE = 60
# A point on the second row of LONG_HISTORY (the first, three lines long, ends at 220).
ROW_Y = 260


def cue_rect(f: Flow):
    """The last cue line: (row, (left, top, right, bottom) or None)."""
    lines = CUE_LINE.findall(f.s.app_log())
    if not lines:
        return None, None
    row, *box = lines[-1]
    return int(row), (tuple(int(v) for v in box) if box[0] else None)


def inside(box, rect, slack=2):
    """Whether `box` (a changed area) lies within `rect` widened by `slack` px."""
    l, t, r, b = rect
    return box[0] >= l - slack and box[1] >= t - slack and box[2] <= r + slack and box[3] <= b + slack


def changed_box_but_clock(before, after):
    """changed_box, blind to the "Nm ago" digits (x 60 to 80), which tick over a minute while a
    scenario waits. A row that moved or grew still shows in every other column."""
    a, b = before.copy(), after.copy()
    for image in (a, b):
        image.paste((0, 0, 0), (60, 0, 80, image.height))
    return changed_box(a, b)


def hold_ctrl(f: Flow, down=True):
    f.s.eval(f"T.keyboard.notify_key(T.now(), {KEY_CTRL}, {1 if down else 0})")


def send_cue_layout(f: Flow, theme, label=None):
    """Hover a row, hold Ctrl: only that row changes (the outline and the send icon), nothing
    moves. Ctrl+click: the row's icon and the bottom notice change, no row grows or moves, and
    the item stays where it was. Released: as before. `label` also keeps the pictures for the
    docs (cue and sent)."""
    start(f, theme)
    w, h = f.s.popup()["w"], f.s.popup()["h"]
    name = f"{f.check.name}-{theme}-{RUN[0]}"
    # Select the second row first (Down), so the click that sends does not also move the
    # selection ring: then any change is the send's own.
    f.s.key(KEY_DOWN)
    time.sleep(0.3)
    f.s.move(*f.at(150, ROW_Y))
    time.sleep(0.5)
    hovered = popup_image(f, f"{name}-hovered")
    f.check(f"{theme}: the picture is the popup's own size", hovered.size == (w, h), (hovered.size, w, h))

    hold_ctrl(f)
    wait_for(lambda: (cue_rect(f)[0] is not None and cue_rect(f)[0] >= 0), 3, "the send cue")
    time.sleep(0.3)
    row, rect = cue_rect(f)
    cue = popup_image(f, f"{name}-cue")
    f.check(f"{theme}: the cue is on the hovered row", rect is not None and rect[1] <= ROW_Y <= rect[3],
            (row, rect))
    if rect is None:
        hold_ctrl(f, False)
        return
    box = changed_box(hovered, cue)
    f.check(f"{theme}: holding Ctrl changes only the cued row", box is not None and inside(box, rect),
            f"changed {box}, row {rect}")
    f.check(f"{theme}: the cue is drawn along the whole row (its outline)",
            box is not None and box[2] - box[0] >= (rect[2] - rect[0]) - 6, f"changed {box}, row {rect}")

    before_ids = [i["id"] for i in f.saved_history()]
    f.s.click(*f.at(150, ROW_Y))
    wait_for(lambda: NOTICE_LINE.findall(f.s.app_log()), 3, "the send notice")
    # The window picture can lag the page by a frame or two: wait for the notice to be drawn.
    bottom = (0, h - NOTICE_ZONE, w, h)
    sent = cue
    for _ in range(12):
        time.sleep(0.1)
        sent = popup_image(f, f"{name}-sent")
        if changed_box(cue.crop(bottom), sent.crop(bottom)) is not None:
            break
    list_area = (0, 0, w, h - NOTICE_ZONE)
    box = changed_box(cue.crop(list_area), sent.crop(list_area))
    f.check(f"{theme}: after the send only the row's icon changes above the notice (no status line)",
            box is None or inside(box, rect), f"changed {box}, row {rect}")
    notice = changed_box(cue.crop(bottom), sent.crop(bottom))
    f.check(f"{theme}: the bottom notice shows", notice is not None, notice)
    after_ids = [i["id"] for i in f.saved_history()]
    f.check(f"{theme}: the sent item stays where it was in the list", after_ids == before_ids,
            (before_ids[:4], after_ids[:4]))

    time.sleep(3.5)  # the notice (3 s) and the icon (1.5 s) are gone
    settled = popup_image(f, f"{name}-settled")
    box = changed_box_but_clock(cue, settled)
    f.check(f"{theme}: once the notice is gone the popup is as it was with the cue",
            box is None or inside(box, rect), f"changed {box}")
    hold_ctrl(f, False)
    time.sleep(0.4)
    released = popup_image(f, f"{name}-released")
    box = changed_box_but_clock(hovered, released)
    f.check(f"{theme}: releasing Ctrl gives the plain hovered row back", box is None or inside(box, rect),
            f"changed {box}")
    if label:
        for what, image in (("cue", cue), ("sent", sent), ("hovered", hovered)):
            image.save(OUT / f"send-{what}-{theme}-{label}.png")


def send_shots(label):
    """The pictures for docs/img/send-ctrl/, both themes (with the checks of send_cue_layout)."""
    for theme in THEMES:
        RUN[0] += 1
        with Session() as s:
            f = Flow(s, Check(f"send-shots-{theme}"))
            send_cue_layout(f, theme, label)
    print("written to", OUT)


SCENARIOS = {fn.__name__: fn for fn in [row_text_column, menu_near_bottom, scrollbar_gutter, image_rows,
                                         send_cue_layout]}


def main():
    args = sys.argv[1:]
    if args[:1] == ["shots"]:
        shots(args[1] if len(args) > 1 else "now")
        return
    if args[:1] == ["send-shots"]:
        send_shots(args[1] if len(args) > 1 else "now")
        return
    if args[:1] == ["image-shots"]:
        image_shots(args[1] if len(args) > 1 else "now")
        return
    results = []
    for name in args or list(SCENARIOS):
        for theme in THEMES:
            RUN[0] += 1
            print(f"== {name} ({theme})", flush=True)
            check = Check(name)
            try:
                with Session() as s:
                    SCENARIOS[name](Flow(s, check), theme)
                    (OUT / f"{name}-{theme}-{RUN[0]}.app.log").write_text(s.app_log())
            except Exception as error:
                check("scenario ran to the end", False, f"{error!r}")
                traceback.print_exc()
            (OUT / "app.log").unlink(missing_ok=True)
            results.append({"scenario": f"{name}-{theme}", "ok": check.ok, "checks": check.checks})
            print(f"   {'PASS' if check.ok else 'FAIL'} {name} ({theme})", flush=True)
    (OUT / "layout-results.json").write_text(json.dumps(results, indent=1, ensure_ascii=False))
    passed = sum(r["ok"] for r in results)
    print(f"\n{passed}/{len(results)} scenarios passed")
    sys.exit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
