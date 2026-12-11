# Mixtape Phone API v1

How **Mixtape for iPhone** copies songs from **Mixtape on the PC** over the home Wi-Fi. The PC serves, the phone
asks. Read-only: nothing the phone sends changes anything on the PC.

## Turning it on (PC)

Settings ▸ **Phone** ▸ "Let Mixtape for iPhone copy songs from this PC over Wi-Fi". **Off by default.** While on, the
PC listens on TCP **8780** on all interfaces (the first time, Windows asks whether to let Mixtape through the firewall —
"Private networks" is enough). The card shows:

- a **QR code** of the pairing link `http://<PC's LAN IPv4>:8780/#k=<key>` (the key in the fragment, so a browser that
  opens it never sends the key; the app also accepts `?k=`)
- the address `192.168.1.111:8780` and a 6-digit **pairing code** (for phones that cannot scan)
- **New link**: a new key and a new code; phones paired before are locked out until they pair again.

`key` = 32 random bytes, base64url without padding (43 chars). `code` = 6 random digits. Both are saved in the settings
(they survive restarts). The LAN IPv4 is the one of the interface that has the default gateway (not a virtual adapter).

## Authentication

Every `/api/*` request except `hello` and `pair` carries `Authorization: Bearer <key>`. A missing or wrong key → `401`
`{"error":"key"}`. 30 bad keys or bad codes from one IP within 10 minutes → `429` `{"error":"slow down"}` for the rest
of those 10 minutes (counted per IP, in memory). A request with the right key is never throttled. Requests whose
`Host` is not an IP address, `localhost`, the PC's computer name or `<name>.local` are refused (`421`), against DNS
rebinding. Only the `Bearer` scheme counts; another `Authorization` scheme is treated as no key.

Limits: 16 connections per address (an idle keep-alive one of its own makes room), 64 in all (the oldest one that never
showed the key makes room); a request's head within 10 s of its first byte; 200 requests per connection; a connection
that never showed the key lives 30 s. Song streams: 4 per address, 12 in all (beyond that `503 {"error":"busy"}` with
`Retry-After`), and a stream that sends less than 512 KB in any 30 s is cut.

## Endpoints

All JSON is UTF-8. Responses over 1 KB are gzip'd when the request's `Accept-Encoding` has `gzip` (URLSession sends it
and unpacks it on its own). Unknown paths → `404` `{"error":"not found"}`. Errors always have an `error` string.

### `GET /` (no key)
A small HTML page for a phone that opened the QR code with the Camera app: "Open Mixtape on your iPhone ▸ Settings ▸
Your PC ▸ Scan code". Never shows the key.

### `GET /api/hello` (no key)
```json
{"app":"Mixtape","api":1,"name":"DESKTOP-1234","version":"0.24.1"}
```
`name` = the PC's computer name. The phone uses this to recognise a Mixtape PC (also when it tries the addresses of
its own /24 subnet to find one).

### `POST /api/pair` (no key)
Body `{"code":"482913","device":"iPhone"}` with `Content-Type: application/json` (anything else → `415`
`{"error":"content type"}`, so a web page cannot post it) → `200 {"key":"<key>","name":"DESKTOP-1234"}`; a wrong code → `403` `{"error":"code"}` (counts
toward the 429 limit).

Pairing by code is a short window, not always on: it is open while the Phone card in Settings is on screen and for
10 minutes after the card was last shown (or the feature turned on). Outside it → `403 {"error":"closed"}`. Every
successful pairing and every 20 wrong codes in total (from all addresses together) give a new code and close the
window until the card is shown again; the card shows the new code at once. The QR code (which carries the key itself)
does not need the window.

