"""Draws the Send-flow mockups of docs/design/send-flow-2026-12.md over real screenshots.

    python3 docs/design/mocks/send_flow.py

Inputs: docs/design/img/send-base-hover.png and send-base-rows.png (the ux-round2 build in the
nested GUI harness: `scripts/gui-test/run.sh --keep layout.py shots after`, the dark
layout-hover and layout-rows pictures). Outputs: docs/design/img/send-a-button.png and
send-b-ctrl-mode.png, each two popups side by side (before and after the click). Drawings, not
the app: colours are sampled from the screenshots, text is Noto Sans.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

IMG = Path(__file__).resolve().parent.parent / "img"
FONT = "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"
BOLD = "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"

ACCENT = (0, 120, 212)
CARD = (45, 45, 45)
TOAST = (58, 58, 58)
TEXT = (235, 235, 235)
TEXT2 = (170, 170, 170)
OK = (108, 203, 95)
W, H = 360, 480


def font(size, bold=False):
    return ImageFont.truetype(BOLD if bold else FONT, size)


def send_icon(d, cx, cy, color=TEXT2):
    """A paper plane, about 14 px."""
    d.polygon([(cx - 7, cy - 6), (cx + 7, cy), (cx - 7, cy + 6), (cx - 4, cy)], outline=color)
    d.line([(cx - 4, cy), (cx + 7, cy)], fill=color)


def check_icon(d, cx, cy, color=OK):
    d.line([(cx - 6, cy), (cx - 2, cy + 4), (cx + 6, cy - 5)], fill=color, width=2)


def toast(d, text, icon=True):
    top = H - 52
    d.rounded_rectangle((12, top, W - 12, top + 38), radius=8, fill=TOAST)
    x = 26
    if icon:
        check_icon(d, x + 4, top + 19)
        x += 18
    d.text((x, top + 9), text, font=font(13), fill=TEXT)


def label(img, text):
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((W - 118, H - 96, W - 12, H - 72), radius=6, fill=(0, 0, 0))
    d.text((W - 110, H - 93), text, font=font(12, True), fill=(255, 210, 90))


def narrow_text(img):
    """The first row's text wraps 28 px earlier (the column holds one more button): redrawn,
    three lines, the last one ellipsized (the row's line clamp)."""
    d = ImageDraw.Draw(img)
    d.rectangle((58, 138, 293, 194), fill=CARD)
    d.rectangle((290, 161, 320, 194), fill=CARD)
    for i, line in enumerate(["Win11Clip: a test build is ready for", "you to try. Install it with the",
                              "backup script and tell me what yo…"]):
        d.text((61, 139 + i * 17.5), line, font=font(13), fill=TEXT)


def option_a():
    hover = Image.open(IMG / "send-base-hover.png").convert("RGB")
    narrow_text(hover)
    # 1: the hovered row's controls: send, then "…" (the "…" is at x 329).
    one = hover.copy()
    d = ImageDraw.Draw(one)
    d.rounded_rectangle((292, 136, 316, 160), radius=5, fill=(60, 60, 60))
    send_icon(d, 304, 148, TEXT)
    label(one, "1  hover: send")
    # 2: clicked: the icon is a check for a moment, the result is in the toast, no row moves.
    two = hover.copy()
    d = ImageDraw.Draw(two)
    d.rounded_rectangle((292, 136, 316, 160), radius=5, fill=(60, 60, 60))
    check_icon(d, 304, 148)
    toast(d, "Sent to Test phone and Test tablet")
    label(two, "2  sent")
    out = Image.new("RGB", (W * 2 + 16, H), (24, 24, 24))
    out.paste(one, (0, 0))
    out.paste(two, (W + 16, 0))
    out.save(IMG / "send-a-button.png")


def option_b():
    rows = Image.open(IMG / "send-base-rows.png").convert("RGB")
    # 1: Ctrl held: the footer says what a click does, the hovered row has an accent outline.
    one = rows.copy()
    d = ImageDraw.Draw(one)
    d.rounded_rectangle((11, 290, 348, 345), radius=6, outline=ACCENT, width=2)
    send_icon(d, 330, 317, ACCENT)
    d.rectangle((0, H - 34, W, H), fill=ACCENT)
    send_icon(d, 22, H - 17, (255, 255, 255))
    d.text((36, H - 27), "Click an item to send it to your devices", font=font(12), fill=(255, 255, 255))
    label(one, "1  Ctrl held")
    # 2: clicked: the toast, the rows unchanged.
    two = rows.copy()
    d = ImageDraw.Draw(two)
    toast(d, "Sent to Test phone and Test tablet")
    label(two, "2  sent")
    # Below panel 1: the footer when Ctrl is not held (the footer shows on short lists).
    out = Image.new("RGB", (W * 2 + 16, H + 44), (24, 24, 24))
    out.paste(one, (0, 0))
    out.paste(two, (W + 16, 0))
    d = ImageDraw.Draw(out)
    d.rectangle((0, H + 8, W, H + 40), fill=CARD)
    d.text((14, H + 15), "Hold Shift to paste in terminal  ·  Ctrl: send to devices", font=font(12),
           fill=TEXT2)
    out.save(IMG / "send-b-ctrl-mode.png")


if __name__ == "__main__":
    option_a()
    option_b()
    print("written:", IMG / "send-a-button.png", IMG / "send-b-ctrl-mode.png")
