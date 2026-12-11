"""A stand-in for Mixtape on the PC, for the iOS simulator job: it answers the phone API (ios/docs/phone-api.md)
from the songs in one folder, so the app's "Your PC" screens can be screenshotted and its copying run for real.

Python 3 standard library only. Binds 127.0.0.1 (the simulator reaches the Mac's loopback).
  key  simkey      (pairing link: http://127.0.0.1:<port>/?k=simkey)
  code 123456      (POST /api/pair)

Usage:  python3 mock_pc.py <music dir> <port> [--rate KB] [--minutes N]
  --rate KB     send songs at about KB kilobytes a second each (so a copy is still running when the
                screenshot is taken); default: as fast as it goes
  --minutes N   stop after N minutes (default 30)

Tags are read the way the PC app would show them: MP4/M4A atoms, FLAC Vorbis comments and pictures, ID3v2
(MP3), and for files without tags "07 - Artist - Title.ext" from the file name. Song ids are the first 16 hex
digits of SHA-256 of the file's full path, as on the PC. A song with an embedded picture gets that picture as its
cover; one without (the untagged WAV) gets a generated plain PNG, so the phone's "save the PC's cover" path runs.
Every request is logged to stdout: method, path, status.
"""
import gzip
import hashlib
import json
import os
import re
import struct
import sys
import threading
import time
import wave
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, quote, urlsplit

KEY = "simkey"
CODE = "123456"
NAME = "MIXTAPE-SIM-PC"
VERSION = "0.24.1-mock"

AUDIO = {"mp3", "m4a", "m4b", "aac", "alac", "flac", "wav", "aif", "aiff", "ogg", "opus", "caf"}
TYPES = {
    "mp3": "audio/mpeg", "m4a": "audio/mp4", "m4b": "audio/mp4", "aac": "audio/mp4", "alac": "audio/mp4",
    "flac": "audio/flac", "wav": "audio/wav", "aif": "audio/aiff", "aiff": "audio/aiff", "ogg": "audio/ogg",
}


# ------------------------------------------------------------------ tag readers

def empty_tags():
    return {"title": "", "artist": "", "album": "", "albumArtist": "", "genre": "", "year": 0, "track": 0,
            "disc": 0, "ms": 0, "picture": None}


def first_number(text):
    m = re.match(r"\s*(\d+)", text or "")
    return int(m.group(1)) if m else 0


def first_year(text):
    m = re.search(r"(\d{4})", text or "")
    return int(m.group(1)) if m else 0


def mp4_atoms(f, start, end):
    """(name, payload start, payload end) of the atoms between start and end."""
    pos = start
    while pos + 8 <= end:
        f.seek(pos)
        head = f.read(8)
        if len(head) < 8:
            return
        size, name = struct.unpack(">I4s", head)
        body = pos + 8
        if size == 1:
            size = struct.unpack(">Q", f.read(8))[0]
            body = pos + 16
        elif size == 0:
            size = end - pos
        if size < 8 or pos + size > end:
            return
        yield name, body, pos + size
        pos += size


