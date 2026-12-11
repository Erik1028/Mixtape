"""Makes a small, invented music library for the simulator screenshots (.github/workflows/ios.yml).

Every artist, album and song here is made up. The audio is synthesised, musically enough that the
spectrum analyser has something to show: a four-chord progression of sine/triangle partials, a bass
line, an arpeggio, a soft kick on every beat, hi-hat bursts (and a snare in the busier sections).
Each album has its own key, tempo and cover.

Writes into <out_dir>:
  - 14 songs as AAC .m4a (afconvert), tagged with mutagen: title, artist, album, album artist, year,
    genre, track n/total, disc 1/1 and a 600x600 JPEG cover drawn with Pillow (one design per album)
  - 1 song as FLAC (afconvert), tagged with Vorbis comments and a picture block
  - 1 untagged WAV named "07 - Artist - Title.wav", for the app's file-name fallback
  Two of them carry ReplayGain tags, for the app's volume levelling: "Glass Coral Avenue" as iTunes
  freeform atoms (----:com.apple.iTunes:replaygain_track_gain / _peak), the FLAC as Vorbis comments
  (REPLAYGAIN_TRACK_GAIN / _PEAK). The rest have none, so the app measures them.

With --pc <pc_dir>, also a second folder for the stand-in PC (mock_pc.py): a copy of one album that is
also in <out_dir> (so the phone shows those songs as already copied) and two albums only the PC has.

Needs: python3, Pillow, mutagen, and macOS's own afconvert (the CI runner has all four).
Usage:  python3 make_test_music.py <out_dir> [--pc <pc_dir>]
        python3 make_test_music.py <out_dir> --wav-only   (any OS: keeps the raw WAVs and the covers,
                                                           no afconvert / mutagen, to listen and look)
"""
import io
import math
import os
import random
import shutil
import subprocess
import sys
import tempfile
import time
import wave
from array import array

from PIL import Image, ImageDraw, ImageFilter, ImageFont

SR = 44100
TWO_PI = 2.0 * math.pi
MAJOR = [0, 2, 4, 5, 7, 9, 11]
MINOR = [0, 2, 3, 5, 7, 8, 10]

# ------------------------------------------------------------------ the invented library

ALBUMS = [
    {
        "artist": "Velvet Harbor", "album": "Neon Tidepools", "year": 2019, "genre": "Synthpop",
        "root": 57, "scale": MINOR, "bpm": 112, "design": "ripples",
        "tracks": [("Glass Coral Avenue", 34), ("Saltwater Arcade", 28),
                   ("Lighthouse on Low Battery", 41), ("Tidepool Telephone", 24)],
    },
    {
        "artist": "Velvet Harbor", "album": "Paper Lanterns", "year": 2021, "genre": "Dream Pop",
        "root": 62, "scale": MAJOR, "bpm": 88, "design": "lanterns",
        "tracks": [("Lantern Weather", 38), ("Folded Paper Moon", 30), ("Kites Over the Rail Yard", 26)],
    },
    {
        "artist": "Copperline Radio", "album": "Midnight Switchboard", "year": 2017, "genre": "Electronic",
        "root": 52, "scale": MINOR, "bpm": 124, "design": "grid",
        "tracks": [("Operator, Hold the Night", 32), ("Copper Wire Lullaby", 27),
                   ("Night Shift Frequencies", 44), ("Dial Tone Disco", 22)],
    },
    {
        "artist": "The Lumen Orchard", "album": "Static Bloom", "year": 2023, "genre": "Indie",
        "root": 55, "scale": MAJOR, "bpm": 100, "design": "bloom",
        # the last one is written as FLAC
        "tracks": [("Greenhouse Static", 29), ("Pollen Count Rising", 36), ("Sunday Seed Catalogue", 25),
                   ("Orchard Night Bus", 31)],
        "flac_last": True,
    },
]

