"""Makes a folder like a new iPod's, without a song: python3 pretend.py <folder>. For trying things out."""

import pathlib
import sys


def chunk(tag, header, places, inside, whole=True):
    b = bytearray(header)
    b[:4] = tag
    b[4] = header
    for at, value in places.items():
        b[at] = value
    b += inside
    if whole:
        b[8:12] = len(b).to_bytes(4, "little")
    return bytes(b)


songs = chunk(b"mhsd", 0x60, {0x0C: 1}, chunk(b"mhlt", 0x5C, {}, b"", False))
master = chunk(b"mhyp", 0x6C, {0x14: 1, 0x1C: 9}, b"")
lists = [chunk(b"mhsd", 0x60, {0x0C: kind}, chunk(b"mhlp", 0x5C, {8: 1}, master, False)) for kind in (2, 3)]
root = pathlib.Path(sys.argv[1]) / "iPod_Control"
for folder in ("Device", "iTunes", "Music/F00", "Music/F01"):
    (root / folder).mkdir(parents=True, exist_ok=True)
(root / "Device/SysInfo").write_text("ModelNumStr: M9807\n")
(root / "iTunes/iTunesDB").write_bytes(chunk(b"mhbd", 0xBC, {0x10: 0x13, 0x14: 3}, songs + lists[0] + lists[1]))
