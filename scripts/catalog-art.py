#!/usr/bin/env python3
"""Draw the game catalogs' art (packaging/catalog/) from the project's own pieces only.

The pictures use no game or publisher artwork: a football pitch drawn here,
fire-orange and ice-blue gradients in the launcher's colours, the launcher's
icon (packaging/icon-512.png) and the Kanit font (src/assets/fonts/, SIL OFL).
Everything is computed, with a fixed random seed, so the output is the same on
every run.

Usage: python3 scripts/catalog-art.py [output folder]   (default: packaging/catalog)
Needs Pillow and NumPy.
"""

import math
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "packaging" / "icon-512.png"
FONT = ROOT / "src" / "assets" / "fonts" / "Kanit-BlackItalic.ttf"
TITLE = "Inazuma Eleven Recomp"

# The launcher's palette (src/styles/tokens.css: --bg, --orange, --red, --yellow, --cyan, --blue).
BG = (5, 11, 30)
ORANGE = (255, 122, 20)
RED = (160, 30, 40)
YELLOW = (255, 211, 77)
CYAN = (58, 208, 255)
BLUE = (42, 107, 255)

SS = 2  # supersampling for clean lines


def lerp(a, b, t):
    return a + (b - a) * t


def gradient_field(w, h, split, tilt):
    """Fire on the left, ice on the right, meeting along a tilted line.

    Returns an RGB float array (h, w, 3)."""
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    nx, ny = x / w, y / h
    # Signed distance to the seam (x = split + tilt * (ny - 0.5)), in widths.
    seam = split + tilt * (ny - 0.5)
    d = (nx - seam) * w / max(w, h)
    side = 1 / (1 + np.exp(-d * 30))  # 0 = fire, 1 = ice

    # Fire: deep red at the outer edge, orange then yellow towards the seam.
    fx = np.clip(1 - np.abs(d) * 1.9, 0, 1)[..., None]
    fire = np.array(RED) * (1 - fx) + np.array(ORANGE) * fx
    near = np.clip(1 - np.abs(d) * 5, 0, 1)[..., None] ** 2
    fire = fire * (1 - near * 0.35) + np.array(YELLOW) * near * 0.35
    # Ice: deep blue at the outer edge, cyan towards the seam.
    ice = np.array(BLUE) * (1 - fx) + np.array(CYAN) * fx
    ice = ice * (1 - near * 0.35) + np.array((200, 240, 255)) * near * 0.35

    col = fire * (1 - side[..., None]) + ice * side[..., None]
    # A dark gap where the two meet (no muddy mix), lit by the bolt drawn later.
    gap = (4 * side * (1 - side))[..., None]
    col = col * (1 - gap * 0.6) + np.array(BG) * gap * 0.6
    # Darker towards the edges and corners: a night stadium, readable under text and UI.
    vign = np.clip(1 - (np.abs(nx - 0.5) * 1.25) ** 2 - (np.abs(ny - 0.45) * 1.25) ** 2.2, 0, 1)
    strength = (0.22 + 0.62 * vign)[..., None]
    out = np.array(BG) * (1 - strength) + col * strength
    return out


def to_image(arr):
    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGB").convert("RGBA")


def draw_pitch(size, rect, width, alpha):
    """Top-down football pitch lines inside rect (x0, y0, x1, y1), landscape or portrait."""
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    x0, y0, x1, y1 = rect
    w, h = x1 - x0, y1 - y0
    c = (255, 255, 255, alpha)
    d.rectangle(rect, outline=c, width=width)
    portrait = h > w
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    short = w if portrait else h
    long_ = h if portrait else w
    r = short * 0.135
    d.ellipse((cx - r, cy - r, cx + r, cy + r), outline=c, width=width)
    dot = width * 1.6
    d.ellipse((cx - dot, cy - dot, cx + dot, cy + dot), fill=c)
    box_w, box_d = short * 0.59, long_ * 0.157
    six_w, six_d = short * 0.27, long_ * 0.052
    spot = long_ * 0.105
    arc_r = r
    if portrait:
        d.line((x0, cy, x1, cy), fill=c, width=width)
        for top in (True, False):
            ey = y0 if top else y1
            s = 1 if top else -1
            d.rectangle(_box(cx - box_w / 2, ey, cx + box_w / 2, ey + s * box_d), outline=c, width=width)
            d.rectangle(_box(cx - six_w / 2, ey, cx + six_w / 2, ey + s * six_d), outline=c, width=width)
            py = ey + s * spot
            d.ellipse((cx - dot, py - dot, cx + dot, py + dot), fill=c)
            # The arc outside the box.
            a = math.degrees(math.acos((box_d - spot) / arc_r))
            start, end = (90 - a, 90 + a) if top else (270 - a, 270 + a)
            d.arc((cx - arc_r, py - arc_r, cx + arc_r, py + arc_r), start, end, fill=c, width=width)
    else:
        d.line((cx, y0, cx, y1), fill=c, width=width)
        for left in (True, False):
            ex = x0 if left else x1
            s = 1 if left else -1
            d.rectangle(_box(ex, cy - box_w / 2, ex + s * box_d, cy + box_w / 2), outline=c, width=width)
            d.rectangle(_box(ex, cy - six_w / 2, ex + s * six_d, cy + six_w / 2), outline=c, width=width)
            px = ex + s * spot
            d.ellipse((px - dot, cy - dot, px + dot, cy + dot), fill=c)
            a = math.degrees(math.acos((box_d - spot) / arc_r))
            start, end = (-a, a) if left else (180 - a, 180 + a)
            d.arc((px - arc_r, cy - arc_r, px + arc_r, cy + arc_r), start, end, fill=c, width=width)
    return layer