def read_mp4(path, tags):
    size = os.path.getsize(path)
    with open(path, "rb") as f:
        moov = next(((b, e) for n, b, e in mp4_atoms(f, 0, size) if n == b"moov"), None)
        if not moov:
            return
        ilst = None
        for name, b, e in mp4_atoms(f, *moov):
            if name == b"mvhd":
                f.seek(b)
                version = f.read(1)[0]
                if version == 1:
                    f.seek(b + 20)
                    scale, dur = struct.unpack(">IQ", f.read(12))
                else:
                    f.seek(b + 12)
                    scale, dur = struct.unpack(">II", f.read(8))
                if scale:
                    tags["ms"] = int(dur * 1000 / scale)
            elif name == b"udta":
                for n2, b2, e2 in mp4_atoms(f, b, e):
                    if n2 == b"meta":
                        # a full box: 4 bytes of version and flags before its children
                        for n3, b3, e3 in mp4_atoms(f, b2 + 4, e2):
                            if n3 == b"ilst":
                                ilst = (b3, e3)
        if not ilst:
            return
        for item, b, e in mp4_atoms(f, *ilst):
            for n, db, de in mp4_atoms(f, b, e):
                if n != b"data":
                    continue
                f.seek(db + 8)                  # type indicator and locale
                payload = f.read(de - db - 8)
                text = payload.decode("utf-8", "replace").strip()
                if item == b"\xa9nam":
                    tags["title"] = text
                elif item == b"\xa9ART":
                    tags["artist"] = text
                elif item == b"\xa9alb":
                    tags["album"] = text
                elif item == b"aART":
                    tags["albumArtist"] = text
                elif item == b"\xa9gen":
                    tags["genre"] = text
                elif item == b"\xa9day":
                    tags["year"] = first_year(text)
                elif item == b"trkn" and len(payload) >= 4:
                    tags["track"] = struct.unpack(">H", payload[2:4])[0]
                elif item == b"disk" and len(payload) >= 4:
                    tags["disc"] = struct.unpack(">H", payload[2:4])[0]
                elif item == b"covr" and payload and tags["picture"] is None:
                    tags["picture"] = payload
                break


def read_flac(path, tags):
    with open(path, "rb") as f:
        if f.read(4) != b"fLaC":
            return
        last = False
        while not last:
            head = f.read(4)
            if len(head) < 4:
                return
            last = bool(head[0] & 0x80)
            kind = head[0] & 0x7F
            length = int.from_bytes(head[1:4], "big")
            block = f.read(length)
            if kind == 0 and len(block) >= 18:
                x = int.from_bytes(block[10:18], "big")
                rate = (x >> 44) & 0xFFFFF
                samples = x & 0xFFFFFFFFF
                if rate:
                    tags["ms"] = int(samples * 1000 / rate)
            elif kind == 4:
                pos = 0
                vendor = struct.unpack("<I", block[pos:pos + 4])[0]
                pos += 4 + vendor
                count = struct.unpack("<I", block[pos:pos + 4])[0]
                pos += 4
                for _ in range(count):
                    n = struct.unpack("<I", block[pos:pos + 4])[0]
                    pos += 4
                    entry = block[pos:pos + n].decode("utf-8", "replace")
                    pos += n
                    if "=" not in entry:
                        continue
                    k, v = entry.split("=", 1)
                    k = k.lower()
                    v = v.strip()
                    if k == "title":
                        tags["title"] = v
                    elif k == "artist":
                        tags["artist"] = v
                    elif k == "album":
                        tags["album"] = v
                    elif k in ("albumartist", "album artist", "album_artist"):
                        tags["albumArtist"] = v
                    elif k == "genre":
                        tags["genre"] = v
                    elif k in ("date", "year"):
                        tags["year"] = first_year(v)
                    elif k == "tracknumber":
                        tags["track"] = first_number(v)
                    elif k == "discnumber":
                        tags["disc"] = first_number(v)
            elif kind == 6 and tags["picture"] is None:
                pos = 4
                mime = struct.unpack(">I", block[pos:pos + 4])[0]
                pos += 4 + mime
                desc = struct.unpack(">I", block[pos:pos + 4])[0]
                pos += 4 + desc + 16
                n = struct.unpack(">I", block[pos:pos + 4])[0]
                pos += 4
                tags["picture"] = block[pos:pos + n] or None


def id3_text(data):
    if not data:
        return ""
    enc, raw = data[0], data[1:]
    try:
        if enc == 0:
            s = raw.decode("latin-1")
        elif enc == 1:
            s = raw.decode("utf-16")
        elif enc == 2:
            s = raw.decode("utf-16-be")
        else:
            s = raw.decode("utf-8")
    except UnicodeDecodeError:
        s = raw.decode("latin-1", "replace")
    return s.split("\x00")[0].strip()


