# Mixtape in Rust

An attempt at Mixtape's next version, beside the C# app, which stays the real one and isn't touched by anything here.

| Part | State |
|---|---|
| 1. The iPod's database: read, edit, sign, save safely, play counts | done, the same as the C# app byte for byte |
| 2. iPods: which one it is, its songs, playlists and pictures | done |
| 2b. Copying songs to it, ejecting it | done, tried on folders like iPods and on one real mini; no pictures yet, and songs can't be deleted |
| 2c. Its playlists, and what it says of its songs (title, artist, stars and so on) | done, tried on folders like iPods only |
| 3. The player | plays without gaps or fades songs into each other, all equally loud if wished, equalizer; finds its way back when the sound output goes |
| 4. The window | a first, simple one: the music folder, albums, artists, playlists, search, iPods, a menu on the right button, the player and its sound, Windows' media buttons |

    cargo build --release                                  target\release\mixtape-cli.exe
    cargo build --release -p mixtape-app                   target\release\mixtape-rust.exe, the window
    cargo test --workspace --profile quick                 all tests; the player's with a pretend sound card
    cargo run -p mixtape-player --profile quick --example try -- files <song.wav> <the same in other formats...>
    cargo run -p mixtape-player --profile quick --example try -- ends <songs...>      jumps near the end of each
    cargo run -p mixtape-player --profile quick --example try -- levels <songs...>    compare with ffmpeg -af ebur128
    dotnet build compare\compare.csproj -c Release         the C# side; needs ..\Mixtape-phone built (or -p:AppDir=...)
    python -I compare\run.py <iTunesDB>                    both side by side: random edits, signatures, damaged files
    python -I compare\ipods.py <iTunesDB>                  both on many folders made to look like all kinds of iPods

`mixtape-cli` only reads: every edit it makes is to a copy in memory.

The window keeps its settings, the list of songs and how loud they are (`levels.txt`) in `%APPDATA%\Mixtape-rust`. On its
first start it reads the music folder, the volume, shuffle, equalizer, crossfade and levelling from the C# app's
settings; it never writes there. If it ever stops by itself, the reason
is in `crash.txt` beside its settings. For tests: `--data-dir`, `--folder`, `--ipod`, `--away` and `--render` (see `app/src/main.rs`).

An iPod is a drive with the folder `iPod_Control`. The app looks when it starts, when Windows says that something was
plugged in or out, and on Rescan. The tags of songs in its `Music` folder
(for Rockbox and Encore OS; iTunes doesn't list them) are kept in `ipod-*.json` beside the settings. When it is pulled
out while one of its songs plays, the music stops. Not there yet: videos, the photos, the FireWire
number asked from the iPod itself (needed only to write to a classic or a nano), iPods formatted by a Mac.

An iPod is written to only when "To iPod" was pressed and the question after it was answered, or when a playlist or a
song on it was changed (`core/src/put.rs`, `app/src/copy.rs`, `app/src/change.rs`). Songs that are there already are left out. MP3, AAC, Apple Lossless and WAV/AIFF of CD quality are
copied as they are, all others become AAC of 256 kbit/s by `ffmpeg.exe`, which must be beside the program or on the PATH.
First the files are copied, then the list is written once; plays counted by the iPod go into it. When something goes
wrong before that, the old list stays and the new files are deleted. If the iPod was pulled out, `unfinished.json` beside
the settings knows which files were left on it, and the next copying deletes them. Nothing is written to an iPod whose
list is damaged, can't be signed or was changed by another program meanwhile, nor to one with Rockbox or Encore OS.

"Edit info" changes only the iPod's list, never the file of the song: another program that reads the file still finds what
was there. A song with another title counts as one that isn't on the iPod yet, so "To iPod" offers it again. Changes wait
for each other, and copying and ejecting wait for them; each one writes the whole list anew. A playlist whose songs are
chosen by rules can be renamed and deleted, but nothing is put into it or taken out.

The playlists of this computer are in `playlists.json` beside the settings (`app/src/lists.rs`); on the first start those of
the C# app are taken over. Songs that aren't in the library stay in them unseen. The songs' own files are never changed.

With any of the switches for tests a real iPod is neither shown nor written to (`ipod::only_pretend`): only `--ipod`
folders and folders with a letter given by `subst`.

"Play next" and "Add to queue" in the menu of the right button (`app/src/ui/menu.rs`, also on the menu key and Shift+F10)
put songs after the present one, before the rest of the list; there is no page yet that shows what waits.

Known gaps of the player: Opus and WMA files aren't played; AAC (.m4a) begins with 23 ms of silence, so two of them
don't join without a gap; a jump in an Ogg Vorbis file lands 23 ms off. Text is drawn by Windows (`app/src/text.rs`);
Linux needs its own version of that file and of `once.rs`.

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
- Copied songs keep all their artists, the album's artist and the disc's number. The C# app writes the first artist only.
- After a save the file is compared with what was to be written, besides the checks the C# app makes.
