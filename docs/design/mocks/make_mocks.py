"""Draws the mock screenshots of docs/design/ui-ideas-2026-12.md over real screenshots.

    python3 docs/design/mocks/make_mocks.py

Inputs: docs/design/img/now-clipboard.png and now-emoji.png (taken by
scripts/clipsync-live/run.sh --fake-feed). Outputs: docs/design/img/mock-*.png. The mocks are
drawings, not the app: colours are sampled from the screenshots, text is Noto Sans.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

IMG = Path(__file__).resolve().parent.parent / "img"
FONT = "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"
BOLD = "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"
SYMBOLS = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"

ACCENT = (0, 120, 212)
CHIP = (58, 58, 58)
CARD = (45, 45, 45)
BG = (38, 38, 38)
TEXT = (235, 235, 235)
TEXT2 = (160, 160, 160)
PHONE, TABLET = (240, 119, 90), (31, 163, 154)  # the app's coral and teal


def font(size, bold=False):
    return ImageFont.truetype(BOLD if bold else FONT, size)


def chip(draw, x, y, label, fill=CHIP, dot=None, color=TEXT):
    f = font(12)
    w = int(draw.textlength(label, font=f)) + (26 if dot else 16)
    draw.rounded_rectangle((x, y, x + w, y + 22), radius=11, fill=fill)
    tx = x + 8
    if dot:
        draw.ellipse((tx, y + 7, tx + 8, y + 15), fill=dot)
        tx += 12
    draw.text((tx, y + 3), label, font=f, fill=color)
    return x + w + 6


def device_filter():
    """Idea 1: filter chips under the header while clipsync runs."""
    now = Image.open(IMG / "now-clipboard.png").convert("RGB")
    out = now.copy()
    band_top, band = 112, 32
    out.paste(now.crop((0, band_top, now.width, now.height - band)), (0, band_top + band))
    d = ImageDraw.Draw(out)
    d.rectangle((0, band_top, now.width - 8, band_top + band - 1), fill=BG)
    x = chip(d, 14, band_top + 5, "All", fill=ACCENT)
    x = chip(d, x, band_top + 5, "Test phone", dot=PHONE)
    x = chip(d, x, band_top + 5, "Test tablet", dot=TABLET)
    chip(d, x, band_top + 5, "This computer")
    out.save(IMG / "mock-device-filter.png")


def sent_confirmation():
    """Idea 2: after Send to devices, which devices confirmed it (from flow 'arrived')."""
    now = Image.open(IMG / "now-clipboard.png").convert("RGB")
    out = now.copy()
    d = ImageDraw.Draw(out)
    # The time line of the first history item ("Meeting moved to 4 pm").
    y = 162
    d.rectangle((60, y - 2, 340, y + 16), fill=now.getpixel((300, y + 6)))
    d.text((61, y - 1), "\u2713", font=ImageFont.truetype(SYMBOLS, 12), fill=(108, 203, 95))
    d.text((76, y - 2), "Sent \u00b7 arrived on", font=font(12), fill=TEXT2)
    d.ellipse((182, y + 4, 190, y + 12), fill=PHONE)
    d.text((194, y - 2), "Test phone", font=font(12), fill=TEXT2)
    d.ellipse((264, y + 4, 272, y + 12), fill=TABLET)
    d.text((276, y - 2), "tablet", font=font(12), fill=TEXT2)
    out.save(IMG / "mock-sent-confirmation.png")


def placed_strip():
    """Idea 3: the footer of a kept-open picker shows what was placed, with undo."""
    now = Image.open(IMG / "now-emoji.png").convert("RGB")
    out = now.copy()
    d = ImageDraw.Draw(out)
    top = now.height - 36
    d.rectangle((0, top, now.width - 1, now.height - 1), fill=BG)
    d.line((0, top, now.width, top), fill=CHIP)
    d.text((12, top + 9), "Placed", font=font(12), fill=TEXT2)
    # The first three emojis of the grid, cut from the screenshot itself.
    for i in range(3):
        cx = 33 + 42 * i
        glyph = now.crop((cx - 14, 153, cx + 14, 181)).resize((22, 22))
        out.paste(glyph, (62 + 26 * i, top + 7))
    d.text((150, top + 9), "Ctrl+Z undoes the last \u00b7 Esc closes", font=font(12), fill=TEXT2)
    out.save(IMG / "mock-placed-strip.png")


def status_dot():
    """Idea 4: a quiet clipsync state next to the count: synced, paused or offline."""
    now = Image.open(IMG / "now-clipboard.png").convert("RGB")
    out = now.copy()
    d = ImageDraw.Draw(out)
    d.rectangle((110, 82, 250, 102), fill=BG)
    d.ellipse((114, 88, 122, 96), fill=(108, 203, 95))
    d.text((127, 83), "synced \u00b7 2 devices", font=font(12), fill=TEXT2)
    out.save(IMG / "mock-status.png")


if __name__ == "__main__":
    device_filter()
    sent_confirmation()
    placed_strip()
    status_dot()
    print("wrote", ", ".join(sorted(p.name for p in IMG.glob("mock-*.png"))))