def id3_picture(data):
    """The picture bytes of an APIC frame."""
    enc = data[0]
    end = data.index(b"\x00", 1)                  # the MIME type
    pos = end + 2                                 # its terminator and the picture type
    if enc in (1, 2):                             # a UTF-16 description ends with two zero bytes on a pair
        while pos + 1 < len(data) and data[pos:pos + 2] != b"\x00\x00":
            pos += 2
        pos += 2
    else:
        pos = data.index(b"\x00", pos) + 1
    return data[pos:]


MP3_RATES = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0]


def read_mp3(path, tags):
    size = os.path.getsize(path)
    with open(path, "rb") as f:
        head = f.read(10)
        tag_size = 0
        if len(head) == 10 and head[:3] == b"ID3":
            major = head[3]
            tag_size = 10 + ((head[6] & 0x7F) << 21 | (head[7] & 0x7F) << 14 | (head[8] & 0x7F) << 7 | (head[9] & 0x7F))
            body = f.read(tag_size - 10)
            pos = 0
            while major in (3, 4) and pos + 10 <= len(body):
                fid = body[pos:pos + 4]
                if fid[0] == 0:
                    break
                raw = body[pos + 4:pos + 8]
                if major == 4:
                    n = (raw[0] & 0x7F) << 21 | (raw[1] & 0x7F) << 14 | (raw[2] & 0x7F) << 7 | (raw[3] & 0x7F)
                else:
                    n = struct.unpack(">I", raw)[0]
                data = body[pos + 10:pos + 10 + n]
                pos += 10 + n
                key = fid.decode("latin-1", "replace")
                if key == "TIT2":
                    tags["title"] = id3_text(data)
                elif key == "TPE1":
                    tags["artist"] = id3_text(data)
                elif key == "TALB":
                    tags["album"] = id3_text(data)
                elif key == "TPE2":
                    tags["albumArtist"] = id3_text(data)
                elif key == "TCON":
                    tags["genre"] = re.sub(r"^\(\d+\)", "", id3_text(data)).strip()
                elif key in ("TYER", "TDRC"):
                    tags["year"] = first_year(id3_text(data))
                elif key == "TRCK":
                    tags["track"] = first_number(id3_text(data))
                elif key == "TPOS":
                    tags["disc"] = first_number(id3_text(data))
                elif key == "APIC" and tags["picture"] is None and data:
                    try:
                        tags["picture"] = id3_picture(data) or None
                    except ValueError:
                        pass
        # the length from the first frame's bit rate (good enough for a constant-rate file)
        f.seek(tag_size)
        chunk = f.read(4096)
        for i in range(len(chunk) - 4):
            if chunk[i] == 0xFF and (chunk[i + 1] & 0xE0) == 0xE0:
                rate = MP3_RATES[chunk[i + 2] >> 4]
                if rate:
                    tags["ms"] = int((size - tag_size) * 8 / rate)
                break


def read_wav(path, tags):
    try:
        with wave.open(path, "rb") as w:
            if w.getframerate():
                tags["ms"] = int(w.getnframes() * 1000 / w.getframerate())
    except (wave.Error, EOFError):
        pass


def from_file_name(path, tags):
    """'07 - Artist - Title.wav' -> track 7, Artist, Title (only what the tags left empty)."""
    base = os.path.splitext(os.path.basename(path))[0]
    m = re.match(r"\s*(\d+)\s*[-._)]*\s*(.*)$", base)
    if m and m.group(2):
        if not tags["track"]:
            tags["track"] = int(m.group(1))
        base = m.group(2)
    if " - " in base:
        left, right = base.split(" - ", 1)
        if not tags["artist"] and left.strip() and right.strip():
            tags["artist"] = left.strip()
            base = right.strip()
    if not tags["title"]:
        tags["title"] = base.replace("_", " ").strip()


