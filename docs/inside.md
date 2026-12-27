# How Mixtape works inside

Since 1.0 Mixtape is written in Rust. "The C# app" is the one before it, up to 0.24.1, in the branch `csharp`.

| Part | State |
|---|---|
| 1. The iPod's database: read, edit, sign, save safely, play counts | done, the same as the C# app byte for byte |
| 2. iPods: which one it is, its songs, playlists and pictures | done |
| 2b. Copying songs to it, ejecting it | done, tried on folders like iPods and on one real mini; no pictures yet |
| 2c. Its playlists, and what it says of its songs (title, artist, stars and so on) | done, tried on folders like iPods only |
| 2d. Deleting songs from it; copying a playlist of this computer to it, as a playlist | done, tried on folders like iPods only |
| 2e. Copying songs and playlists from it to this computer | done, tried on folders like iPods only |
| 2f. Playlists by rules, and its own page: the Doctor, tidying of tags, notes, going back to an earlier list, a report | done, tried on folders like iPods only |
| 3. The player | plays without gaps or fades songs into each other, all equally loud if wished, equalizer; finds its way back when the sound output goes |
| 4. The window | the music folder, albums, artists, playlists, search, iPods, a menu on the right button, the player and its sound, the queue, lyrics, a sleep timer, settings, a small window, Windows' media buttons, covers as a grid, several songs at once, Home, Listening, stars and counts of plays, Cover Flow, covers from the internet, drawn pictures for playlists (`drawn.rs`), Discord, videos, Mixtape for iPhone (`phone.rs`), the watch of OrbitOverlay in VR (`remote.rs`), three looks, English and Hungarian; what changes moves |
| 5. Covers, lyrics, photos and videos for iPods | done, the pictures the same as those of the C# app byte for byte; tried on folders like iPods only |
| 6. Still only in the C# app | what an iPod with Encore OS takes besides music (calendars, photos, videos, pictures for its background); writing to iPods with Rockbox or Encore OS; the ids of an iPod classic or nano 3-4 that was never in iTunes; photos that are there twice; Linux |

    cargo build --release                                  target\release\mixtape-cli.exe
    cargo build --release -p mixtape-app                   target\release\mixtape-rust.exe, the window
    cargo test --workspace --profile quick                 all tests; the player's with a pretend sound card
    cargo run -p mixtape-player --profile quick --example try -- files <song.wav> <the same in other formats...>
    cargo run -p mixtape-player --profile quick --example try -- ends <songs...>      jumps near the end of each
    cargo run -p mixtape-player --profile quick --example try -- levels <songs...>    compare with ffmpeg -af ebur128
    dotnet build compare\compare.csproj -c Release         the C# side; needs the branch csharp built, in ..\Mixtape-phone (or -p:AppDir=...)
    python -I compare\run.py <iTunesDB>                    both side by side: random edits, signatures, damaged files
    python -I compare\ipods.py <iTunesDB>                  both on many folders made to look like all kinds of iPods
    dotnet build compare\pictures -c Release               the C# app's code for photos and covers
    python -I compare\pictures.py                          both put the same pictures on such folders

`mixtape-cli` only reads: every edit it makes is to a copy in memory.

The window keeps its settings, the list of songs and how loud they are (`levels.txt`) in `%APPDATA%\Mixtape-rust`. On its
first start it reads the music folder, the volume, shuffle, what is done to the sound, the height of the rows, where ffmpeg is
and what was chosen for lyrics from the C# app's settings; it never writes there. If it ever stops by itself, the reason
is in `crash.txt` beside its settings. A damaged song or picture isn't one: what reads those files is a lot of code by others, and
if it gives up in the middle, that file just can't be read (`player/src/guard.rs`). For tests: `--data-dir`, `--folder`, `--ipod`, `--away` and `--render` (see `app/src/main.rs`).

