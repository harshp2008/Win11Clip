"""Draws the SVG sketches of docs/design/layout-spec-2026-12.md.

    python3 docs/design/mocks/layout_sketches.py

Outputs docs/design/img/layout-popup-size.svg and docs/design/img/layout-image-rows.svg. They are
drawings at 1:1 (one SVG unit is one CSS px at scale 1), not screenshots. Pictures are drawn as a
gradient with a hill and a sun; the blurred backdrop is the same drawing, scaled to cover and
blurred. `thumb_geometry` is the spec's sizing rule, written once here so the sketches and the
spec agree; round 3 ports it to TypeScript with the same test cases.
"""

from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "img"

# Geometry of the 360 px popup (spec, "Numbers").
CARD_W = 334  # list pl-3 (12) + pr-1.5 (6) + 6 px scrollbar gutter + 1 px border each side
FRAME_W = 274  # card inner width 308 (border 1, padding 12) minus the controls column (34)
THUMB_MAX_H = 96
THUMB_MIN_H = 40
COVER_FROM = 0.8  # crop to fill when it removes at most 20 % of the picture
MAX_UPSCALE = 2.0

BG, CARD, BORDER = "#202020", "#2d2d2d", "#3a3a3a"
TEXT, TEXT3, SURFACE = "#ffffff", "#9e9e9e", "#383838"
ACCENT = "#0078d4"
FONT = "font-family='Segoe UI Variable, Noto Sans, sans-serif'"


def thumb_geometry(w, h, has_alpha=False):
    """The image row's frame and picture for a w x h picture.

    Returns (frame_h, pic_w, pic_h, mode, backdrop): the frame is FRAME_W wide; the picture is
    centred in it; mode is "fill" (exactly the frame), "cover" (cropped to the frame) or
    "contain"; backdrop is "blur" or "surface" where the picture leaves part of the frame free.
    """
    aspect = w / h
    frame_aspect = FRAME_W / THUMB_MAX_H  # 2.854
    scale = min(FRAME_W / w, THUMB_MAX_H / h, MAX_UPSCALE)
    tiny = scale >= MAX_UPSCALE  # shown at most 2x, so smaller than the frame
    if tiny:
        pic_w, pic_h = round(w * scale), round(h * scale)
        frame_h = max(THUMB_MIN_H, min(THUMB_MAX_H, pic_h))
        return frame_h, pic_w, pic_h, "contain", "surface"
    if aspect >= frame_aspect:  # wide: full width, the frame takes the picture's height
        pic_w, pic_h = FRAME_W, round(FRAME_W / aspect)
        frame_h = max(THUMB_MIN_H, pic_h)
        mode = "fill" if frame_h == pic_h else "contain"
        return frame_h, pic_w, pic_h, mode, ("surface" if has_alpha else "blur")
    if aspect >= COVER_FROM * frame_aspect:  # a little taller than the frame: crop to fill
        return THUMB_MAX_H, FRAME_W, THUMB_MAX_H, "cover", None
    pic_w, pic_h = round(THUMB_MAX_H * aspect), THUMB_MAX_H  # taller: whole picture
    return THUMB_MAX_H, pic_w, pic_h, "contain", ("surface" if has_alpha else "blur")


def text(x, y, s, size=12, fill=TEXT, anchor="start", weight="normal"):
    return (
        f"<text x='{x}' y='{y}' {FONT} font-size='{size}' fill='{fill}' "
        f"text-anchor='{anchor}' font-weight='{weight}'>{s}</text>"
    )


def picture(pid, x, y, w, h, extra=""):
    """A stand-in picture filling x, y, w, h."""
    return (
        f"<g {extra}><svg x='{x}' y='{y}' width='{w}' height='{h}' viewBox='0 0 100 100' "
        f"preserveAspectRatio='none'><rect width='100' height='100' fill='url(#{pid})'/>"
        "<circle cx='74' cy='28' r='10' fill='#ffd27a'/>"
        "<path d='M0 100 L0 70 L30 42 L55 66 L72 52 L100 78 L100 100 Z' fill='#2f6b4f'/>"
        "</svg></g>"
    )