def read_tags(path, ext):
    tags = empty_tags()
    try:
        if ext in ("m4a", "m4b", "aac", "alac", "mp4"):
            read_mp4(path, tags)
        elif ext == "flac":
            read_flac(path, tags)
        elif ext == "mp3":
            read_mp3(path, tags)
        elif ext == "wav":
            read_wav(path, tags)
    except Exception as e:                       # a damaged file still shows, with what the name says
        print("  (could not read the tags of %s: %s)" % (os.path.basename(path), e), flush=True)
    if not tags["title"]:
        from_file_name(path, tags)
    return tags


# ------------------------------------------------------------------ the library

class Library:
    def __init__(self, folder):
        self.folder = os.path.abspath(folder)
        self.songs = []          # the JSON objects
        self.files = {}          # id -> full path
        self.pictures = {}       # art key -> (bytes, content type)
        self.first_song = {}     # art key -> a song id (for the log)
        self.load()

    def load(self):
        paths = []
        for root, _dirs, names in os.walk(self.folder):
            for n in names:
                ext = os.path.splitext(n)[1].lower().lstrip(".")
                if ext in AUDIO and not n.startswith("."):
                    paths.append(os.path.join(root, n))
        paths.sort(key=lambda p: p.lower())
        sig = hashlib.sha256()
        for p in paths:
            ext = os.path.splitext(p)[1].lower().lstrip(".")
            sid = hashlib.sha256(p.encode("utf-8")).hexdigest()[:16]
            st = os.stat(p)
            sig.update(("%s|%d|%d\n" % (p, st.st_size, int(st.st_mtime))).encode("utf-8"))
            tags = read_tags(p, ext)
            art = ""
            pic = tags.pop("picture")
            if pic:
                art = "a" + hashlib.sha1(pic).hexdigest()[:8]
                kind = "image/png" if pic[:4] == b"\x89PNG" else "image/jpeg"
                self.pictures.setdefault(art, (pic, kind))
            else:
                # no picture anywhere: a plain generated cover per album (or per song when it has no album)
                art = "g" + hashlib.sha1((tags["album"] or tags["title"]).encode("utf-8")).hexdigest()[:8]
            self.first_song.setdefault(art, sid)
            song = {"id": sid, "title": tags["title"], "artist": tags["artist"], "album": tags["album"],
                    "albumArtist": tags["albumArtist"], "genre": tags["genre"], "year": tags["year"],
                    "track": tags["track"], "disc": tags["disc"], "ms": tags["ms"], "size": st.st_size,
                    "ext": ext, "art": art, "plays": 0, "rating": 0}
            self.songs.append(song)
            self.files[sid] = p
        self.sig = int(sig.hexdigest()[:8], 16)
        ids = [s["id"] for s in self.songs]
        self.playlists = []
        # named unlike the phone's own seeded playlists ("Road Trip", "Late Night"), so copying one makes a new
        # playlist on the phone instead of refreshing a seeded one
        if ids:
            self.playlists.append({"id": "pc:0", "name": "Weekend Drive", "songs": ids[:6]})
            self.playlists.append({"id": "pc:1", "name": "After Hours", "songs": list(reversed(ids[-5:]))})
        self.body = json.dumps({"api": 1, "name": "Local Music", "sig": self.sig, "songs": self.songs,
                                "playlists": self.playlists}, ensure_ascii=False).encode("utf-8")

    def song(self, sid):
        return next((s for s in self.songs if s["id"] == sid), None)


def solid_png(size, key):
    """A plain square PNG in a colour taken from the key, with a lighter label band (stdlib zlib only)."""
    h = int(key[1:7] or "0", 16)
    r, g, b = 60 + (h & 0x7F), 60 + ((h >> 7) & 0x7F), 60 + ((h >> 14) & 0x7F)
    band = bytes((min(255, r + 70), min(255, g + 70), min(255, b + 70)))
    plain = bytes((r, g, b))
    top, bottom = size * 2 // 5, size * 3 // 5
    rows = []
    for y in range(size):
        rows.append(b"\x00" + (band if top <= y < bottom else plain) * size)
    raw = zlib.compress(b"".join(rows), 6)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", raw) + chunk(b"IEND", b""))