# only on the stand-in PC (--pc): the phone shows these as "not on this iPhone yet"
PC_ONLY_ALBUMS = [
    {
        "artist": "Copperline Radio", "album": "Long Distance Calls", "year": 2024, "genre": "Electronic",
        "root": 50, "scale": MINOR, "bpm": 118, "design": "grid",
        "tracks": [("Collect Call from Orbit", 26), ("Static on Line Two", 24), ("Area Code Aurora", 28),
                   ("Hang Up Slowly", 22)],
    },
    {
        "artist": "Pocket Satellites", "album": "Window Seats", "year": 2022, "genre": "Indie Pop",
        "root": 60, "scale": MAJOR, "bpm": 96, "design": "lanterns",
        "tracks": [("Boarding Group Nine", 25), ("Tray Tables Up", 21), ("Contrail Postcard", 27)],
    },
]
# the phone's album the PC also has (copied over as it is)
PC_SHARED_ALBUM = "Neon Tidepools"

# ReplayGain tags, by song title: (track gain, track peak)
REPLAYGAIN = {
    "Glass Coral Avenue": ("-6.54 dB", "0.988586"),
    "Orchard Night Bus": ("-3.10 dB", "0.912201"),
}

# no tags at all: the app has to read artist and title from the file name
UNTAGGED = {"file": "07 - Pocket Satellites - Window Seat Sunrise.wav", "root": 60, "scale": MAJOR,
            "bpm": 96, "seconds": 23, "seed": 707}

# chord progressions as scale degrees (0 = the tonic chord)
PROGRESSIONS = {
    "major": [[0, 4, 5, 3], [0, 5, 3, 4], [3, 0, 4, 5], [0, 3, 5, 4]],
    "minor": [[0, 5, 2, 6], [0, 3, 6, 2], [0, 6, 5, 6], [5, 6, 0, 0]],
}
# 8 eighth notes per bar: 0 root, 1 fifth, 2 octave, None rest
BASS_PATTERNS = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [0, None, 0, 0, None, 0, 1, 0],
    [0, None, None, 0, 2, None, 1, None],
    [0, 2, 0, 1, 0, 2, 0, 1],
]
# 16 sixteenth notes per bar: index into (chord tones..., root an octave up), None rest
ARP_PATTERNS = [
    [0, 1, 2, 3, 2, 1, 0, 1, 0, 1, 2, 3, 2, 1, 0, 1],
    [0, None, 2, None, 1, None, 3, None, 0, None, 2, None, 3, 2, 1, None],
    [3, 2, 1, 0, 1, 2, 3, 2, 3, None, 2, None, 1, None, 0, None],
    [0, 0, 2, None, 1, 1, 3, None, 2, 2, 0, None, 3, None, 1, None],
]

PAD_PARTIALS = ((1, 1.0), (2, 0.30), (3, 0.12))
BASS_PARTIALS = ((1, 1.0), (2, 0.25), (3, -1 / 9), (5, 1 / 25), (7, -1 / 49))   # triangle + a 2nd
ARP_PARTIALS = ((1, 1.0), (2, 0.18), (4, 0.08))

# peak levels (16-bit). Real mixes peak around 28000; the mix clamps anyway, in case they all line up.
PAD_AMP = 3600      # x3 notes
BASS_AMP = 5900
KICK_AMP = 11900
SNARE_AMP = 4500
HAT_AMP = 2500
ARP_AMP = 4500


# ------------------------------------------------------------------ oscillators

_blocks = {}


def midi_hz(m):
    return 440.0 * 2.0 ** ((m - 69) / 12.0)


def period_block(freq, partials):
    """About 2048 samples holding a whole number of periods (so it loops seamlessly; the pitch is off by
    well under a cent), normalised to a peak of 1.0. Floats."""
    key = (round(freq, 4), partials)
    blk = _blocks.get(key)
    if blk is None:
        m = max(1, round(2048 * freq / SR))
        n = max(2, round(m * SR / freq))
        w = TWO_PI * m / n
        vals = [sum(a * math.sin(k * w * i) for k, a in partials) for i in range(n)]
        peak = max(abs(v) for v in vals) or 1.0
        blk = [v / peak for v in vals]
        _blocks[key] = blk
    return blk


