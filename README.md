# Mixtape in Rust

An attempt at Mixtape's next version, beside the C# app, which stays the real one and isn't touched by anything here.

| Part | State |
|---|---|
| 1. The iPod's database: read, edit, sign, save safely, play counts | done, the same as the C# app byte for byte |
| 2. Finding and identifying iPods, copying songs, tags, artwork | - |
| 3. The player | plays without gaps, finds its way back when the sound output goes; no crossfade, levelling or equalizer yet |
| 4. The window | a first, simple one: the music folder, albums, artists, search, the player |

    cargo build --release                                  target\release\mixtape-cli.exe
    cargo build --release -p mixtape-app                   target\release\mixtape-rust.exe, the window
    cargo test --workspace --profile quick                 all tests; the player's with a pretend sound card
    cargo run -p mixtape-player --profile quick --example try -- files <song.wav> <the same in other formats...>
    dotnet build compare\compare.csproj -c Release         the C# side; needs ..\Mixtape-phone built (or -p:AppDir=...)
    python -I compare\run.py <iTunesDB>                    both side by side: random edits, signatures, damaged files

`mixtape-cli` only reads: every edit it makes is to a copy in memory.

The window keeps its settings and the list of songs in `%APPDATA%\Mixtape-rust`. On its first start it reads the music
folder, the volume and shuffle from the C# app's settings; it never writes there. If it ever stops by itself, the reason
is in `crash.txt` beside its settings. For tests: `--data-dir`, `--folder`, `--away` and `--render` (see `app/src/main.rs`).

Known gaps of the player: Opus and WMA files aren't played; AAC (.m4a) begins with 23 ms of silence, so two of them
don't join without a gap; a jump in an Ogg Vorbis file lands 23 ms off. Text is drawn by Windows (`app/src/text.rs`);
Linux needs its own version of that file and of `once.rs`.

## Where it differs from the C# app on purpose

- A chunk with a length of zero ends the list it is in, with a warning. The C# app reads the same one again and again,
  as often as the list says it has members.
- A signature is refused when the database's header has no room for it. The C# app would write it over what follows.
- After a save the file is compared with what was to be written, besides the checks the C# app makes.
