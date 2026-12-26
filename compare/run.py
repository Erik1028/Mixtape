"""Both apps on the same databases, edits, signatures and damage: python -I compare/run.py <iTunesDB> [damaged files]
Reads the database only. Build both first (see README.md)."""
import hashlib, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

here = os.path.dirname(os.path.abspath(__file__))
rust = os.path.join(here, "..", "target", "release", "mixtape-cli.exe")
cs = os.path.join(here, "bin", "Release", "net8.0", "Mixtape.App.exe")
db, damaged = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 12000
before = hashlib.sha256(open(db, "rb").read()).digest()


def out(exe, args):
    p = subprocess.run([exe, args[0], db, *map(str, args[1:])], capture_output=True, timeout=110)
    return p.stdout.decode("utf-8").splitlines() if p.returncode == 0 else [f"exit code {p.returncode}: {p.stderr.decode('utf-8', 'replace')[:300]}"]


def compare(args):
    a, b = out(rust, args), out(cs, args)
    known = 0
    wrong = [] if len(a) == len(b) and len(a) > 1 else [f"{len(a)} and {len(b)} lines: {a[:1]} {b[:1]}"]
    for x, y in zip(a, b):
        if x != y.removesuffix(" zero-length"):
            if y.endswith(" zero-length"):
                known += 1
            else:
                wrong.append(f"rust {x}\n      c#   {y}")
    return args, len(a), known, wrong


jobs = [["dump"], ["sign", 1, 400]] + [["edits", s, 500] for s in range(1, 7)] + [["fuzz", s, 1000] for s in range(0, damaged, 1000)]
bad = 0
with ThreadPoolExecutor(6) as pool:
    for args, lines, known, wrong in pool.map(compare, jobs):
        bad += len(wrong)
        print("FAIL" if wrong else "PASS", *args, f"- {lines} lines" + (f", {known} differ by a zero-length chunk" if known else ""), *wrong[:3], sep="  ")
if hashlib.sha256(open(db, "rb").read()).digest() != before:
    bad += 1
    print("FAIL  the database itself changed")
print("RESULT:", "the same" if not bad else f"{bad} DIFFERENCES")
sys.exit(bad > 0)