An iPod is a drive with the folder `iPod_Control`. The app looks when it starts, when Windows says that something was
plugged in or out, and on Rescan. The tags of songs in its `Music` folder
(for Rockbox and Encore OS; iTunes doesn't list them) are kept in `ipod-*.json` beside the settings. When it is pulled
out while one of its songs plays, the music stops. Not there yet: the FireWire
number asked from the iPod itself (needed only to write to a classic or a nano 3-4), iPods formatted by a Mac.

An iPod is written to only when "To iPod" was pressed and the question after it was answered, or when a playlist or a
song on it was changed or deleted (`core/src/put.rs`, `app/src/copy.rs`, `app/src/change.rs`). Songs that are there already are left out. MP3, AAC, Apple Lossless and WAV/AIFF of CD quality are
copied as they are, all others become AAC of 256 kbit/s by `ffmpeg.exe`, which must be beside the program or on the PATH.
First the files are copied, then the list is written once; plays counted by the iPod go into it. When something goes
wrong before that, the old list stays and the new files are deleted. If the iPod was pulled out, `unfinished.json` beside
the settings knows which files were left on it, and the next copying or deleting takes them away. Nothing is written to an iPod whose
list is damaged, can't be signed or was changed by another program meanwhile, nor to one with Rockbox or Encore OS.

Deleting goes the other way round: first the list is written without the songs, then their files are deleted, and those
that can't be (another program has them open) the next time. A file stays if another song has it too, or if it isn't in
`iPod_Control\Music`. If songs aren't on this computer the question says how many, and Enter alone doesn't do it. A song counts
as being here only if its file is there at that moment, with the same title, artist, album, number and length, and each file
for one song only. It can't be undone. The pictures of deleted songs stay on the iPod; nothing shows them. On an iPod that
is full to the last megabytes nothing can be deleted either: the new list and the backup of the old one need room first.

A playlist that is copied becomes one on the iPod, with the songs that are there already and those that are copied now
(`app/src/ui/question.rs`). If there is one of the same name, that one becomes the same as here, order too; only songs in it
that this computer doesn't have at all stay, at its end (all of them, if the playlist here has songs that aren't found). Of
several with that name it is the one that is most like it. If the copying is stopped before all of its songs are there, it
stays as it was, and a new one has what came; copying it again finishes both.

Some of what an iPod keeps names songs by their place in the list, so deleting one would shift it (`core/src/order.rs`, the
end of `core/src/put.rs`): the ready-made order of newer versions of iTunes is corrected, and left out when songs are added or
renamed (an iPod then sorts by itself; no real one with such lists was tried yet). "On-The-Go" lists made on the iPod become
playlists the first time something is written, as with iTunes; their files stay beside the list, with `.bak` at the end. If
another program has changed the list since they were made, their places mean other songs: then they are only put aside. So is
a count of plays that doesn't belong to the list.

"Edit info" changes only the iPod's list, never the file of the song: another program that reads the file still finds what
was there. A song with another title counts as one that isn't on the iPod yet, so "To iPod" offers it again. Changes wait
for each other, and copying and ejecting wait for them; each one writes the whole list anew. A playlist whose songs are
chosen by rules can be renamed and deleted, but nothing is put into it or taken out.

The playlists of this computer are in `playlists.json` beside the settings (`app/src/lists.rs`); on the first start those of
the C# app are taken over. Songs that aren't in the library stay in them unseen. The songs' own files are never changed.

Songs of an iPod come into the first music folder, as `Artist\Album\01 Title.ext` (`app/src/fetch.rs`). From the iPod it is only
read. Each file is written under another name first and gets its own when it is whole; one that is there already is never
written over. A song that is here already, by the same rule as for deleting, is left out, and the playlists that come with the
songs name the file that is here. Where the iPod's list says something else than the tags of the file (a title that was changed there,
say), the copy is told what the list says, and only kept so if all of its sound is still the same.