def _box(ax, ay, bx, by):
    return (min(ax, bx), min(ay, by), max(ax, bx), max(ay, by))


def streaks(size, split, tilt, count, seed, scale):
    """Speed streaks and sparks: embers on the fire side, ice shards on the other."""
    w, h = size
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    rnd = random.Random(seed)
    for _ in range(count):
        y = rnd.uniform(0, h)
        seam = (split + tilt * (y / h - 0.5)) * w
        ice = rnd.random() < 0.5
        x = rnd.uniform(seam + 0.08 * w, w + 0.1 * w) if ice else rnd.uniform(-0.1 * w, seam - 0.08 * w)
        length = rnd.uniform(40, 130) * scale
        ang = math.radians(162 if ice else -18)
        col = rnd.choice([CYAN, (210, 245, 255)]) if ice else rnd.choice([YELLOW, ORANGE])
        a = rnd.randint(50, 150)
        wd = max(1, int(rnd.uniform(1.5, 4) * scale))
        x2, y2 = x + math.cos(ang) * length, y + math.sin(ang) * length
        d.line((x, y, x2, y2), fill=col + (a,), width=wd)
        rr = wd * 1.2
        d.ellipse((x - rr, y - rr, x + rr, y + rr), fill=col + (min(255, a + 60),))
    glow = layer.filter(ImageFilter.GaussianBlur(6 * scale))
    return Image.alpha_composite(glow, layer)


def _jagged(p, q, rough, depth, rnd):
    """Midpoint displacement: a lightning path from p to q."""
    if depth == 0:
        return [p, q]
    mx, my = (p[0] + q[0]) / 2, (p[1] + q[1]) / 2
    length = math.hypot(q[0] - p[0], q[1] - p[1])
    nx, ny = -(q[1] - p[1]) / length, (q[0] - p[0]) / length
    off = rnd.uniform(-1, 1) * rough * length
    m = (mx + nx * off, my + ny * off)
    return _jagged(p, m, rough, depth - 1, rnd)[:-1] + _jagged(m, q, rough, depth - 1, rnd)