def defs():
    return (
        "<defs>"
        "<linearGradient id='sky' x1='0' y1='0' x2='0' y2='1'>"
        "<stop offset='0' stop-color='#f0a35e'/><stop offset='1' stop-color='#5b8fd6'/>"
        "</linearGradient>"
        "<filter id='blur' x='-20%' y='-20%' width='140%' height='140%'>"
        "<feGaussianBlur stdDeviation='14'/></filter>"
        "<pattern id='px' width='4' height='4' patternUnits='userSpaceOnUse'>"
        "<rect width='4' height='4' fill='#e0e0e0'/><rect width='2' height='2' fill='#4a90d9'/>"
        "<rect x='2' y='2' width='2' height='2' fill='#4a90d9'/></pattern>"
        "</defs>"
    )


def dots(x, y):
    return "".join(f"<circle cx='{x + i * 5}' cy='{y}' r='1.4' fill='{TEXT3}'/>" for i in range(3))


def image_card(ox, oy, w, h, footer, has_alpha=False, tiny_pattern=False):
    """A new image row at ox, oy; returns (svg, card height)."""
    frame_h, pw, ph, mode, backdrop = thumb_geometry(w, h, has_alpha)
    card_h = 1 + 8 + frame_h + 4 + 16 + 8 + 1
    fx, fy = ox + 13, oy + 9
    clip = f"clip{ox}_{oy}"
    s = [
        f"<rect x='{ox + 0.5}' y='{oy + 0.5}' width='{CARD_W - 1}' height='{card_h - 1}' rx='8' "
        f"fill='{CARD}' stroke='{BORDER}'/>",
        f"<clipPath id='{clip}'><rect x='{fx}' y='{fy}' width='{FRAME_W}' height='{frame_h}' "
        "rx='4'/></clipPath>",
        f"<g clip-path='url(#{clip})'>",
    ]
    px, py = fx + (FRAME_W - pw) / 2, fy + (frame_h - ph) / 2
    if backdrop == "blur":
        # the same picture, scaled to cover the frame, blurred and dimmed
        cover = max(FRAME_W / w, frame_h / h)
        cw, ch = w * cover, h * cover
        s.append(
            picture("sky", fx + (FRAME_W - cw) / 2, fy + (frame_h - ch) / 2, cw, ch,
                    "filter='url(#blur)'")
        )
        s.append(f"<rect x='{fx}' y='{fy}' width='{FRAME_W}' height='{frame_h}' "
                 "fill='#000' opacity='0.35'/>")
    elif backdrop == "surface":
        s.append(f"<rect x='{fx}' y='{fy}' width='{FRAME_W}' height='{frame_h}' fill='{SURFACE}'/>")
    if tiny_pattern:
        s.append(f"<rect x='{px}' y='{py}' width='{pw}' height='{ph}' fill='url(#px)'/>")
    elif has_alpha:
        s.append(f"<circle cx='{px + pw / 2}' cy='{py + ph / 2}' r='{min(pw, ph) / 2.4}' "
                 f"fill='{ACCENT}'/>")
        s.append(text(px + pw / 2, py + ph / 2 + 6, "W", 18, TEXT, "middle", "bold"))
    else:
        s.append(picture("sky", px, py, pw, ph))
    s.append("</g>")
    s.append(text(fx, fy + frame_h + 4 + 12, footer, 12, TEXT3))
    s.append(dots(ox + CARD_W - 28, oy + 18))
    return "".join(s), card_h, (frame_h, pw, ph, mode, backdrop)