Lyrics (`app/src/lyrics.rs`) come from what was chosen for the song, a `.lrc` file beside it, what was found before (in
`lyrics` beside the settings; what the C# app has found is read, too), its tags, and last from lrclib.net. Only the artist, the
title and the length of the song that plays go there, and only while the words are open; the settings can switch that off.

What changes in the window moves for a moment (`app/src/ui/motion.rs`): what is seen now is compared with what was seen before,
so whatever changes something needs to know nothing about it. Nothing moves if Windows is told to show no animations. While
music plays only the bars over the cover are painted 30 times a second, and nothing at all when it is paused.

The looks (`app/src/look.rs`, Settings, Appearance): the modern one in several colors; "Cyber", nearly black with corners cut
off; and "Windows 95" (`app/src/ui/old.rs`), with menus, a tree and letters without smooth edges, in 256 colors if wished, where
nothing moves. All three have the same pages and buttons at the same places as far as they can.

What people read is English in the source; `app/src/words/hu.rs` has the Hungarian for each text, and a test sees to it that
none is missing. The language is that of Windows until another one is chosen (Settings, Music).

The small window (`app/src/ui/mini.rs`) is the strip of the big one, laid out for less room, in a window of its own that stays over
all others. The big one is hidden meanwhile, and its cross brings that back.

With any of the switches for tests a real iPod is neither shown nor written to (`ipod::only_pretend`): only `--ipod`
folders and folders with a letter given by `subst`.

How often a song of this computer was heard, and its stars, are in `plays.json` beside the settings (`app/src/plays.rs`); on the
first start the counts of the C# app are taken over (it had no stars for songs of the computer). A song counts once half of it was heard, or four minutes. An iPod counts for
itself; what it has noted since the last change to its list is shown, and goes into the list with the next change.

A playlist by rules (`app/src/smart.rs`) is an ordinary one for the iPod. Its rules are on this computer, in `smart.json`
beside the settings, and it is filled anew whenever something is written to that iPod.

The iPod's page (`app/src/ui/device.rs`) has the Library Doctor (`app/src/doctor.rs`): songs without a file go out of the list,
of songs that are there twice the best file stays, with the plays of both and in all playlists, and files that no song
belongs to are deleted, but only if that is ticked, and never one that came within the last hour or while iTunes works
with the iPod. What was found is looked for once more before anything is changed. "Tidy tags" (`app/src/tidy.rs`) changes names that
are written in several ways, in the list only. Notes are the text files that an iPod shows under Extras; one that was changed
by somebody else meanwhile is neither written over nor deleted.

Beside the iPod's list there is one from before the last change (`iTunesDB.bak`) and one from before the very first
(`iTunesDB.original`). "Go back" brings either of them back (the end of `core/src/put.rs`); the plays, the stars and the lists that
were made on the iPod stay. While it does, the copy has the name `iTunesDB.kept`, so that it is still known if the iPod is pulled out
in the middle; a list that nobody can read is put aside as `iTunesDB.damaged`. This is the only thing that can be done with an iPod
whose list is damaged or gone.

"Play next" and "Add to queue" in the menu of the right button (`app/src/ui/menu.rs`, also on the menu key and Shift+F10)
put songs after the present one, before the rest of the list; "Up next" on the strip shows them, and there they can be moved.

Known gaps of the player: AAC (.m4a) begins with 23 ms of silence, so two of them
don't join without a gap; a jump in an Ogg Vorbis file lands 23 ms off.

What each system does in its own way is in files of its own: letters (`app/src/text/gdi.rs` for Windows, `fonts.rs` with
cosmic-text and the fonts that come along for Linux), drives (`app/src/ipod/drives.rs`, `mounts.rs` with `/proc/self/mounts` and
udisks), the media buttons (`app/src/media/windows.rs`, `desktop.rs` with MPRIS). On Linux ffmpeg does what Windows' own decoders
do otherwise: WMA and the picture of videos. Mixtape runs as an X11 program there, under Wayland too, because Wayland lets no
window stay above others or say where it is. The AppImage is made by `packaging/linux/make.sh`; `try.sh` beside it starts it on a
screen that nobody sees, plays made-up music and looks whether it is heard.

Mixtape for iPhone asks a small server for songs (`app/src/phone.rs`, port 8780; it is off until it is turned on in the settings,
and a phone needs the key from the QR code there). OrbitOverlay's watch asks through a pipe of this computer that only programs of
the same Windows user can open (`app/src/remote.rs`; what they say to each other is in its `docs/mixtape-remote.md`). Tests use
`MIXTAPE_PHONE=127.0.0.1:port` and `MIXTAPE_REMOTE=name`; a program that was started with `--away` has neither.

## Where it differs from the C# app on purpose

- A chunk with a length of zero ends the list it is in, with a warning. The C# app reads the same one again and again,
  as often as the list says it has members.
- A signature is refused when the database's header has no room for it. The C# app would write it over what follows.
- Songs are levelled by their loudness as broadcasters measure it (ITU-R BS.1770, the same numbers as ffmpeg's ebur128)
  over the whole song, to -14 LUFS. The C# app takes the plain average of the first ten seconds, so a song with a quiet
  beginning gets too loud. A song not measured yet is judged by six short parts of it, in about 20 ms.
- Too loud after the equalizer is turned down for a moment, not cut off.
- In a crossfade the title changes in the middle, not at the end. A fade is never longer than half of the next song.
- What an iPod says about itself in a damaged `SysInfoExtended` is read as far as it makes sense, or not at all; the C#
  app sometimes takes other parts of it. What is written depends on it only through the kind of iPod and its number.
- The plays an iPod has counted are put into its list before songs are added. The C# app does it after, sees that the
  numbers of songs differ, and leaves them out: they are lost.
- Songs are deleted from the list first and from the disk afterwards. The C# app does it the other way round, so when the list
  can't be written it names songs that are gone.
- What is open under the small window's buttons makes that window higher; the C# app opens other windows under it.
- Copied songs keep all their artists, the album's artist and the disc's number. The C# app writes the first artist only.
- After a save the file is compared with what was to be written, besides the checks the C# app makes.