def tone(freq, partials, n):
    """n samples of a steady tone (floats, -1..1): the block repeated, at C speed."""
    blk = period_block(freq, partials)
    return (blk * (n // len(blk) + 1))[:n]


def zeros(n):
    return array("h", bytes(2 * n))


def plucked(freq, partials, amp, n, decay):
    """One enveloped note of n samples as 16-bit ints: a quick attack, an exponential decay, and a short
    release at the end so a note cut by the next one does not click."""
    src = tone(freq, partials, n)
    att = 0.004 * SR
    rel = 0.008 * SR
    k = -1.0 / (decay * SR)
    return array("h", [int(amp * v * min(1.0, i / att, (n - i) / rel) * math.exp(k * i))
                       for i, v in enumerate(src)])


def kick(n):
    """A soft, pitch-dropping thump at the start of an n-sample beat."""
    out = zeros(n)
    phase = 0.0
    for i in range(min(n, int(0.30 * SR))):
        t = i / SR
        phase += TWO_PI * (44.0 + 76.0 * math.exp(-t / 0.035)) / SR
        out[i] = int(KICK_AMP * math.exp(-t / 0.08) * min(1.0, i / 40.0) * math.sin(phase))
    return out


def snare(n, rng):
    out = zeros(n)
    prev = 0.0
    phase = 0.0
    for i in range(min(n, int(0.20 * SR))):
        t = i / SR
        x = rng.uniform(-1.0, 1.0)
        body = 0.5 * (x + prev)          # a little low-passed noise ...
        prev = x
        phase += TWO_PI * 190.0 / SR     # ... over a short tone
        v = 0.75 * body * math.exp(-t / 0.07) + 0.45 * math.sin(phase) * math.exp(-t / 0.05)
        out[i] = int(SNARE_AMP * v * min(1.0, i / 20.0))
    return out


def hat(n, at, gain, rng):
    """A short high-passed noise burst starting `at` samples into an n-sample segment."""
    out = zeros(n)
    prev = 0.0
    for i in range(min(n - at, int(0.06 * SR))):
        x = rng.uniform(-1.0, 1.0)
        y = x - prev                     # first difference: keeps the highs
        prev = x
        out[at + i] = int(HAT_AMP * gain * 0.5 * y * math.exp(-i / (0.022 * SR)))
    return out


def add16(a, b):
    return array("h", [max(-32767, min(32767, x + y)) for x, y in zip(a, b)])


def scaled(a, g):
    return array("h", [int(x * g) for x in a])


# ------------------------------------------------------------------ one song

def chord_tones(root, scale, degree):
    """The triad on a scale degree, as MIDI notes near the key's root."""
    notes = []
    for step in (0, 2, 4):
        idx = degree + step
        notes.append(root + scale[idx % 7] + 12 * (idx // 7))
    return notes


def synth_song(root, scale, bpm, seconds, seed, variant):
    """Returns (left, right) 16-bit arrays."""
    rng = random.Random(seed)
    spb = 4 * max(1, round(SR * 60.0 / bpm / 4))         # samples per beat, divisible by 4
    bar = 4 * spb
    e8, e16 = spb // 2, spb // 4
    mode = "major" if scale is MAJOR else "minor"
    prog = PROGRESSIONS[mode][variant % 4]
    bass_pat = BASS_PATTERNS[variant % 4]
    arp_a = ARP_PATTERNS[variant % 4]
    arp_b = ARP_PATTERNS[(variant + 1) % 4]
    bars = max(6, round(seconds / (bar / SR)))

    # drums: one beat (or two) of each kind, then whole bars by concatenation
    k = kick(spb)
    beat_kick = k
    beat_kick_snare = add16(k, snare(spb, rng))
    hat_off = hat(spb, spb // 2, 1.0, rng)                                   # on the off-beat
    hat_16 = add16(add16(hat(spb, 0, 0.35, rng), hat(spb, e16, 0.45, rng)),
                   add16(hat(spb, 2 * e16, 1.0, rng), hat(spb, 3 * e16, 0.45, rng)))
    drums_a = beat_kick * 4
    drums_b = beat_kick + beat_kick_snare + beat_kick + beat_kick_snare
    hats_a_l, hats_a_r = scaled(hat_off, 0.6) * 4, hat_off * 4
    hats_b_l, hats_b_r = scaled(hat_16, 0.6) * 4, hat_16 * 4
    silent = zeros(bar)

    # the pad's bar envelope: fades in over 50 ms and out over the last 120 ms (no clicks at chord changes)
    att, rel = int(0.05 * SR), int(0.12 * SR)
    env = [min(1.0, i / att, (bar - i) / rel) for i in range(bar)]

    notes = {}

    def note(midi, partials, amp, n, decay):
        key = (midi, partials, amp, n, decay)
        if key not in notes:
            notes[key] = plucked(midi_hz(midi), partials, amp, n, decay)
        return notes[key]

    def bass_bar(tones):
        out = array("h")
        pick = (tones[0] - 24, tones[2] - 24, tones[0] - 12)
        for step in bass_pat:
            out += zeros(e8) if step is None else note(pick[step], BASS_PARTIALS, BASS_AMP, e8, 0.16)
        return out

    def arp_bar(tones, pattern, up):
        pool = [t + up for t in tones] + [tones[0] + 12 + up]
        out = array("h")
        for step in pattern:
            out += zeros(e16) if step is None else note(pool[step], ARP_PARTIALS, ARP_AMP, e16, 0.11)
        return out

    cache = {}

    def render_bar(ci, kind):
        key = (ci, kind)
        if key in cache:
            return cache[key]
        tones = chord_tones(root, scale, prog[ci])
        p0, p1, p2 = (tone(midi_hz(t), PAD_PARTIALS, bar) for t in tones)
        pad = [int(PAD_AMP * (a + b + c) * e) for a, b, c, e in zip(p0, p1, p2, env)]
        if kind == "intro":
            bass, drums, hl, hr = silent, silent, hats_a_l, hats_a_r
            arp = arp_bar(tones, arp_a, 12)
            al, ar = scaled(arp, 0.5), scaled(arp, 0.35)
        elif kind == "a":
            bass, drums, hl, hr = bass_bar(tones), drums_a, hats_a_l, hats_a_r
            arp = arp_bar(tones, arp_a, 12)
            al, ar = arp, scaled(arp, 0.55)
        elif kind == "b":
            bass, drums, hl, hr = bass_bar(tones), drums_b, hats_b_l, hats_b_r
            arp = arp_bar(tones, arp_b, 24)
            al, ar = scaled(arp, 0.55), arp
        else:  # outro: the pad alone
            bass, drums, hl, hr, al, ar = silent, silent, silent, silent, silent, silent
        left = array("h", [max(-32767, min(32767, a + b + c + d + e)) for a, b, c, d, e in zip(pad, bass, drums, hl, al)])
        right = array("h", [max(-32767, min(32767, a + b + c + d + e)) for a, b, c, d, e in zip(pad, bass, drums, hr, ar)])
        cache[key] = (left, right)
        return cache[key]

    left, right = array("h"), array("h")
    for b in range(bars):
        if b == bars - 1:
            ci, kind = 0, "outro"                      # end on the tonic
        elif b < 2:
            ci, kind = b % 4, "intro"
        else:
            ci, kind = b % 4, ("a" if ((b - 2) // 4) % 2 == 0 else "b")
        lb, rb = render_bar(ci, kind)
        left += lb
        right += rb

    # fade in over 0.4 s, out over the last bar
    n = len(left)
    fin = int(0.4 * SR)
    for i in range(min(fin, n)):
        g = i / fin
        left[i] = int(left[i] * g)
        right[i] = int(right[i] * g)
    for i in range(max(0, n - bar), n):
        g = (n - i) / bar
        left[i] = int(left[i] * g)
        right[i] = int(right[i] * g)
    return left, right


def write_wav(path, left, right):
    frames = array("h", bytes(4 * len(left)))
    frames[0::2] = left
    frames[1::2] = right
    if sys.byteorder == "big":
        frames.byteswap()
    with wave.open(path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(frames.tobytes())
    return len(left) / SR


# ------------------------------------------------------------------ covers

def font(size):
    try:
        return ImageFont.load_default(size=size)       # Pillow >= 10.1: a scalable built-in font
    except TypeError:
        return ImageFont.load_default()


def gradient(size, c0, c1, angle):
    """A linear two-colour gradient across the image at `angle` degrees (0 = left to right, 90 = down)."""
    n = 64
    a = math.radians(angle)
    dx, dy = math.cos(a), math.sin(a)
    proj = [x * dx + y * dy for x, y in ((0, 0), (1, 0), (0, 1), (1, 1))]
    p0, span = min(proj), (max(proj) - min(proj)) or 1.0
    small = Image.new("RGB", (n, n))
    px = []
    for j in range(n):
        for i in range(n):
            t = (((i + 0.5) / n) * dx + ((j + 0.5) / n) * dy - p0) / span
            px.append(tuple(round(c0[k] + (c1[k] - c0[k]) * t) for k in range(3)))
    small.putdata(px)
    return small.resize((size, size), Image.BILINEAR)


def overlay(img, draw_fn, blur=0):
    """Draws on a transparent layer (optionally blurred, for glows) and composites it onto img."""
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    draw_fn(ImageDraw.Draw(layer))
    if blur:
        layer = layer.filter(ImageFilter.GaussianBlur(blur))
    return Image.alpha_composite(img, layer)


def wrap_title(draw, text, max_w, size):
    words = text.split()
    while size > 18:
        f = font(size)
        lines, cur = [], ""
        for w in words:
            trial = (cur + " " + w).strip()
            if draw.textlength(trial, font=f) <= max_w or not cur:
                cur = trial
            else:
                lines.append(cur)
                cur = w
        lines.append(cur)
        if len(lines) <= 2 and all(draw.textlength(l, font=f) <= max_w for l in lines):
            return f, lines
        size -= 4
    return font(size), [text]


def draw_title(img, title, artist, color, shadow, align="left", top=None, bottom=None, max_size=92):
    """The album title in big letters (two lines at most) with the artist under it, placed by its top
    edge or by its bottom edge."""
    d = ImageDraw.Draw(img)
    f, lines = wrap_title(d, title.upper(), 520, max_size)
    line_h = int(f.size * 1.05) if hasattr(f, "size") else 14
    block = len(lines) * line_h + 14 + 36
    y = top if top is not None else bottom - block
    for i, line in enumerate(lines):
        w = d.textlength(line, font=f)
        x = 40 if align == "left" else int((600 - w) / 2)
        d.text((x, y + i * line_h), line, font=f, fill=color, stroke_width=3, stroke_fill=shadow)
    small = font(30)
    w = d.textlength(artist, font=small)
    x = 42 if align == "left" else int((600 - w) / 2)
    d.text((x, y + len(lines) * line_h + 14), artist, font=small, fill=color, stroke_width=2, stroke_fill=shadow)


def cover_ripples(album):
    img = gradient(600, (58, 12, 110), (0, 196, 214), 50).convert("RGBA")

    def rings(d):
        cx, cy = 410, 230
        for i, r in enumerate(range(30, 520, 34)):
            col = (255, 90, 200, 150) if i % 2 else (180, 255, 250, 110)
            d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=col, width=6 if i % 3 == 0 else 3)
    img = overlay(img, rings, blur=1)
    img = overlay(img, lambda d: d.ellipse([360, 180, 460, 280], fill=(255, 120, 220, 230)), blur=14)
    img = overlay(img, lambda d: d.ellipse([385, 205, 435, 255], fill=(255, 240, 250, 255)))
    img = img.convert("RGB")
    draw_title(img, album["album"], album["artist"], (255, 255, 255), (40, 0, 70), bottom=570)
    return img


def cover_lanterns(album):
    img = gradient(600, (14, 20, 64), (244, 128, 62), 90).convert("RGBA")
    rng = random.Random(42)
    spots = [(rng.randint(40, 560), rng.randint(40, 330), rng.randint(22, 56)) for _ in range(9)]

    def glow(d):
        for x, y, r in spots:
            d.ellipse([x - r * 1.8, y - r * 1.8, x + r * 1.8, y + r * 1.8], fill=(255, 170, 60, 120))
    img = overlay(img, glow, blur=22)

    def lanterns(d):
        for x, y, r in spots:
            d.line([(x, 0), (x, y - r)], fill=(255, 220, 160, 90), width=2)
            d.rounded_rectangle([x - r * 0.8, y - r, x + r * 0.8, y + r], radius=int(r * 0.5),
                                fill=(255, 196, 90, 255), outline=(200, 90, 40, 255), width=3)
            d.line([(x - r * 0.8, y), (x + r * 0.8, y)], fill=(220, 120, 50, 200), width=2)
    img = overlay(img, lanterns).convert("RGB")
    draw_title(img, album["album"], album["artist"], (255, 248, 235), (60, 20, 30), align="center", bottom=572)
    return img


def cover_grid(album):
    img = Image.new("RGBA", (600, 600), (12, 8, 26, 255))
    horizon = 380
    sun = gradient(220, (255, 226, 90), (255, 60, 150), 90).convert("RGBA")
    mask = Image.new("L", (220, 220), 0)
    md = ImageDraw.Draw(mask)
    md.ellipse([0, 0, 219, 219], fill=255)
    for i, yy in enumerate(range(120, 220, 20)):          # the retro sun's slits
        md.rectangle([0, yy, 220, yy + 4 + i * 2], fill=0)
    sun.putalpha(mask)
    img = overlay(img, lambda d: d.ellipse([170, 200, 430, 460], fill=(255, 80, 160, 90)), blur=30)
    img.alpha_composite(sun, (190, horizon - 160))

    def floor(d):
        d.rectangle([0, horizon, 600, 600], fill=(20, 6, 40, 255))
        for i in range(-12, 13):                           # lines to the vanishing point
            d.line([(300, horizon), (300 + i * 70, 600)], fill=(0, 240, 255, 200), width=2)
        y, step = horizon, 6.0
        while y < 600:                                      # horizontals, closer together near the horizon
            d.line([(0, int(y)), (600, int(y))], fill=(255, 40, 200, 200), width=2)
            step *= 1.35
            y += step
    img = overlay(img, floor).convert("RGB")
    draw_title(img, album["album"], album["artist"], (240, 250, 255), (90, 0, 90), align="center", top=26,
               max_size=78)
    return img


def cover_bloom(album):
    img = gradient(600, (190, 240, 214), (255, 236, 196), 120).convert("RGBA")

    def petals(d):
        cx, cy = 390, 190
        for i in range(10):
            a = TWO_PI * i / 10
            px, py = cx + math.cos(a) * 80, cy + math.sin(a) * 80
            d.ellipse([px - 60, py - 60, px + 60, py + 60], fill=(255, 112, 112, 150) if i % 2 else (255, 168, 92, 150))
        d.ellipse([cx - 52, cy - 52, cx + 52, cy + 52], fill=(255, 214, 64, 255))
        d.ellipse([cx - 25, cy - 25, cx + 25, cy + 25], fill=(200, 120, 30, 255))
    img = overlay(img, petals)
    rng = random.Random(7)

    def grain(d):                                          # the "static"
        for _ in range(5000):
            x, y = rng.randrange(600), rng.randrange(600)
            v = rng.randrange(40, 255)
            d.point((x, y), fill=(v, v, v, 90))
    img = overlay(img, grain).convert("RGB")
    draw_title(img, album["album"], album["artist"], (40, 60, 50), (255, 255, 255), bottom=575)
    return img


DESIGNS = {"ripples": cover_ripples, "lanterns": cover_lanterns, "grid": cover_grid, "bloom": cover_bloom}


def cover_jpeg(album):
    img = DESIGNS[album["design"]](album)
    buf = io.BytesIO()
    img.save(buf, "JPEG", quality=88)
    return img, buf.getvalue()


# ------------------------------------------------------------------ encode + tag

def afconvert(args):
    r = subprocess.run(["afconvert"] + args, capture_output=True, text=True)
    return r.returncode == 0, (r.stderr or r.stdout).strip()


def tag_mp4(path, album, title, n, total, art):
    from mutagen.mp4 import MP4, MP4Cover, MP4FreeForm, AtomDataType
    audio = MP4(path)
    if audio.tags is None:
        audio.add_tags()
    t = audio.tags
    t["\xa9nam"] = [title]
    t["\xa9ART"] = [album["artist"]]
    t["\xa9alb"] = [album["album"]]
    t["aART"] = [album["artist"]]
    t["\xa9day"] = [str(album["year"])]
    t["\xa9gen"] = [album["genre"]]
    t["trkn"] = [(n, total)]
    t["disk"] = [(1, 1)]
    t["covr"] = [MP4Cover(art, imageformat=MP4Cover.FORMAT_JPEG)]
    if title in REPLAYGAIN:
        gain, peak = REPLAYGAIN[title]
        # where iTunes-style taggers (foobar2000, Mp3tag) keep ReplayGain in an MP4
        t["----:com.apple.iTunes:replaygain_track_gain"] = [MP4FreeForm(gain.encode(), dataformat=AtomDataType.UTF8)]
        t["----:com.apple.iTunes:replaygain_track_peak"] = [MP4FreeForm(peak.encode(), dataformat=AtomDataType.UTF8)]
    audio.save()


def tag_flac(path, album, title, n, total, art):
    from mutagen.flac import FLAC, Picture
    audio = FLAC(path)
    audio["title"] = title
    audio["artist"] = album["artist"]
    audio["albumartist"] = album["artist"]
    audio["album"] = album["album"]
    audio["date"] = str(album["year"])
    audio["genre"] = album["genre"]
    audio["tracknumber"] = str(n)
    audio["tracktotal"] = str(total)
    audio["discnumber"] = "1"
    if title in REPLAYGAIN:
        gain, peak = REPLAYGAIN[title]
        audio["REPLAYGAIN_TRACK_GAIN"] = gain
        audio["REPLAYGAIN_TRACK_PEAK"] = peak
    pic = Picture()
    pic.type = 3                       # front cover
    pic.mime = "image/jpeg"
    pic.desc = "Cover"
    pic.width, pic.height, pic.depth = 600, 600, 24
    pic.data = art
    audio.clear_pictures()
    audio.add_picture(pic)
    audio.save()


def safe(name):
    return "".join("_" if ch in '/\\:*?"<>|' else ch for ch in name)


def make_pc_folder(pc_dir, out_dir, work):
    """The stand-in PC's music: the shared album copied from out_dir, and the PC-only albums made here."""
    os.makedirs(pc_dir, exist_ok=True)
    made = 0
    prefix = None
    for album in ALBUMS:
        if album["album"] == PC_SHARED_ALBUM:
            prefix = safe("%s - %s - " % (album["artist"], album["album"]))
    for name in sorted(os.listdir(out_dir)):
        if prefix and name.startswith(prefix):
            shutil.copy2(os.path.join(out_dir, name), os.path.join(pc_dir, name))
            made += 1
    for ai, album in enumerate(PC_ONLY_ALBUMS):
        _img, art = cover_jpeg(album)
        total = len(album["tracks"])
        for ti, (title, seconds) in enumerate(album["tracks"]):
            n = ti + 1
            bpm = album["bpm"] + (0, 4, -3, 6)[ti % 4]
            left, right = synth_song(album["root"], album["scale"], bpm, seconds, 5000 + 1000 * ai + n, ai + ti + 1)
            base = safe("%s - %s - %02d %s" % (album["artist"], album["album"], n, title))
            wav = os.path.join(work, base + ".wav")
            write_wav(wav, left, right)
            dst = os.path.join(pc_dir, base + ".m4a")
            ok, msg = afconvert(["-f", "m4af", "-d", "aac", "-b", "192000", wav, dst])
            if not ok:
                sys.exit("afconvert failed on %s: %s" % (base, msg))
            tag_mp4(dst, album, title, n, total, art)
            os.remove(wav)
            made += 1
    print("stand-in PC: %d songs (%s shared with the phone, %d albums only on the PC) -> %s"
          % (made, PC_SHARED_ALBUM, len(PC_ONLY_ALBUMS), pc_dir))


def main():
    argv = sys.argv[1:]
    pc_dir = None
    if "--pc" in argv:
        i = argv.index("--pc")
        if i + 1 >= len(argv):
            sys.exit(__doc__)
        pc_dir = os.path.abspath(argv[i + 1])
        del argv[i:i + 2]
    args = [a for a in argv if not a.startswith("--")]
    wav_only = "--wav-only" in argv
    if len(args) != 1 or (wav_only and pc_dir):
        sys.exit(__doc__)
    out_dir = os.path.abspath(args[0])
    if not wav_only and shutil.which("afconvert") is None:
        sys.exit("afconvert not found: this runs on macOS (or pass --wav-only)")
    os.makedirs(out_dir, exist_ok=True)
    work = tempfile.mkdtemp(prefix="mixtape-music-")
    started = time.time()
    made = []   # (file, kind, artist, album, title, seconds)

    try:
        for ai, album in enumerate(ALBUMS):
            img, art = cover_jpeg(album)
            if wav_only:
                img.save(os.path.join(out_dir, safe(album["album"]) + ".jpg"), quality=88)
            total = len(album["tracks"])
            for ti, (title, seconds) in enumerate(album["tracks"]):
                n = ti + 1
                as_flac = album.get("flac_last") and n == total
                bpm = album["bpm"] + (0, 4, -3, 6)[ti % 4]
                left, right = synth_song(album["root"], album["scale"], bpm, seconds, 1000 * ai + n, ai + ti)
                base = safe("%s - %s - %02d %s" % (album["artist"], album["album"], n, title))
                wav = os.path.join(out_dir if wav_only else work, base + ".wav")
                length = write_wav(wav, left, right)
                if wav_only:
                    made.append((os.path.basename(wav), "WAV", album["artist"], album["album"], title, length))
                    continue
                if as_flac:
                    dst = os.path.join(out_dir, base + ".flac")
                    ok, msg = afconvert(["-f", "flac", "-d", "flac", wav, dst])
                    if ok:
                        tag_flac(dst, album, title, n, total, art)
                        made.append((os.path.basename(dst), "FLAC", album["artist"], album["album"], title, length))
                        continue
                    print("afconvert could not write FLAC (%s); this one becomes Apple Lossless .m4a" % msg)
                    dst = os.path.join(out_dir, base + ".m4a")
                    ok, msg = afconvert(["-f", "m4af", "-d", "alac", wav, dst])
                    kind = "ALAC"
                else:
                    dst = os.path.join(out_dir, base + ".m4a")
                    ok, msg = afconvert(["-f", "m4af", "-d", "aac", "-b", "192000", wav, dst])
                    kind = "AAC"
                if not ok:
                    sys.exit("afconvert failed on %s: %s" % (base, msg))
                tag_mp4(dst, album, title, n, total, art)
                made.append((os.path.basename(dst), kind, album["artist"], album["album"], title, length))
                os.remove(wav)

        u = UNTAGGED
        left, right = synth_song(u["root"], u["scale"], u["bpm"], u["seconds"], u["seed"], 2)
        length = write_wav(os.path.join(out_dir, u["file"]), left, right)
        made.append((u["file"], "WAV, no tags", "", "", "", length))

        if pc_dir:
            make_pc_folder(pc_dir, out_dir, work)
    finally:
        shutil.rmtree(work, ignore_errors=True)

    print("%-76s %-12s %6s %8s" % ("file", "format", "length", "size"))
    total_size = 0
    for name, kind, _artist, _album, _title, length in made:
        size = os.path.getsize(os.path.join(out_dir, name))
        total_size += size
        print("%-76s %-12s %5.1fs %7.0fK" % (name[:76], kind, length, size / 1024))
    albums = len({(m[2], m[3]) for m in made if m[3]})
    artists = len({m[2] for m in made if m[2]})
    print("%d songs (%d albums, %d artists + one untagged), %.1f MB, %.0f s of music, made in %.1f s -> %s"
          % (len(made), albums, artists, total_size / 1048576, sum(m[5] for m in made), time.time() - started, out_dir))


if __name__ == "__main__":
    main()
