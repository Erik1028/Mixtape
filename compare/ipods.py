"""Both apps on many different folders that look like iPods: python -I compare/ipods.py <iTunesDB> [how many]
Everything is made in a temporary folder; build both first (see README.md)."""
import os, plistlib, random, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

here = os.path.dirname(os.path.abspath(__file__))
rust = os.path.join(here, "..", "target", os.environ.get("PROFILE", "release"), "mixtape-cli.exe")
cs = os.path.join(here, "bin", "Release", "net8.0", "Mixtape.App.exe")
db, count = open(sys.argv[1], "rb").read(), int(sys.argv[2]) if len(sys.argv) > 2 else 600
top = tempfile.mkdtemp(prefix="mixtape-ipods-")
dice = random.Random(1)
# Only those that the C# app knows rightly: it takes 8541, 9282, B147, B261, B598 and B654 for others, and lacks many.
CODES = "9160 9434 9800 9807 9830 A002 A147 A448 A450 A350 A005 A477 A489 A980 B029 B145 B562 C293 C297 Z999 1234".split()
KINDS = [1087, 1056, 1073, 1083, 1084, 1036, 1028, 1067, 1060, 1061, 1009, 1013, 1016, 1017, 1032, 1023, 1031, 1027, 1029, 1055, 1]
GUIDS = ["000A270013579BDF", "0x000a270012345678", "000A2700", "not a guid at all", "", " 0X000A270000FF0011 "]
GOOD = "000A270013579BDF"


def put(root, name, data):
    path = os.path.join(root, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "wb").write(data)


def damage(b):
    b = bytearray(b)
    for _ in range(dice.randrange(1, 5)):
        if b:
            b[dice.randrange(len(b))] = dice.randrange(256)
    return bytes(b if dice.random() < 0.6 else b[: dice.randrange(len(b) + 1)])


def signed_db(guid):
    # A database signed by the C# app itself is one of the `sign` cases of run.py; here the signature is any.
    b = bytearray(db)
    scheme = dice.choice([0, 0, 1, 1, 2, 3, 9])
    b[0x30:0x32] = scheme.to_bytes(2, "little")
    if scheme == 1 and dice.random() < 0.7:
        b[0x58:0x6C] = bytes(dice.randrange(256) for _ in range(20))
    return bytes(b)