def old_image_card(ox, oy, w, h):
    """The image row as it is on fix/ux-round2."""
    card_h = 1 + 12 + 96 + 4 + 16 + 12 + 1
    col_x, col_w = ox + 13 + 32 + 12, 230
    ph = 96
    pw = round(96 * w / h)
    s = [
        f"<rect x='{ox + 0.5}' y='{oy + 0.5}' width='{CARD_W - 1}' height='{card_h - 1}' rx='8' "
        f"fill='{CARD}' stroke='{BORDER}'/>",
        f"<rect x='{ox + 13}' y='{oy + 13}' width='32' height='32' rx='6' fill='{SURFACE}'/>",
        f"<rect x='{ox + 21}' y='{oy + 21}' width='16' height='16' rx='2' fill='none' "
        f"stroke='{TEXT3}' stroke-width='1.5'/>",
        f"<path d='M{ox + 23} {oy + 35} l4 -5 l3 3 l2 -2 l4 4' fill='none' stroke='{TEXT3}' "
        "stroke-width='1.3'/>",
        f"<rect x='{col_x}' y='{oy + 13}' width='{pw}' height='{ph}' rx='4' fill='#000' "
        "opacity='0.1'/>",
        picture("sky", col_x, oy + 13, pw, ph),
        f"<rect x='{col_x + col_w - 64}' y='{oy + 13 + 96 - 24}' width='60' height='20' rx='4' "
        "fill='#000' opacity='0.6'/>",
        text(col_x + col_w - 34, oy + 13 + 96 - 10, f"{w}×{h}", 12, TEXT, "middle"),
        text(col_x, oy + 13 + 96 + 4 + 12, "12h ago", 12, TEXT3),
        f"<rect x='{col_x + pw + 8}' y='{oy + 20}' width='{col_w - pw - 76}' height='60' "
        "fill='none' stroke='#ff5f5f' stroke-dasharray='4 3'/>",
        text(col_x + pw + 14, oy + 54, "dead space", 11, "#ff8f8f"),
    ]
    return "".join(s), card_h


def compact_cards(ox, oy):
    """Compact mode, now and new."""
    s = []
    for i, (label, new) in enumerate([("now", False), ("new", True)]):
        y = oy + i * 50
        s.append(f"<rect x='{ox + 0.5}' y='{y + 0.5}' width='{CARD_W - 1}' height='41' rx='8' "
                 f"fill='{CARD}' stroke='{BORDER}'/>")
        if new:
            clip = f"cclip{i}"
            s.append(f"<clipPath id='{clip}'><rect x='{ox + 9}' y='{y + 9}' width='32' "
                     "height='24' rx='4'/></clipPath>")
            s.append(f"<g clip-path='url(#{clip})'>{picture('sky', ox + 9, y + 1, 32, 39)}</g>")
            s.append(text(ox + 9 + 32 + 8, y + 25, "555 × 669", 14, TEXT))
        else:
            s.append(f"<rect x='{ox + 9}' y='{y + 9}' width='24' height='24' rx='6' "
                     f"fill='{SURFACE}'/>")
            s.append(f"<rect x='{ox + 15}' y='{y + 15}' width='12' height='12' rx='2' "
                     f"fill='none' stroke='{TEXT3}' stroke-width='1.3'/>")
            s.append(text(ox + 9 + 24 + 12, y + 25, "Image (555×669)", 14, TEXT3))
            s[-1] = s[-1].replace("<text ", "<text font-style='italic' ")
        s.append(text(ox - 8, y + 25, label, 12, TEXT3, "end"))
    return "".join(s)


def image_rows_svg():
    cases = [
        ("Tall 555 × 669 (Harsh's row): whole, over blur", 555, 669, "12h ago · 555 × 669", {}),
        ("16:9 screenshot 1920 × 1080: whole, over blur", 1920, 1080, "2m ago · 1920 × 1080", {}),
        ("Wide 3:1, 1500 × 500: fills the width", 1500, 500, "5m ago · 1500 × 500", {}),
        ("2.5:1, 1000 × 400: cropped to fill (12 %)", 1000, 400, "1h ago · 1000 × 400", {}),
        ("Very wide 10:1, 2000 × 200: 40 px floor", 2000, 200, "3h ago · 2000 × 200", {}),
        ("Tiny 16 × 16 icon: 2×, pixelated, surface", 16, 16, "Just now · 16 × 16",
         {"tiny_pattern": True}),
        ("Transparent logo 600 × 600: surface, no blur", 600, 600, "4m ago · 600 × 600",
         {"has_alpha": True}),
        ("Huge 8000 × 6000: from a 256 × 192 thumbnail", 8000, 6000, "1d ago · 8000 × 6000", {}),
    ]
    col_x = [40, 40 + CARD_W + 60]
    parts, y, rows = [], 120, []
    # the old row first, alone, beside its explanation
    old, old_h = old_image_card(col_x[0], y, 555, 669)
    parts.append(text(col_x[0], y - 12, "Now (fix/ux-round2): 555 × 669", 13, TEXT, weight="bold"))
    parts.append(old)
    notes = [
        "• generic icon takes 44 px",
        "• picture 80 px wide in a 230 px column",
        "• size badge sits on the column, not the picture",
        "• card 142 px high",
    ]
    for i, n in enumerate(notes):
        parts.append(text(col_x[1], y + 20 + i * 20, n, 12, TEXT3))
    y += old_h + 56
    parts.append(text(col_x[0], y - 30, "New: no icon, the frame takes the row's width "
                      f"({FRAME_W} px), height {THUMB_MIN_H} to {THUMB_MAX_H} px; size in the footer",
                      13, ACCENT, weight="bold"))
    for i in range(0, len(cases), 2):
        h_row = 0
        for j, (label, w, h, footer, kw) in enumerate(cases[i:i + 2]):
            svg, ch, geo = image_card(col_x[j], y, w, h, footer, **kw)
            parts.append(text(col_x[j], y - 10, label, 12, TEXT))
            parts.append(svg)
            rows.append((label, w, h, ch) + geo)
            h_row = max(h_row, ch)
        y += h_row + 40
    parts.append(text(col_x[0], y - 10, "Compact mode", 12, TEXT))
    parts.append(compact_cards(col_x[0] + 30, y))
    y += 110
    width = col_x[1] + CARD_W + 40
    head = (
        f"<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{y}' "
        f"viewBox='0 0 {width} {y}'>{defs()}<rect width='{width}' height='{y}' fill='{BG}'/>"
        + text(40, 44, "Win11Clip image rows: now and new (1:1, dark; light uses the same geometry)",
               18, TEXT, weight="bold")
        + text(40, 70, "Sketch for docs/design/layout-spec-2026-12.md. Card 334 px wide in the "
               "360 px popup; the \"…\" shows on hover.", 12, TEXT3)
    )
    return head + "".join(parts) + "</svg>", rows


