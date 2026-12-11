"""Makes the iPhone app icon and the in-app logo from Mixtape's real logo: the cassette with the MIXTAPE label
on the green tile (ios/tools/mixtape-logo-2048.png, the 2048 px copy the README once used; the desktop app's
app.ico is the same picture at 256 px).

The source is the rounded tile on a white page. iOS masks the icon into its own squircle, so the icon has to be
full-bleed: square, no alpha. The tile is cut out a few pixels inside its edge (no white fringe), and the white
outside its rounded corners is filled with the tile's own green (a normalized blur of the tile), which iOS's
mask cuts away anyway. The in-app logo keeps the rounded tile with transparent corners.
Run (from anywhere, Pillow only):
    python ios/tools/make_ios_icon.py
"""
import os

from PIL import Image, ImageChops, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "mixtape-logo-2048.png")
ASSETS = os.path.join(HERE, "..", "Mixtape", "Assets.xcassets")


def tile_mask(img):
    """'L' mask of the tile: everything but the white page around it. Only white that reaches the picture's edge is
    page; the cream label and the white reels inside the tile are not."""
    page = Image.new("RGB", img.size, (255, 255, 255))
    white = ImageChops.difference(img, page).convert("L").point(lambda v: 255 if v <= 24 else 0)
    w, h = white.size
    for corner in ((0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)):
        if white.getpixel(corner) == 255:
            ImageDraw.floodfill(white, corner, 128)
    return white.point(lambda v: 0 if v == 128 else 255)


def main():
    src = Image.open(SOURCE).convert("RGB")
    mask = tile_mask(src)
    left, top, right, bottom = mask.getbbox()
    # a square around the tile's middle, a little inside its outer edge (the anti-aliased rim is half white)
    inset = round((right - left) * 0.006)
    side = min(right - left, bottom - top) - 2 * inset
    cx, cy = (left + right) // 2, (top + bottom) // 2
    box = (cx - side // 2, cy - side // 2, cx - side // 2 + side, cy - side // 2 + side)
    tile = src.crop(box)
    inside = mask.crop(box).filter(ImageFilter.MinFilter(9))   # shrink past the rim

    # the tile's green where the page showed through: blur(tile * inside) / blur(inside), worked out small
    # (it is a blur anyway) and scaled back up
    small = 192
    t = tile.resize((small, small), Image.BOX)
    m = inside.resize((small, small), Image.BOX).point(lambda v: 255 if v > 250 else 0)
    weight = m.filter(ImageFilter.GaussianBlur(small * 0.06)).tobytes()
    chans = []
    for c in Image.composite(t, Image.new("RGB", t.size), m).filter(ImageFilter.GaussianBlur(small * 0.06)).split():
        cb = c.tobytes()
        chans.append(Image.frombytes("L", c.size, bytes(min(255, cb[i] * 255 // max(weight[i], 1)) for i in range(len(cb)))))
    fill = Image.merge("RGB", chans).resize(tile.size, Image.BICUBIC)
    full = Image.composite(tile, fill, inside.filter(ImageFilter.GaussianBlur(2)))

    icon = full.resize((1024, 1024), Image.LANCZOS)
    icon.save(os.path.join(ASSETS, "AppIcon.appiconset", "icon-1024.png"), optimize=True)

    # the in-app logo: the same square with the tile's rounded corners see-through (colours from the filled
    # square, so the soft edge has no white rim)
    logo = full.convert("RGBA")
    logo.putalpha(inside.filter(ImageFilter.GaussianBlur(2)))
    logo.resize((288, 288), Image.LANCZOS).save(os.path.join(ASSETS, "Logo.imageset", "logo.png"), optimize=True)
    print("icon-1024.png and logo.png written")


if __name__ == "__main__":
    main()