systems, damaged = {}, set()
for i in range(count):
    name = f"ipod{i:04}"
    root = os.path.join(top, name)
    os.makedirs(root)
    if dice.random() < 0.03:
        continue
    os.makedirs(os.path.join(root, "iPod_Control", "iTunes"))
    if dice.random() < 0.6:
        lines = []
        if dice.random() < 0.7:
            code = dice.choice(CODES)
            lines.append("ModelNumStr: " + dice.choice(["M", "x", "xM", "P", "", "m"]) + code + (dice.choice(["", "LL/A", "ZD/A"]) if code[0].isdigit() else ""))
        if dice.random() < 0.5: lines.append("FirewireGuid: " + dice.choice(GUIDS))
        if dice.random() < 0.5: lines.append(dice.choice(["pszSerialNumber: XX0000XXX00", "PSZSERIALNUMBER:  5U7:1 "]))
        if dice.random() < 0.3: lines += ["", ": nothing", "no colon", "BoardHwName: iPod Q22"]
        dice.shuffle(lines)
        put(root, "iPod_Control/Device/SysInfo", (dice.choice(["", "\ufeff"]) + dice.choice(["\n", "\r\n"]).join(lines)).encode())
    if dice.random() < 0.55:
        d = {"Árvíz & <co>": "x > y", "Formats": [{"FamilyID": 99, "a": [1, {"DBVersion": 4}]}, []], "Nested": {"DBVersion": 5, "FireWireGUID": "FFFFFFFFFFFFFFFF"}, "On": True, "Off": False, "Raw": b"\1\2", "Half": 0.5, "Empty": {}}
        if dice.random() < 0.8: d["FamilyID"] = dice.choice([1, 3, 3, 4, 5, 6, 7, 8, 9, 11, 11, 11, 12, 15, 16, 17, 18, 128, 130, 132, 133, 10001, -5])
        if dice.random() < 0.6: d["UpdaterFamilyID"] = dice.choice([6, 7, 24, 38, 300])
        if dice.random() < 0.5: d["DBVersion"] = dice.choice([0, 1, 2, 3, 3, 4, 5, 6])
        if dice.random() < 0.7: d["FireWireGUID"] = dice.choice(GUIDS)
        if dice.random() < 0.7: d["SerialNumber"] = dice.choice(["8K7340ABCDE", "a & b", "Ő1"])
        keys = list(d); dice.shuffle(keys)
        data = plistlib.dumps({k: d[k] for k in keys}, fmt=dice.choice([plistlib.FMT_XML, plistlib.FMT_BINARY]), sort_keys=False)
        if dice.random() < 0.15:
            data = damage(data); damaged.add(name)
        put(root, "iPod_Control/Device/SysInfoExtended", data)
    if dice.random() < 0.5:
        for kind in dice.sample(KINDS, dice.randrange(1, 5)):
            put(root, dice.choice(["Photos/Thumbs", "iPod_Control/Artwork"]) + dice.choice([f"/F{kind}_1.ithmb", f"/F{kind}_2.ithmb", f"/F{kind}.ithmb", f"/T{kind}_1.ithmb"]), b"")
    if dice.random() < 0.6: put(root, "iPod_Control/iTunes/iTunesDB", dice.choice([signed_db(GOOD)] * 5 + [b"mhbd", b"", b"x" * 500]))
    systems[name] = "Apple"
    kind = dice.random()
    if kind < 0.3:
        version = f"{dice.randrange(3)}.{dice.randrange(20)}" + dice.choice(["", f".{dice.randrange(20)}"])
        encore = kind < 0.15
        strings = b"\0".join([b"", b"Playing", b"Encore OS", version.encode(), b"Encore OS", b"About"]) + b"\0"
        put(root, ".rockbox/rockbox.ipod", bytes(32) + (b"EncoreOS" if encore else b"Rockbox\1") + bytes(300) + strings + bytes(dice.randrange(9000)))
        info = dice.random() < 0.7
        if info: put(root, ".rockbox/rockbox-info.txt", f"Target: ipodvideo\nVersion: {version}\nFeatures: x\n".encode())
        systems[name] = f"Encore OS {version}" if encore else f"Rockbox {version}" if info else "Rockbox"


def out(exe):
    p = subprocess.run([exe, "ipods", top], capture_output=True, timeout=100)
    if p.returncode: sys.exit(f"{exe}: exit code {p.returncode} {p.stderr.decode('utf-8', 'replace')[:800]}")
    return p.stdout.decode("utf-8").splitlines()


with ThreadPoolExecutor(2) as pool:
    a, b = pool.map(out, [rust, cs])
wrong, differ = [], []
if len(a) != count or len(b) != count: wrong.append(f"{len(a)} and {len(b)} lines for {count}")
for x, y in zip(a, b):
    mine, system = x.rsplit("|", 1) if "|" in x else (x, None)
    name = y.split("|")[0].split(" ")[0]
    if system and system != systems[name]: wrong.append(f"{name}: {system}, not {systems[name]}")
    if mine != y: (differ if name in damaged else wrong).append(f"rust {mine}\n      c#   {y}")
shutil.rmtree(top) if not wrong else print("kept:", top)
kinds = {l.split("|")[1] for l in a if "|" in l}
print("\n".join(wrong[:8]))
print(f"{count} folders, {len(kinds)} kinds of iPod, {len(damaged)} damaged property lists of which {len(differ)} are read differently")
for d in differ[:4]: print("  ", d)
print("RESULT:", "the same" if not wrong else f"{len(wrong)} DIFFERENCES")
sys.exit(bool(wrong))
