# 🎵 Mixtape

A music player for Windows and Linux that also looks after **click-wheel iPods**: copy music, videos and photos onto them, copy songs back, make playlists, pick covers. It reads and writes the iPod's own database directly. No iTunes, no Apple Devices app.

**[Download](https://github.com/Erik1028/Mixtape/releases/latest)**: `Mixtape.exe` for Windows (11 MB) or the AppImage for Linux (9 MB, [a trial](#first-start)); nothing to install · [Website](https://erik1028.github.io/Mixtape/)

![The songs of an iPod in Mixtape: covers, artists, albums, stars and counts of plays](site/img/songs.webp)

*A made-up iPod: invented artists and albums.*

> 🤖 **Made with AI.** Mixtape is written by an AI assistant (Anthropic's Claude, in Claude Code) from a human's wishes and testing. It is shared in good faith; please use it with the care you'd give any community software.

> ⚠️ **Mixtape writes to your iPod's database.** It keeps the list from before every change and checks the new one, but it isn't Apple's software. Read [Safety](#safety) before you write to an iPod that matters to you.

## New since 1.0

**1.2** asks an iPod classic, nano 3G or 4G for the ID that its song list is signed with, so 0.24.1 isn't needed for that any more. The song that plays can be given stars and put in a playlist from the strip at the top, which has the sizes it had before 1.0 again.

**1.1** also runs on Linux: the same program, not a simpler one of its own as before. The Linux version is a trial: nobody has used it with a real iPod yet ([more](#first-start)).

**1.0** is written anew in Rust. It is one file of 11 MB instead of 187 and needs no .NET. The first time it starts it takes over your music folders, playlists, settings and counts of plays from the earlier Mixtape and leaves that one's files as they are.

**What it doesn't do yet.** For these, [0.24.1](https://github.com/Erik1028/Mixtape/releases/tag/v0.24.1) stays there to download:

- **iPods with Rockbox or Encore OS** can be browsed, played and copied from, but nothing is written to them.
- **iPods whose model Mixtape can't tell, the 1G–3G and the shuffle**: nothing is written to them. An iPod mini or 4G that was only used with Windows can be one of those, if no model number is on it. 0.24.1 writes to them if their list isn't signed.
- **Smaller things**: photos that are there twice aren't looked for, a playlist can't be saved as a picture, and the calendars, photos and videos for Encore OS are missing.

## What it does

**On this computer**
- Plays MP3, AAC, Apple Lossless, FLAC, Ogg Vorbis, Opus, WMA, WAV and AIFF, without gaps (between two AAC files 23 ms are left) or fading into each other, all equally loud if you like, with a 10-band equalizer and a sleep timer
- Songs, albums and artists with covers, Cover Flow, playlists, stars, counts of plays, and a page of what you listen to
- Synced lyrics from the file or lrclib.net, missing covers from Apple's music search, MusicBrainz and its Cover Art Archive; both can be switched off
- A small window, the computer's media keys, what you play on Discord (with an application ID of your own)
- Three looks (modern in several colors, Windows 95, and Cyber), English and Hungarian

**On an iPod**
- Copy songs, albums and playlists to it. What it can't play is converted with [FFmpeg](https://ffmpeg.org/), what is there already is left out, covers and lyrics go along
- Copy songs and playlists from it to this computer
- Videos and photos: add, look at, delete
- Playlists: make, rename, reorder, delete, and smart ones that follow rules
- Edit what it says of a song, give stars, delete songs
- Library Doctor (songs without a file, songs that are there twice, stray files), tidy tags, notes, a report, and going back to an earlier list

**With others**
- [OrbitOverlay](https://github.com/Erik1028/OrbitOverlay)'s watch in VR shows what plays and works the player
- Mixtape for iPhone (branch [`ios-app`](https://github.com/Erik1028/Mixtape/tree/ios-app), to build yourself) copies songs from this computer over your Wi-Fi

## Which iPods

Those with a click wheel that the computer shows as a drive.

| iPod | Look, play, copy from it | Write to it |
| --- | --- | --- |
| 4G, photo, mini, 5G and 5.5G (video), nano 1G / 2G | ✅ | ✅ if Mixtape can tell which one it is |
| classic, nano 3G / 4G | ✅ | ✅ once its ID is on it: *Ask it…* on its page gets it from the iPod. Not tried on a real one yet |
| nano 5G and later | not tried; the 5G and 6G keep their list in a form that Mixtape doesn't read yet | ❌ |
| 1G–3G, shuffle | ✅ | ❌ not tried yet |
| any with Rockbox or Encore OS | ✅ | ❌ not yet; 0.24.1 can |

An iPod that was never used with iTunes has no song list yet, and Mixtape doesn't make the first one. The iPod touch isn't a drive and isn't supported.

## Safety

- Before a change the iPod's list is kept (`iTunesDB.bak`), and once the one from before the very first change (`iTunesDB.original`). The new list is read back and checked; if anything is off, the old one goes back. *Go back…* on the iPod's page brings either of them back later.
- On iPods that want their list signed, Mixtape first makes the signature the iPod has now. If that isn't the same, it writes nothing.
- **How much it was tried:** the code for the database and the pictures gives the same bytes as the earlier version's in thousands of random edits. On real hardware it has copied music to one iPod mini so far. Videos, photos, covers and the signed iPods were tried on folders made to look like iPods only.
- So: **make a copy of your iPod's contents first**, and begin with one song.

## First start

Windows shows a blue box, "Windows protected your PC", because Mixtape isn't signed. *More info → Run anyway*; only the first time. More in [TROUBLESHOOTING.md](TROUBLESHOOTING.md).

To convert FLAC and videos for an iPod it needs FFmpeg: `winget install Gyan.FFmpeg`, and Mixtape finds it by itself.

**On Linux it is a trial.** It was tried on GitHub's computers only, with made-up music and a drive made to look like an iPod: it copied songs there and ejected it, and the files were whole. Nobody has used it with a real iPod yet. So save what is on yours first, begin with one song, and please [tell how it went](https://github.com/Erik1028/Mixtape/issues), also if all is well.

It should run on 64-bit systems from 2022 or later: the Steam Deck in desktop mode, Ubuntu 22.04, Debian 12, Fedora 36, Mint 21. Make the AppImage executable and start it:

```sh
chmod +x Mixtape-x86_64.AppImage
./Mixtape-x86_64.AppImage
```

- FFmpeg comes from your distribution (`sudo apt install ffmpeg`, on many it is there already). On Linux it also plays WMA and shows the picture of videos.
- An iPod is mounted and ejected through udisks, as the file manager does it. One that was formatted by a Mac can usually only be read.
- iPhone photos (HEIC) can't be put on an iPod there, and OrbitOverlay's watch doesn't reach Mixtape.

## Build it

[Rust](https://rustup.rs/) 1.100 or later, and on Windows the C++ build tools of Visual Studio, on Linux a C compiler, `pkg-config` and ALSA's headers (`sudo apt install build-essential pkg-config libasound2-dev`):

```sh
git clone https://github.com/Erik1028/Mixtape.git
cd Mixtape
cargo build --release -p mixtape-app
```

The program is `target\release\mixtape-rust.exe`, on Linux `target/release/mixtape-rust`; `packaging/linux/make.sh` makes the AppImage of it. How it works inside, the tests and the comparison with the earlier version are in [docs/inside.md](docs/inside.md). The earlier version in C# is in the branch [`csharp`](https://github.com/Erik1028/Mixtape/tree/csharp).

## Credits

- The signature of the classic and the nano 3G / 4G (hash58) comes from [**libgpod**](http://www.gtkpod.org/libgpod/) and **ipod-sharp**, the list of model numbers from libgpod: thanks to those who found all that out.
- The database's format was documented by the libgpod project and the iPod community.
- What others wrote of the program itself, with their licences, is in [THIRD-PARTY.txt](THIRD-PARTY.txt).

## Licence

MIT, see [LICENSE](LICENSE). The hash58 part derives from libgpod (LGPL); please keep the credit above.
