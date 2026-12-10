"""Renders the iPhone app icon and the in-app logo from the desktop app's own mark (make-icon.ps1 at the
repo root: the teal-gradient tile, the dark cassette with a light label strip and a teal tick, two
reels with teal hubs and spokes over a dark tape window). Same proportions and colours, ported from
System.Drawing to Pillow.

Everything is drawn at 4096 px and scaled down with LANCZOS, so the edges come out smooth (Pillow's
own shapes are not anti-aliased).

iOS masks the icon into its own squircle, so the icon is full-bleed: square corners, no rim, no alpha.
The in-app logo keeps the rounded tile, its glossy rim and the transparent corners.
Run (from anywhere, Pillow only):
    python ios/tools/make_ios_icon.py
"""
import math
import os

from PIL import Image, ImageChops, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "Mixtape", "Assets.xcassets")

S = 4096  # the drawing size; the PC script draws at its target size S, so every measure below is a fraction of S

TILE_A = (26, 214, 188)      # gradient start (top-left)
TILE_B = (8, 94, 122)        # gradient end (bottom-right)
BODY_A = (52, 56, 66)
BODY_B = (24, 27, 33)
LABEL_A = (244, 246, 248)
LABEL_B = (214, 218, 224)
TEAL = (0, 210, 178)
TAPE_OUTER = (42, 46, 55)
TAPE_INNER = (30, 33, 41)
HOLE = (13, 14, 18)
WINDOW = (16, 18, 23)


# ---------------------------------------------------------------- helpers

def rr_mask(x, y, w, h, r):
    """An 'L' mask of a filled rounded rectangle (GDI+ RoundRect: arcs of radius r in each corner)."""
    m = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(m)
    r = max(0.0, min(r, w / 2, h / 2))
    box = [round(x), round(y), round(x + w) - 1, round(y + h) - 1]
    if r < 0.5:
        d.rectangle(box, fill=255)
    else:
        d.rounded_rectangle(box, radius=round(r), fill=255)
    return m


def rr_ring(x, y, w, h, r, pen):
    """A pen of width `pen` centred on a rounded rectangle's outline, as GDI+ DrawPath strokes it."""
    h2 = pen / 2
    outer = rr_mask(x - h2, y - h2, w + pen, h + pen, r + h2)
    inner = rr_mask(x + h2, y + h2, w - pen, h - pen, max(0.0, r - h2))
    return ImageChops.subtract(outer, inner)


def circle_mask(cx, cy, r):
    m = Image.new("L", (S, S), 0)
    ImageDraw.Draw(m).ellipse([round(cx - r), round(cy - r), round(cx + r) - 1, round(cy + r) - 1], fill=255)
    return m


def solid(color, alpha=255):
    return Image.new("RGBA", (S, S), color + (alpha,))


def linear_gradient(rect, c0, c1, angle):
    """GDI+ LinearGradientBrush(rect, c0, c1, angle), not angle-scaleable: the bands run perpendicular to
    (cos a, sin a) in y-down space, and the first/last bands touch the rectangle's opposite corners.
    Colours interpolate in plain sRGB values (GDI+'s default, gamma correction off).
    Sampled on a 256x256 grid and scaled up bilinearly, which is exact for a linear ramp."""
    x, y, w, h = rect
    a = math.radians(angle)
    dx, dy = math.cos(a), math.sin(a)
    proj = [px * dx + py * dy for px, py in ((0, 0), (w, 0), (0, h), (w, h))]
    p0, span = min(proj), max(proj) - min(proj)
    n = 256
    data = []
    for j in range(n):
        py = (j + 0.5) / n * h
        for i in range(n):
            px = (i + 0.5) / n * w
            t = ((px * dx + py * dy) - p0) / span
            data.append((round(c0[0] + (c1[0] - c0[0]) * t),
                         round(c0[1] + (c1[1] - c0[1]) * t),
                         round(c0[2] + (c1[2] - c0[2]) * t)))
    small = Image.new("RGB", (n, n))
    small.putdata(data)
    big = small.resize((max(1, round(w)), max(1, round(h))), Image.BILINEAR)
    out = Image.new("RGBA", (S, S), tuple(c0) + (255,))
    out.paste(big.convert("RGBA"), (round(x), round(y)))
    return out


def paint(canvas, fill, mask):
    """Paints `fill` (a colour or an RGBA image) through `mask` onto the RGBA canvas, alpha-composited."""
    if isinstance(fill, tuple):
        layer = solid(fill[:3], fill[3] if len(fill) > 3 else 255)
    else:
        layer = fill
    a = layer.getchannel("A")
    layer = layer.copy()
    layer.putalpha(ImageChops.multiply(a, mask))
    canvas.alpha_composite(layer)