### `GET /api/library`
```json
{
  "api": 1,
  "name": "Local Music",
  "sig": 123456789,
  "songs": [
    {"id":"9f2c41d07a5be318","title":"Song","artist":"Artist","album":"Album","albumArtist":"","genre":"Rock",
     "year":2004,"track":3,"disc":1,"ms":215000,"size":5242880,"ext":"mp3","art":"c0ffee12","plays":12,"rating":4}
  ],
  "playlists": [
    {"id":"pc:0","name":"Road Trip","songs":["9f2c41d07a5be318","..."]}
  ]
}
```
- The PC's **Local Music** only (the music folders in Settings), audio files only — never the iPod's songs, even while
  an iPod is connected. `503 {"error":"no library"}` when there are no music folders, `503 {"error":"scanning"}` while
  the first scan has not finished.
- `id`: the first 16 hex digits of SHA-256 of the file's full path, lower-cased. Stable across restarts; the phone keeps
  it as the song's `sourceID`. Paths are never sent.
- `art`: a key shared by songs with the same cover (album), `""` when the song has none anywhere. The phone fetches one
  cover per key.
- Any field may be missing or empty (`""`, `0`); `ms` is the length in milliseconds, `size` bytes, `ext` lower-case
  without the dot. `plays`/`rating` (0–5) are the PC's.
- `sig` changes when the library changes (a new scan, a playlist edit). The phone may send `If-None-Match: "<sig>"`; the
  answer is then `304` when nothing changed. The response carries `ETag: "<sig>"`.
- `playlists`: the PC's own playlists ("On this PC"), songs by id in order; ids not in `songs` are left out.

### `GET /api/song/<id>`
The file's bytes. `Content-Type` by extension (`audio/mpeg`, `audio/mp4` for m4a/m4b/aac/alac, `audio/flac`,
`audio/wav`, `audio/aiff`, `audio/ogg`, else `application/octet-stream`), `Content-Length`, `Accept-Ranges: bytes`,
`X-Mixtape-File: <percent-encoded original file name>`. `Range: bytes=N-` (and `N-M`) → `206` with `Content-Range`.
Unknown id → `404`. The file is read with sharing (another program may have it open) and streamed, never loaded whole.

### `GET /api/cover/<id>?size=600`
The cover of song `<id>` as JPEG (quality 88), longest side `size` rounded up to 128, 300, 600 or 1200 (default 600),
never upscaled; kept in memory per cover and size. Where from:
the file's embedded picture, else a cover image beside it (folder.jpg, cover.jpg, front.jpg, AlbumArt*.jpg, any
single jpg/png in the folder), else the cover Mixtape downloaded for the album. None → `404`. `Cache-Control:
max-age=86400`.

## The phone's side

- Pairing: scan the QR code in the app (Settings ▸ Your PC ▸ Scan code), or type the address and the 6-digit code
  (the app can also look for a Mixtape PC on its own subnet by asking `/api/hello` on every address of the /24, 32 at a
  time, 600 ms timeout each). The link (base URL + key) is saved on the phone.
- Downloads go to a temporary file first and are moved into `Documents/Music` only when complete; then
  `LibraryStore.adoptDownloads(_:sourceIDs:)` reads them in. A song already on the phone (same `sourceID`, or same
  title + artist + album with lengths within 1.5 s) is not downloaded again.
- If the downloaded file carries no embedded cover and the PC song has `art`, the phone saves `/api/cover/<id>` as the
  song's cover (`ArtworkStore.shared.save` + `LibraryStore.coverAdded`).
- Downloading a PC playlist also makes (or refreshes) a phone playlist of the same name with those songs, in order.

## Test stand-ins

- PC: `Mixtape.exe --phonetest <music folder> [port]` serves that folder on **127.0.0.1** only, key `testkey`, code
  `123456`, no window and no single-instance mutex (it runs beside the listener's own Mixtape); it stops when its
  standard input closes or after 10 minutes.
- iOS CI: `ios/tools/mock_pc.py <music dir> <port>` answers the same API (key `simkey`, code `123456`) from the
  generated test songs, on 127.0.0.1 — the simulator reaches the Mac's loopback.