# ------------------------------------------------------------------ the server

class Limiter:
    """30 bad keys or codes from one address within 10 minutes -> 429 for the rest of those minutes."""

    def __init__(self):
        self.lock = threading.Lock()
        self.bad = {}

    def blocked(self, ip):
        with self.lock:
            now = time.time()
            hits = [t for t in self.bad.get(ip, []) if now - t < 600]
            self.bad[ip] = hits
            return len(hits) >= 30

    def strike(self, ip):
        with self.lock:
            self.bad.setdefault(ip, []).append(time.time())


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "MixtapeMock/1"
    library = None
    rate = 0
    limiter = Limiter()

    def log_message(self, fmt, *args):
        pass

    def log_request(self, code="-", size="-"):
        print("%s %s %s" % (self.command, self.path, code), flush=True)

    # --- answers

    def send_body(self, code, body, kind="application/json", extra=None):
        gz = (len(body) > 1024 and kind.startswith("application/json")
              and "gzip" in (self.headers.get("Accept-Encoding") or ""))
        if gz:
            body = gzip.compress(body)
        self.send_response(code)
        self.send_header("Content-Type", kind + ("; charset=utf-8" if kind.startswith(("application/json", "text/")) else ""))
        self.send_header("Content-Length", str(len(body)))
        if gz:
            self.send_header("Content-Encoding", "gzip")
        for k, v in (extra or {}).items():
            self.send_header(k, v)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def json(self, code, obj, extra=None):
        self.send_body(code, json.dumps(obj, ensure_ascii=False).encode("utf-8"), "application/json", extra)

    def error(self, code, why):
        self.json(code, {"error": why})

    def authorised(self):
        ip = self.client_address[0]
        if self.limiter.blocked(ip):
            self.error(429, "slow down")
            return False
        if (self.headers.get("Authorization") or "") != "Bearer " + KEY:
            self.limiter.strike(ip)
            self.error(401, "key")
            return False
        return True

    # --- routes

    def do_GET(self):
        url = urlsplit(self.path)
        path = url.path.rstrip("/") or "/"
        try:
            if path == "/":
                page = ("<!doctype html><meta name=viewport content='width=device-width'><title>Mixtape</title>"
                        "<body style='font-family:sans-serif;padding:2em'><h1>Mixtape</h1><p>Open Mixtape on your "
                        "iPhone &#9656; Settings &#9656; Your PC &#9656; Scan code.</p></body>").encode("utf-8")
                self.send_body(200, page, "text/html")
            elif path == "/api/hello":
                self.json(200, {"app": "Mixtape", "api": 1, "name": NAME, "version": VERSION})
            elif not path.startswith("/api/"):
                self.error(404, "not found")
            elif not self.authorised():
                return
            elif path == "/api/library":
                lib = self.library
                tag = '"%d"' % lib.sig
                if (self.headers.get("If-None-Match") or "").strip() == tag:
                    self.send_response(304)
                    self.send_header("ETag", tag)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                else:
                    self.send_body(200, lib.body, "application/json", {"ETag": tag})
            elif path.startswith("/api/song/"):
                self.song(path[len("/api/song/"):])
            elif path.startswith("/api/cover/"):
                q = parse_qs(url.query)
                try:
                    size = int((q.get("size") or ["600"])[0])
                except ValueError:
                    size = 600
                self.cover(path[len("/api/cover/"):], max(64, min(1200, size)))
            else:
                self.error(404, "not found")
        except (BrokenPipeError, ConnectionResetError):
            pass

    def do_POST(self):
        path = urlsplit(self.path).path.rstrip("/")
        n = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(n) if n > 0 else b""
        try:
            if path != "/api/pair":
                self.error(404, "not found")
                return
            ip = self.client_address[0]
            if self.limiter.blocked(ip):
                self.error(429, "slow down")
                return
            try:
                body = json.loads(raw.decode("utf-8") or "{}")
            except ValueError:
                body = {}
            if str(body.get("code", "")) != CODE:
                self.limiter.strike(ip)
                self.error(403, "code")
                return
            print("  paired: %s" % body.get("device", "?"), flush=True)
            self.json(200, {"key": KEY, "name": NAME})
        except (BrokenPipeError, ConnectionResetError):
            pass

    def song(self, sid):
        path = self.library.files.get(sid)
        if not path or not os.path.isfile(path):
            self.error(404, "not found")
            return
        total = os.path.getsize(path)
        start, end, code = 0, total - 1, 200
        rng = self.headers.get("Range")
        if rng:
            m = re.match(r"bytes=(\d*)-(\d*)$", rng.strip())
            if not m or (not m.group(1) and not m.group(2)):
                self.error(416, "range")
                return
            if m.group(1):
                start = int(m.group(1))
                if m.group(2):
                    end = min(total - 1, int(m.group(2)))
            else:                                   # bytes=-N: the last N bytes
                start = max(0, total - int(m.group(2)))
            if start > end or start >= total:
                self.send_response(416)
                self.send_header("Content-Range", "bytes */%d" % total)
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            code = 206
        ext = os.path.splitext(path)[1].lower().lstrip(".")
        self.send_response(code)
        self.send_header("Content-Type", TYPES.get(ext, "application/octet-stream"))
        self.send_header("Content-Length", str(end - start + 1))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("X-Mixtape-File", quote(os.path.basename(path)))
        if code == 206:
            self.send_header("Content-Range", "bytes %d-%d/%d" % (start, end, total))
        self.end_headers()
        left = end - start + 1
        step = 16384 if self.rate else 65536
        with open(path, "rb") as f:
            f.seek(start)
            while left > 0:
                chunk = f.read(min(step, left))
                if not chunk:
                    break
                self.wfile.write(chunk)
                left -= len(chunk)
                if self.rate:
                    time.sleep(len(chunk) / (self.rate * 1024.0))

    def cover(self, sid, size):
        song = self.library.song(sid)
        if not song or not song["art"]:
            self.error(404, "not found")
            return
        art = song["art"]
        extra = {"Cache-Control": "max-age=86400"}
        if art in self.library.pictures:
            data, kind = self.library.pictures[art]
            self.send_body(200, data, kind, extra)
        else:
            self.send_body(200, solid_png(min(size, 600), art), "image/png", extra)