def panel(ox, oy, h, title, rows, windows=False, cut_label=None):
    """A popup outline with its header and rows, h px high."""
    s = [f"<rect x='{ox + 0.5}' y='{oy + 0.5}' width='359' height='{h - 1}' rx='8' "
         f"fill='{BG}' stroke='#555'/>"]
    clip = f"pclip{ox}"
    s.append(f"<clipPath id='{clip}'><rect x='{ox}' y='{oy}' width='360' height='{h}' rx='8'/>"
             "</clipPath><g clip-path='url(#{clip})'>".replace("{clip}", clip))
    if windows:
        s.append(text(ox + 16, oy + 21, "Emoji and more", 12, TEXT))
        s.append(f"<line x1='{ox}' y1='{oy + 32}' x2='{ox + 360}' y2='{oy + 32}' stroke='#333' "
                 "stroke-dasharray='3 3'/>")
        for i in range(4):
            s.append(f"<rect x='{ox + 16 + i * 40}' y='{oy + 48}' width='22' height='22' rx='4' "
                     "fill='#3a3a3a'/>")
        s.append(text(ox + 16, oy + 112, "Clipboard", 14, TEXT))
        s.append(text(ox + 344, oy + 112, "Clear all", 12, TEXT, "end"))
        top, x0, cw = 136, 16, 328
    else:
        s.append(f"<rect x='{ox + 164}' y='{oy + 8}' width='32' height='4' rx='2' fill='#666'/>")
        for i in range(4):
            s.append(f"<rect x='{ox + 16 + i * 46}' y='{oy + 26}' width='40' height='28' rx='6' "
                     f"fill='{'#3a3a3a' if i == 0 else '#2a2a2a'}'/>")
        s.append(f"<line x1='{ox}' y1='{oy + 64}' x2='{ox + 360}' y2='{oy + 64}' stroke='#3a3a3a'/>")
        s.append(text(ox + 16, oy + 97, "Clipboard", 14, TEXT, weight="bold"))
        s.append(text(ox + 336, oy + 97, "Clear All", 12, TEXT, "end"))
        top, x0, cw = 128, 12, CARD_W
    y = oy + top
    for kind, rh in rows:
        s.append(f"<rect x='{ox + x0 + 0.5}' y='{y + 0.5}' width='{cw - 1}' height='{rh - 1}' rx='8' "
                 f"fill='{CARD}' stroke='{BORDER}'/>")
        if kind == "oldimg":
            s.append(f"<rect x='{ox + x0 + 13}' y='{y + 13}' width='32' height='32' rx='6' "
                     f"fill='{SURFACE}'/>")
            s.append(picture("sky", ox + x0 + 57, y + 13, 80, 96))
        elif kind == "img":
            pad = 5 if windows else 9
            fh = rh - (10 if windows else 38)
            fw = 121 if windows else FRAME_W
            s.append(picture("sky", ox + x0 + pad, y + pad, fw, fh))
        else:
            tx = ox + x0 + (12 if windows else 57)
            if not windows:
                s.append(f"<rect x='{ox + x0 + 13}' y='{y + 13}' width='32' height='32' rx='6' "
                         f"fill='{SURFACE}'/>")
            lines = 3 if rh >= 90 or windows else 1
            for li in range(1 if windows else lines):
                s.append(f"<rect x='{tx}' y='{y + 16 + li * 20}' width='{160 if li else 200}' "
                         "height='8' rx='4' fill='#8a8a8a'/>")
        y += rh + 8
    s.append("</g>")
    s.append(text(ox, oy - 28, title, 14, TEXT, weight="bold"))
    s.append(text(ox, oy - 10, cut_label, 12, TEXT3))
    # height dimension
    s.append(f"<line x1='{ox + 380}' y1='{oy}' x2='{ox + 380}' y2='{oy + h}' stroke='{ACCENT}'/>")
    s.append(f"<line x1='{ox + 374}' y1='{oy}' x2='{ox + 386}' y2='{oy}' stroke='{ACCENT}'/>")
    s.append(f"<line x1='{ox + 374}' y1='{oy + h}' x2='{ox + 386}' y2='{oy + h}' stroke='{ACCENT}'/>")
    s.append(f"<text x='{ox + 392}' y='{oy + h / 2}' {FONT} font-size='12' fill='{ACCENT}' "
             f"transform='rotate(90 {ox + 392} {oy + h / 2})' text-anchor='middle'>{h} px</text>")
    return "".join(s)