def spoke_polygon(cx, cy, hub, sw, deg):
    """One spoke: the rectangle (-sw/2, -hub*1.02, sw, hub*1.04) about the reel centre, rotated `deg`
    clockwise (GDI+ RotateTransform in y-down space)."""
    a = math.radians(deg)
    ca, sa = math.cos(a), math.sin(a)
    pts = [(-sw / 2, -hub * 1.02), (sw / 2, -hub * 1.02), (sw / 2, hub * 0.02), (-sw / 2, hub * 0.02)]
    return [(cx + px * ca - py * sa, cy + px * sa + py * ca) for px, py in pts]


def draw_reel(canvas, cx, cy, R):
    paint(canvas, TAPE_OUTER, circle_mask(cx, cy, R))          # wound tape, outer tone
    paint(canvas, TAPE_INNER, circle_mask(cx, cy, R * 0.84))   # inner tone
    hub = R * 0.62
    paint(canvas, TEAL, circle_mask(cx, cy, hub))              # the bright teal hub
    sw = hub * 0.24
    spokes = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(spokes)
    for i in range(1, 7):
        d.polygon(spoke_polygon(cx, cy, hub, sw, 60 * i), fill=255)
    paint(canvas, HOLE, spokes)
    paint(canvas, HOLE, circle_mask(cx, cy, hub * 0.34))       # spindle hole


# ---------------------------------------------------------------- the mark

def draw_mark(rounded):
    """The whole mark at S px. rounded=False: full-bleed square tile (the iOS icon), no rim."""
    canvas = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    rad = S * 0.225

    # --- vibrant teal tile (55 degree diagonal gradient) ---
    tile = rr_mask(0, 0, S, S, rad if rounded else 0)
    paint(canvas, linear_gradient((0, 0, S, S), TILE_A, TILE_B, 55.0), tile)
    if rounded:  # glossy top-edge highlight
        paint(canvas, (255, 255, 255, 55),
              rr_ring(1.5 * S / 256, 1.5 * S / 256, S - 4 * S / 256, S - 4 * S / 256, rad - S / 256, S * 0.007))

    # --- cassette body ---
    bw, bh = S * 0.78, S * 0.50
    bx, by = (S - bw) / 2, (S - bh) / 2
    brad = S * 0.07
    paint(canvas, (0, 0, 0, 60), rr_mask(bx, by + S * 0.02, bw, bh, brad))          # drop shadow
    paint(canvas, linear_gradient((bx, by, bw, bh), BODY_A, BODY_B, 90.0), rr_mask(bx, by, bw, bh, brad))
    paint(canvas, (255, 255, 255, 40),                                                # inner glassy edge
          rr_ring(bx + S * 0.012, by + S * 0.012, bw - S * 0.024, bh - S * 0.024, brad, S * 0.006))

    # --- light label strip with a teal tick ---
    lx, lw = bx + bw * 0.12, bw * 0.76
    ly, lh = by + bh * 0.13, bh * 0.22
    paint(canvas, linear_gradient((lx, ly, lw, lh), LABEL_A, LABEL_B, 90.0), rr_mask(lx, ly, lw, lh, S * 0.03))
    paint(canvas, TEAL, rr_mask(lx + lw * 0.80, ly + lh * 0.28, lw * 0.12, lh * 0.44, S * 0.012))

    # --- recessed tape window + two reels ---
    cy = by + bh * 0.66
    R = bh * 0.20
    lcx, rcx = bx + bw * 0.33, bx + bw * 0.67
    paint(canvas, WINDOW, rr_mask(lcx, cy - R * 0.80, rcx - lcx, R * 1.60, R * 0.5))
    draw_reel(canvas, lcx, cy, R)
    draw_reel(canvas, rcx, cy, R)
    return canvas


def main():
    icon_dir = os.path.join(ASSETS, "AppIcon.appiconset")
    logo_dir = os.path.join(ASSETS, "Logo.imageset")
    os.makedirs(icon_dir, exist_ok=True)
    os.makedirs(logo_dir, exist_ok=True)

    full = draw_mark(rounded=False).convert("RGB")
    full.resize((1024, 1024), Image.LANCZOS).save(os.path.join(icon_dir, "icon-1024.png"), optimize=True)

    logo = draw_mark(rounded=True)
    # Pillow scales RGBA premultiplied, so the transparent corners do not bleed dark fringes into the edge
    logo = logo.resize((288, 288), Image.LANCZOS)
    logo.save(os.path.join(logo_dir, "logo.png"), optimize=True)
    print("wrote", os.path.abspath(os.path.join(icon_dir, "icon-1024.png")))
    print("wrote", os.path.abspath(os.path.join(logo_dir, "logo.png")))


if __name__ == "__main__":
    main()