def main():
    args = [a for a in sys.argv[1:]]
    rate, minutes = 0, 30.0
    plain = []
    i = 0
    while i < len(args):
        if args[i] == "--rate" and i + 1 < len(args):
            rate = float(args[i + 1])
            i += 2
        elif args[i] == "--minutes" and i + 1 < len(args):
            minutes = float(args[i + 1])
            i += 2
        else:
            plain.append(args[i])
            i += 1
    if len(plain) != 2 or not os.path.isdir(plain[0]):
        sys.exit(__doc__)
    port = int(plain[1])
    lib = Library(plain[0])
    Handler.library = lib
    Handler.rate = rate
    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    server.daemon_threads = True
    print("Mixtape stand-in PC on http://127.0.0.1:%d/?k=%s (code %s): %d songs, %d covers, sig %d%s"
          % (port, KEY, CODE, len(lib.songs), len(lib.pictures), lib.sig,
             ", %g KB/s per song" % rate if rate else ""), flush=True)
    for s in lib.songs:
        print("  %s  %-28s %-22s %-22s #%-2d %6.1fs %s" % (s["id"], s["title"][:28], s["artist"][:22],
                                                         s["album"][:22], s["track"], s["ms"] / 1000.0, s["art"]),
              flush=True)
    threading.Timer(minutes * 60, server.shutdown).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    server.server_close()


if __name__ == "__main__":
    main()