def popup_size_svg():
    oy = 130
    win_rows = [("img", 78), ("txt", 78), ("txt", 78), ("txt", 78)]
    now_rows = [("txt", 92), ("oldimg", 142), ("txt", 56), ("txt", 56), ("txt", 56)]
    new_rows = [("txt", 92), ("img", 134), ("txt", 56), ("txt", 56), ("txt", 56)]
    parts = [
        panel(40, oy, 400, "Windows 11 Win+V, 100 %", win_rows, True,
              "360 × 400 DIPs · aspect 0.90 (9:10)"),
        panel(480, oy, 480, "Win11Clip now", now_rows, False, "360 × 480 · aspect 0.75 (3:4)"),
        panel(920, oy, 400, "Win11Clip target", new_rows, False,
              "360 × 400 · aspect 0.90 (9:10)"),
    ]
    width, height = 1340, oy + 480 + 70
    for ox in (40, 480, 920):
        parts.append(f"<line x1='{ox}' y1='{oy + 480 + 20}' x2='{ox + 360}' y2='{oy + 480 + 20}' "
                     f"stroke='{ACCENT}'/>")
        parts.append(text(ox + 180, oy + 480 + 38, "360 px", 12, ACCENT, "middle"))
    return (
        f"<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}' "
        f"viewBox='0 0 {width} {height}'>{defs()}<rect width='{width}' height='{height}' "
        f"fill='#161616'/>"
        + text(40, 40, "Popup size at Harsh's scale (laptop panel 1920 × 1080, scale 1.0): 1:1",
               18, TEXT, weight="bold")
        + text(40, 62, "Windows: 32 px title row + 368 px content (Windhawk mod source, InputApp.dll"
               " defaults); cards 328 × 78, 8 apart. Win11Clip rows as built on fix/ux-round2, "
               "image row as in the spec.", 12, TEXT3)
        + "".join(parts) + "</svg>"
    )


def main():
    OUT.mkdir(exist_ok=True)
    (OUT / "layout-popup-size.svg").write_text(popup_size_svg())
    svg, rows = image_rows_svg()
    (OUT / "layout-image-rows.svg").write_text(svg)
    print("case | picture | card h | frame h | shown w × h | mode | backdrop")
    for label, w, h, ch, fh, pw, ph, mode, backdrop in rows:
        print(f"{label} | {w} × {h} | {ch} | {fh} | {pw} × {ph} | {mode} | {backdrop}")


if __name__ == "__main__":
    main()
