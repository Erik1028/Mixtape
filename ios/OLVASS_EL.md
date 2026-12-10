# Mixtape iPhone-app (natív, .ipa)

A PC-s Mixtape telefonos testvére: natív SwiftUI zenelejátszó egy **saját, helyi könyvtárral** a
telefonon („mint a Winamp”). Nem kell hozzá se PC, se iTunes, se Apple Music.

## Mit tud
- **Könyvtár:** dalok, albumok, előadók, lejátszási listák, keresés. A címkéket (cím, előadó,
  album, év, sorszám, borító) a fájlokból olvassa; ha nincs címke, a fájlnévből
  („07 - Előadó - Cím.mp3”).
- **Behúzás:** fájlok vagy egész mappák a fájlválasztóból, vagy a
  **Fájlok** appban a *Mixtape* mappába másolva — a következő indításkor / előtérbe kerüléskor
  felveszi őket. A dalok a `Documents/Music` mappába kerülnek, így a Fájlok appban és USB-n is
  látszanak. „Megnyitás ebben: Mixtape” is működik hangfájlokra. MP3, AAC/M4A, ALAC, FLAC, WAV,
  AIFF, CAF, Opus.
- **Két külső:** a modern **Liquid Glass** (iOS 26-on valódi `glassEffect`, régebbin homályos
  anyag), és a **retro**, Win95-ös kinézet (szürke keretek, LCD, fehér lista navy kijelöléssel) —
  ugyanaz, mint a PC-s Mixtape Windows 95 skinje.
- **Lejátszás:** teljes képernyős Now Playing, Up Next sor (következőnek / a sor végére,
  átrendezés), keverés, ismétlés, **10 sávos EQ** presetekkel és előerősítéssel, **spektrum**
  analizátor, értékelés, lejátszásszámláló.
- **Háttérben is szól**, a zárolt képernyőn és a Vezérlőközpontban működnek a gombok
  (lock-screen vezérlők).

## Fordítás
Windowson nem fordítható. A `.github/workflows/ios.yml` a GitHub egyik macOS-gépén (Xcode 26)
generálja a projektet (`ios/project.yml`, XcodeGen) és aláíratlan `Mixtape.ipa`-t épít
(artifact: **Mixtape-ipa**); a LiveContainer telepítéskor aláírja. iOS 15 a minimum.
Bundle ID: `mixtape.phone.app`.

A második job (simulator) szimulátorra is lefordítja, a `ios/tools/make_test_music.py`-jal
készít egy kitalált tesztkönyvtárat (szintetizált dalok 4 albumon, AAC + FLAC + egy címke nélküli
WAV, generált borítókkal), bemásolja az app `Documents/Music` mappájába, és minden képernyőről
képet csinál mindkét külsővel (artifact: **simulator-screenshots**, benne a `library.json` és az
app naplója is).

## App-ikon
`python ios/tools/make_ios_icon.py` (csak Pillow kell) — a PC-s app saját jele (`make-icon.ps1`:
türkiz színátmenetes csempe, sötét kazetta világos címkecsíkkal és türkiz pöttyel, két orsó)
Pillow-ra átírva, 4096 px-en rajzolva és lekicsinyítve. Az ikon teljes kitöltésű (az iOS maga
kerekíti), a `Logo` (288 px) megtartja a kerek sarkokat.

## Teszt-indítási argumentumok (csak a CI használja)
- `-mixScreen <név>` — egy képernyőt nyit meg: `songs`, `albums`, `album`, `artists`, `artist`,
  `playlists`, `playlist`, `search`, `nowplaying`, `queue`, `eq`, `settings`
- `-mixLook glass|retro` — a külső, csak erre a futásra (nem menti el)
- `-mixPlay 1` — elindítja az első albumot (0:47-től)
- `-mixSpectrumDemo 1` — kitalált, mozgó spektrum (a CI-gépnek nincs hangkimenete)
- `-mixSeedPlaylist 1` — ha nincs lista, csinál kettőt („Road Trip”, „Late Night”)
