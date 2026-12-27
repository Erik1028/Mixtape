"""Both apps put the same pictures on folders made to look like iPods: python -I compare/pictures.py
The databases must be the same byte for byte but for the dates, and so must the pixels. Build both first (see README.md)."""
import os, re, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

here = os.path.dirname(os.path.abspath(__file__))
rust = [p for d in ("release", "quick") if os.path.exists(p := os.path.join(here, "..", "target", d, "mixtape-cli.exe"))]
rust = max(rust, key=os.path.getmtime)
cs = os.path.join(here, "bin", "pictures", "Mixtape.App.exe")
# Two numbers where the C# app knows the right ones wrongly: ours, and what it takes for the same iPod.
MODELS = {"photo": "9829", "video": "A147", "classic": "B029", "nano1": "A350", "nano3": "A980", "nano4": "B598 B261", "nano5": "C027 B598"}
SIZES = [f"{w}x{h}" for w, h in [(640, 480), (480, 640), (1000, 1000), (3000, 200), (333, 777), (321, 240), (1601, 1067), (400, 401)]]


def run(exe, root, of, *what):
    args = [exe, "pictures", root, of, *what] if exe == rust else [exe, root, of, *what]
    p = subprocess.run(args, capture_output=True, timeout=110)
    if p.returncode:
        raise Exception(f"{os.path.basename(exe)} {of} {what[0]}: {p.stderr.decode('utf-8', 'replace')[:500]}")
    return p.stdout.decode().splitlines()


def content(root, of, gone):
    """The database without its dates, and the pixels."""
    folder = os.path.join(root, *(("Photos",) if of == "photos" else ("iPod_Control", "Artwork")))
    database = os.path.join(folder, "Photo Database" if of == "photos" else "ArtworkDB")
    data = bytearray(open(database, "rb").read())
    for m in re.finditer(b"mhii", bytes(data)):
        # The dates; and a song's cover is a file at the C# app, of a size that nobody can know before.
        data[m.start() + 0x28:m.start() + (0x30 if of == "photos" else 0x34)] = bytes(8 if of == "photos" else 12)
    if gone:
        data[0x1C:0x20] = bytes(4)  # the next number: ours never gives that of a deleted picture again
    thumbs = os.path.join(folder, "Thumbs") if of == "photos" else folder
    return bytes(data), {f: open(os.path.join(thumbs, f), "rb").read() for f in sorted(os.listdir(thumbs)) if f.endswith(".ithmb")}


KINDS = {1036: (50, 41), 1015: (130, 88), 1024: (320, 240), 1009: (42, 30), 1066: (64, 64)}
KINDS |= {kind: (side, side) for kind, side in ((1017, 56), (1016, 140), (1028, 100), (1029, 200), (1031, 42), (1027, 100), (1061, 56), (1055, 128),
                                                (1068, 128), (1060, 320), (1071, 240), (1078, 80), (1073, 240))}


def differ(name, a, b):
    """How many pixels are not the same. The C# app mixes those at a picture's edge with the black around it, so they don't count."""
    wide, high = KINDS[int(name[1:name.index("_")])]
    a, b, start = memoryview(a).cast("H"), memoryview(b).cast("H"), 0

    def at_edge(i):
        x, y = i % wide, i // wide
        near = [(x + n, y) for n in range(-3, 4)] + [(x, y + n) for n in range(-3, 4)]
        return any(not (0 <= x < wide and 0 <= y < high) or a[start + y * wide + x] == 0 for x, y in near)

    def far(p, q):
        return max(abs(x - y) for x, y in ((p >> 11, q >> 11), (p >> 5 & 63, q >> 5 & 63), (p & 31, q & 31))) > 1
    bad = 0
    for start in range(0, len(a), wide * high):
        part = zip(a[start:start + wide * high], b[start:start + wide * high])
        bad += sum(far(p, q) and not at_edge(i) for i, (p, q) in enumerate(part) if p != q)
    return bad


def compare(job):
    model, of = job
    wrong = []
    with tempfile.TemporaryDirectory(prefix="mixtape-pictures-") as t:
        roots = [os.path.join(t, n) for n in ("rust", "cs")]
        for r, code in zip(roots, (MODELS[model].split() * 2)[:2]):
            os.makedirs(os.path.join(r, "iPod_Control", "Device"))
            open(os.path.join(r, "iPod_Control", "Device", "SysInfo"), "w").write(f"ModelNumStr: M{code}\n")

        gone = False

        def both(name, first, second, *what):
            a, b = first(*what), second(*what)
            if a != b:
                wrong.append(f"{name}: they say {a[:2]} and {b[:2]}")
            (d, p), (e, q) = content(roots[0], of, gone), content(roots[1], of, gone)
            if d != e:
                at = next((i for i, (x, y) in enumerate(zip(d, e)) if x != y), min(len(d), len(e)))
                wrong.append(f"{name}: {len(d)} and {len(e)} bytes, first different at {at:#x}: {d[at:at + 8].hex()} {e[at:at + 8].hex()}")
            if [(f, len(x)) for f, x in p.items()] != [(f, len(x)) for f, x in q.items()]:
                wrong.append(f"{name}: files {[(f, len(x)) for f, x in p.items()]} and {[(f, len(x)) for f, x in q.items()]}")
            else:
                bad = sum(differ(f, p[f], q[f]) for f in p)
                if bad:
                    wrong.append(f"{name}: {bad} pixels are not the same")

        def on(exe, root):
            return lambda *what: run(exe, root, of, *what)

        both("new", on(rust, roots[0]), on(cs, roots[1]), "add", *SIZES)
        both("listed", on(rust, roots[0]), on(cs, roots[1]), "list")
        # Each goes on with what the other one made.
        both("more", on(rust, roots[1]), on(cs, roots[0]), "add", "350x350", "640x481")
        if of == "photos":
            gone = True
            both("deleted", on(rust, roots[0]), on(cs, roots[1]), "delete", "64", "67", "72")
            both("after that", on(rust, roots[1]), on(cs, roots[0]), "add", "777x320")
        both("read by the other", on(cs, roots[0]), on(rust, roots[1]), "list")
    return model, of, wrong


jobs = [(m, of) for m in MODELS for of in ("photos", "songs")]
bad = 0
with ThreadPoolExecutor(6) as pool:
    for model, of, wrong in pool.map(compare, jobs):
        bad += len(wrong)
        print("FAIL" if wrong else "PASS", model, of, *wrong[:4], sep="  ")
print("RESULT:", "the same" if not bad else f"{bad} DIFFERENCES")
sys.exit(bad > 0)
