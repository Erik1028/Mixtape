# 🛠️ Troubleshooting

For Mixtape 1.0 and later. For the earlier versions see [this page in the branch `csharp`](https://github.com/Erik1028/Mixtape/blob/csharp/TROUBLESHOOTING.md).

### "Windows protected your PC"
Mixtape isn't signed, so Windows doesn't know who made it. *More info → Run anyway*; only the first time. If the browser stopped the download, choose *Keep*.

### My iPod isn't there
- It has to be one with a **click wheel that the computer shows as a drive**: in Windows with a letter of its own in the Explorer, on Linux in the file manager. The iPod touch and the iPhone aren't drives.
- Press **Rescan** at the bottom left, or unplug it and plug it in again.
- Try another cable or another port: many cables only charge.
- An iPod that was formatted by a Mac can't be read by Windows. Linux reads it, but usually can't write to it.
- On Linux Mixtape asks `udisksctl` to mount an iPod that the desktop doesn't mount by itself, as on the Steam Deck. If that program isn't there, mount the iPod yourself.

### "Its songs can't be changed here"
Mixtape writes only when it is sure that the iPod will understand the result. Click the iPod at the left, then the tab **iPod**: the reason is under *Care*.

- **It wants its list signed, but the ID that this needs isn't known** (classic, nano 3G / 4G): press **Ask it…** next to that. Mixtape asks the iPod for its ID, checks that it fits the song list, and keeps it in a small file on the iPod. This is new in 1.2 and wasn't tried on a real iPod yet: please [tell how it went](https://github.com/Erik1028/Mixtape/issues). If the iPod doesn't answer, open it in [Mixtape 0.24.1](https://github.com/Erik1028/Mixtape/releases/tag/v0.24.1) once and press **Read device ID** on its page; the new one finds the ID from then on.
- **Its song list can't be signed** (nano 5G and later): Mixtape can't make that signature. The nano 5G and 6G keep their songs in another file, too, which Mixtape doesn't read yet: they can look empty or damaged.
- **It runs Rockbox or Encore OS**: Mixtape hasn't written to those since 1.0; 0.24.1 does.
- **It isn't known which iPod this is**: no model number is on it, which is common if it was only used with Windows. 0.24.1 writes to such an iPod if its list isn't signed. Please send its report (see below), too.
- **It is a 1G–3G or a shuffle**: nobody has tried the new Mixtape on one, so it doesn't write to them.
- **It has no song list yet**: it has to be set up in iTunes first.

### The iPod shows no songs, or something is wrong after a change
On the tab **iPod**, **Go back…** brings back the list from before the last change, or the one from before Mixtape ever changed it. Both are on the iPod, in `iPod_Control\iTunes`, as `iTunesDB.bak` and `iTunesDB.original`.

### FLAC or videos can't be copied
They have to be converted, and FFmpeg does that. In a terminal: `winget install Gyan.FFmpeg`, on Linux `sudo apt install ffmpeg` or what your distribution has for it, then start Mixtape again. If you have it somewhere else, say where in **Settings → iPod → Converter (ffmpeg)**.

### Photos and videos
Only iPods with a color screen show photos, and only the iPods with video, the classics and the nanos from 3G on show videos.

### No sound, or it goes to the wrong place
Mixtape plays where the computer plays, and follows when that changes. Look at the volume in Mixtape and in the computer's own mixer.

### The AppImage doesn't start
Make it executable first (`chmod +x`, or in the file's properties). If nothing happens then, start it in a terminal: it says why. Mixtape needs X11 or XWayland, which nearly every desktop has.

### Mixtape closed by itself
Then the reason is in `crash.txt`, in the folder `%APPDATA%\Mixtape-rust`, on Linux `~/.config/Mixtape-rust`. Please open an issue and put its text there; it may name folders of yours, so look through it first.

### Where Mixtape keeps its things
Settings, playlists, stars and counts of plays are in `%APPDATA%\Mixtape-rust`, on Linux in `~/.config/Mixtape-rust`. The earlier version's are beside it, in `Mixtape`; Mixtape 1 only reads them and never writes there. Delete `Mixtape-rust` and Mixtape starts as the first time: it takes over what is in `%APPDATA%\Mixtape` again, if that is still there.

## Still stuck?
Open an issue at **<https://github.com/Erik1028/Mixtape/issues>**. If it is about an iPod: **Report, Save…** on the tab *iPod* makes a text file that says which iPod it is and why it can be written to or not. It has the iPod's **serial number** and FireWire ID in it: take those out before you put it on the internet, if you don't want them there. No songs are named in it.
