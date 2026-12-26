# Mixtape in Rust

An attempt at Mixtape's next version, beside the C# app, which stays the real one and isn't touched by anything here.

| Part | State |
|---|---|
| 1. The iPod's database: read, edit, sign, save safely, play counts | done, the same as the C# app byte for byte |
| 2. Finding and identifying iPods, copying songs, tags, artwork | - |
| 3. The player: gapless, crossfade, levelling, equalizer | - |
| 4. The window | - |

    cargo build --release                                  target\release\mixtape-cli.exe
    cargo test                                             saving, refusals, play counts
    dotnet build compare\compare.csproj -c Release         the C# side; needs ..\Mixtape-phone built (or -p:AppDir=...)
    python -I compare\run.py <iTunesDB>                    both side by side: random edits, signatures, damaged files

`mixtape-cli` only reads: every edit it makes is to a copy in memory.

## Where it differs from the C# app on purpose

- A chunk with a length of zero ends the list it is in, with a warning. The C# app reads the same one again and again,
  as often as the list says it has members.
- A signature is refused when the database's header has no room for it. The C# app would write it over what follows.
- After a save the file is compared with what was to be written, besides the checks the C# app makes.