def bolt(size, split, tilt, scale, seed=11):
    """A lightning seam between fire and ice: white core, warm and cold halo, small branches."""
    w, h = size
    rnd = random.Random(seed)
    top = ((split + tilt * -0.55) * w, -0.05 * h)
    bottom = ((split + tilt * 0.55) * w, 1.05 * h)
    main = _jagged(top, bottom, 0.11, 7, rnd)
    branches = []
    for _ in range(3):
        i = rnd.randrange(len(main) // 6, len(main) * 5 // 6)
        x, y = main[i]
        side = rnd.choice((-1, 1))
        end = (x + side * rnd.uniform(50, 110) * scale, y + rnd.uniform(30, 90) * scale)
        branches.append(_jagged((x, y), end, 0.3, 4, rnd))
    halo = Image.new("RGBA", size, (0, 0, 0, 0))
    hd = ImageDraw.Draw(halo)
    hd.line(main, fill=(255, 220, 150, 255), width=int(34 * scale), joint="curve")
    for br in branches:
        hd.line(br, fill=(190, 235, 255, 200), width=int(16 * scale), joint="curve")
    halo = halo.filter(ImageFilter.GaussianBlur(20 * scale))
    core = Image.new("RGBA", size, (0, 0, 0, 0))
    cd = ImageDraw.Draw(core)
    cd.line(main, fill=(255, 255, 255, 255), width=max(2, int(4 * scale)), joint="curve")
    for br in branches:
        cd.line(br, fill=(255, 255, 255, 200), width=max(1, int(2 * scale)), joint="curve")
    glow = core.filter(ImageFilter.GaussianBlur(3 * scale))
    out = Image.alpha_composite(halo, glow)
    return Image.alpha_composite(out, core)


def scene(size, pitch_rect, split=0.5, tilt=0.18, seed=1, streak_count=90):
    w, h = size
    W, H = w * SS, h * SS
    img = to_image(gradient_field(W, H, split, tilt))
    pr = tuple(v * SS for v in pitch_rect)
    pitch = draw_pitch((W, H), pr, width=max(2, int(min(w, h) / 180)) * SS, alpha=70)
    img = Image.alpha_composite(img, pitch.filter(ImageFilter.GaussianBlur(SS * 3)))
    img = Image.alpha_composite(img, pitch)
    scale = SS * min(w, h) / 620
    img = Image.alpha_composite(img, streaks((W, H), split, tilt, streak_count, seed, scale))
    img = Image.alpha_composite(img, bolt((W, H), split, tilt, scale))
    return img


def paste_icon(img, cx, cy, size, glow=True):
    icon = Image.open(ICON).convert("RGBA").resize((size * SS, size * SS), Image.LANCZOS)
    x, y = int(cx * SS - icon.width / 2), int(cy * SS - icon.height / 2)
    if glow:
        halo = Image.new("RGBA", img.size, (0, 0, 0, 0))
        r = size * SS * 0.30
        ImageDraw.Draw(halo).ellipse((cx * SS - r, cy * SS - r, cx * SS + r, cy * SS + r), fill=(5, 11, 30, 170))
        img.alpha_composite(halo.filter(ImageFilter.GaussianBlur(size * SS * 0.12)))
    img.alpha_composite(icon, (x, y))


def title(img, text, cx, cy, max_w, size, lines=None):
    """Kanit Black Italic, white, with a dark outline and a soft shadow; centered at (cx, cy)."""
    parts = lines or [text]
    fs = size * SS
    while True:
        font = ImageFont.truetype(str(FONT), fs)
        widths = [font.getbbox(p)[2] - font.getbbox(p)[0] for p in parts]
        if max(widths) <= max_w * SS or fs < 10:
            break
        fs -= 2
    asc, desc = font.getmetrics()
    line_h = int((asc + desc) * 0.92)
    total = line_h * len(parts)
    top = cy * SS - total / 2
    stroke = max(2, fs // 14)
    shadow = Image.new("RGBA", img.size, (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ld = ImageDraw.Draw(layer)
    for i, p in enumerate(parts):
        y = top + i * line_h
        sd.text((cx * SS, y + fs * 0.06), p, font=font, anchor="ma", fill=(0, 0, 0, 200),
                stroke_width=stroke * 2, stroke_fill=(0, 0, 0, 200))
        ld.text((cx * SS, y), p, font=font, anchor="ma", fill=(255, 255, 255, 255),
                stroke_width=stroke, stroke_fill=(10, 16, 40, 255))
    img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(fs * 0.12)))
    img.alpha_composite(layer)


def finish(img, size):
    return img.resize(size, Image.LANCZOS).convert("RGB")


def make_cover():
    w, h = 600, 900
    img = scene((w, h), (60, 40, 540, 860), split=0.5, tilt=0.35, seed=3, streak_count=70)
    paste_icon(img, 300, 360, 430)
    title(img, TITLE, 300, 735, 520, 84, lines=["Inazuma Eleven", "Recomp"])
    return finish(img, (w, h))


def make_header():
    w, h = 920, 430
    img = scene((w, h), (40, 30, 880, 400), split=0.5, tilt=0.30, seed=5, streak_count=80)
    paste_icon(img, 460, 172, 300)
    title(img, TITLE, 460, 362, 840, 64)
    return finish(img, (w, h))


def make_background():
    w, h = 1920, 620
    img = scene((w, h), (300, 40, 1620, 580), split=0.5, tilt=0.22, seed=7, streak_count=130)
    return finish(img, (w, h))


def make_square_icon():
    w = 512
    img = scene((w, w), (24, 24, 488, 488), split=0.5, tilt=0.35, seed=9, streak_count=30)
    paste_icon(img, 256, 256, 470)
    return finish(img, (w, w))


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "packaging" / "catalog"
    out.mkdir(parents=True, exist_ok=True)
    make_cover().save(out / "cover.png", optimize=True)
    make_header().save(out / "header.png", optimize=True)
    make_background().save(out / "background.png", optimize=True)
    if len(sys.argv) > 2 and sys.argv[2] == "--with-square-icon":
        make_square_icon().save(out / "icon-square.png", optimize=True)
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
