//! The engine from the command line. It never writes to an iPod: it reads the database it is given, and all it changes
//! is a copy in memory. `fuzz`, `edits` and `sign` print what `compare/` prints for the C# app, line for line.

use mixtape_core::artwork::Picture;
use mixtape_core::device::{Device, System};
use mixtape_core::edit::{Cover, Database, NewTrack, TrackEdit};
use mixtape_core::pictures::{Of, Pictures, Whose, fitted};
use mixtape_core::play_counts::{self, Entry};
use mixtape_core::read::Library;
use mixtape_core::{mac_time, sign};
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["list", db] => list(db),
        ["dump", db] => read(db).and_then(|b| say(&dump(&Library::read(&b)?))),
        ["check", db] => check(db),
        ["fuzz", db, seed, count] => fuzz(db, number(seed), number(count)),
        ["edits", db, seed, count] => edits(db, number(seed), number(count)),
        ["sign", db, seed, count] => signatures(db, number(seed), number(count)),
        ["ipods", folder] => ipods(folder),
        ["bench", db, songs] => bench(db, number(songs)),
        ["films", ref files @ ..] => {
            for file in files {
                println!("{file}: {:?}", mixtape_core::film::look(Path::new(file)));
            }
            Ok(())
        }
        ["pictures", root, of, what, ref with @ ..] => pictures(Path::new(root), of, what, with),
        _ => {
            eprintln!("mixtape-cli list|dump|check <iTunesDB>\nmixtape-cli fuzz|edits|sign <iTunesDB> <seed> <count>\nmixtape-cli bench <iTunesDB> <songs>\nmixtape-cli ipods <a folder with folders like iPods, or a drive>\nmixtape-cli pictures <a folder like an iPod> photos|songs add <width>x<height>... | delete <number>... | list\nmixtape-cli films <video>...");
            std::process::exit(2);
        }
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

type Done<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn read(path: &str) -> Done<Vec<u8>> {
    Ok(std::fs::read(path)?)
}

fn say(text: &str) -> Done {
    std::io::stdout().lock().write_all(text.as_bytes())?;
    Ok(())
}

fn number(text: &str) -> u64 {
    text.parse().unwrap_or_else(|_| panic!("not a number: {text}"))
}

fn list(path: &str) -> Done {
    let lib = Library::read(&read(path)?)?;
    let mut out = String::new();
    for t in &lib.tracks {
        let text = |s: &Option<String>| s.clone().unwrap_or_default();
        writeln!(out, "{}  {}  {}  {}:{:02}", text(&t.artist), text(&t.album), text(&t.title), t.length_ms / 60_000, t.length_ms / 1000 % 60)?;
    }
    for p in &lib.playlists {
        writeln!(out, "[{}] {} songs", p.name, p.tracks.len())?;
    }
    writeln!(out, "{} songs, {} playlists, {} warnings", lib.tracks.len(), lib.playlists.len(), lib.warnings.len())?;
    say(&out)
}

/// Does it come back byte for byte?
fn check(path: &str) -> Done {
    let data = read(path)?;
    if Database::parse(&data)?.to_bytes()? != data {
        return Err("DIFFERENT after reading and writing".into());
    }
    say(&format!("the same {} bytes after reading and writing\n", data.len()))
}

// ---- the same as in compare/Program.cs ----

/// What each of the folders is, or the drive itself.
fn ipods(folder: &str) -> Done {
    let mut roots: Vec<_> = std::fs::read_dir(folder)?.map(|f| Ok(f?.path())).collect::<Done<_>>()?;
    roots.sort();
    if roots.iter().any(|r| r.ends_with("iPod_Control")) {
        roots = vec![folder.into()];
    }
    let mut out = String::new();
    for root in roots {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        let Some(d) = Device::find(&root, 0) else {
            writeln!(out, "{name} no")?;
            continue;
        };
        let text = |s: Option<&str>| s.unwrap_or("~").to_string();
        let matches = d.signature_matches.map_or("~".into(), |m| m.to_string());
        let system = System::find(&root).name().unwrap_or("Apple".into());
        writeln!(out, "{name}|{:?}|{}|{}|{}|{}|{}|{:?}|{matches}|{system}", d.generation, text(d.model), text(d.known_by), text(d.model_number.as_deref()),
            text(d.serial.as_deref()), text(d.guid.as_deref()), d.scheme)?;
    }
    say(&out)
}

/// Pictures of one colour onto a folder like an iPod, never a drive; as in compare/pictures/Program.cs.
fn pictures(root: &Path, of: &str, what: &str, with: &[&str]) -> Done {
    if std::path::absolute(root)?.parent().is_none() {
        return Err("a drive".into());
    }
    let device = Device::find(root, 0).ok_or("no iPod")?;
    let of = if of == "photos" { Of::Photos } else { Of::Songs };
    let mut all = Pictures::open(root, of, device.generation)?;
    let mut out = String::new();
    match what {
        "add" => {
            for size in with {
                let (width, height) = size.split_once('x').map(|(w, h)| (number(w) as u32, number(h) as u32)).ok_or("no size")?;
                let ready: Vec<_> = all.sizes().iter().map(|s| {
                    let (width, height) = fitted(*s, width, height);
                    Picture { width, height, rgb: [200, 100, 50].repeat((width * height) as usize) }
                }).collect();
                let own = width as u64 * 1000 + height as u64;
                let (id, bytes) = all.add(&ready, if of == Of::Photos { Whose::Taken(1_800_000_000) } else { Whose::Song(own) }, own)?;
                if of == Of::Songs {
                    writeln!(out, "{id} {bytes}")?;
                }
            }
            all.save()?;
        }
        "delete" => {
            all.remove(&with.iter().map(|n| number(n) as u32).collect());
            all.save()?;
        }
        "tidy" => all.tidy()?,
        _ => all.list().iter().for_each(|p| out += &format!("{}: {}\n", p.id, all.where_is(p.id))),
    }
    say(&out)
}

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn u32(&mut self) -> u32 {
        self.next() as u32
    }
}

fn digest(bytes: &[u8]) -> String {
    Sha1::digest(bytes)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn dump(lib: &Library) -> String {
    let escape = |s: &str| s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r");
    let text = |s: &Option<String>| s.as_ref().map_or("~".into(), |s| format!("={}", escape(s)));
    let time = |mac| mac_time::to_unix(mac).map_or("~".into(), |t| t.to_string());
    let mut out = format!("db\t{}\t{}\t{}\n", lib.version, lib.header_len, lib.pid);
    for w in &lib.warnings {
        writeln!(out, "w\t{}", escape(w)).unwrap();
    }
    for t in &lib.tracks {
        let texts = [&t.title, &t.artist, &t.album, &t.album_artist, &t.genre, &t.composer, &t.comment, &t.file_type, &t.location];
        let numbers = [
            t.file_size, t.length_ms, t.track_number, t.total_tracks, t.disc_number, t.total_discs, t.year, t.bitrate, t.sample_rate,
            t.play_count, t.rating as u32, t.media_type,
        ];
        write!(out, "t\t{}\t{}", t.id, t.dbid).unwrap();
        texts.iter().for_each(|s| write!(out, "\t{}", text(s)).unwrap());
        numbers.iter().for_each(|n| write!(out, "\t{n}").unwrap());
        writeln!(out, "\t{}\t{}\t{}", time(t.added), time(t.last_played), t.has_lyrics as u8).unwrap();
    }
    for p in &lib.playlists {
        let ids: Vec<String> = p.tracks.iter().map(u32::to_string).collect();
        writeln!(out, "p\t{}\t{}\t{}\t{}\t{}\t{}", escape(&p.name), p.pid, p.is_master as u8, p.is_podcast as u8, p.sort_order, ids.join(",")).unwrap();
    }
    out
}

/// Damage a copy of the database in `count` ways: do both read, refuse and write it alike?
fn fuzz(path: &str, seed: u64, count: u64) -> Done {
    let good = read(path)?;
    let chunks: Vec<usize> =
        (0..good.len() - 4).filter(|&i| good[i..].starts_with(b"mh") && good[i + 2].is_ascii_lowercase() && good[i + 3].is_ascii_lowercase()).collect();
    let mut out = String::new();
    for case in seed..seed + count {
        let b = damaged(&good, &chunks, &mut Dice(case));
        let shown = Library::read(&b).map_or("E".into(), |l| digest(dump(&l).as_bytes()));
        let written = Database::parse(&b).and_then(|d| d.to_bytes()).map_or("E".into(), |b| digest(&b));
        writeln!(out, "{case} {shown} {written}")?;
    }
    say(&out)
}

fn damaged(good: &[u8], chunks: &[usize], dice: &mut Dice) -> Vec<u8> {
    let mut b = good.to_vec();
    for _ in 0..1 + dice.below(3) {
        match dice.below(10) {
            0..=5 => {
                let at = chunks[dice.below(chunks.len())] + [0, 4, 8, 12, 16, 20, 24, 28][dice.below(8)];
                let (kind, any) = (dice.below(9), dice.u32());
                if at + 4 <= b.len() {
                    let old = u32::from_le_bytes(b[at..at + 4].try_into().expect("4 bytes"));
                    let values = [0, 1, u32::MAX, 0x7FFF_FFFF, 0x8000_0000, old.wrapping_add(1), old.wrapping_sub(1), any % 4096, any];
                    b[at..at + 4].copy_from_slice(&values[kind].to_le_bytes());
                }
            }
            6 | 7 => {
                let (at, value) = (dice.next(), dice.next() as u8);
                if !b.is_empty() {
                    let at = (at % b.len() as u64) as usize;
                    b[at] = value;
                }
            }
            8 => b.truncate(dice.below(good.len() + 1)),
            _ => {
                let (at, len) = (dice.below(good.len()), 1 + dice.below(64));
                for x in b.iter_mut().skip(at).take(len) {
                    *x = 0;
                }
            }
        }
    }
    b
}

const LONG: &str = "Egy nagyon hosszú cím, amely sehol sem fér ki, és amelyben ékezetes betűk is vannak: árvíztűrő tükörfúrógép";
const TEXTS: [&str; 8] = ["", "Dal", "Árvíztűrő tükörfúrógép", "日本語のタイトル", "🎧 mix", "Tab\tés\nsor", LONG, "A Moment Apart"];

/// `count` random edits, one on top of the other: the database after each.
fn edits(path: &str, seed: u64, count: u64) -> Done {
    let mut db = Database::parse(&read(path)?)?;
    let mut dice = Dice(seed);
    let mut out = String::new();
    for i in 0..count {
        let lib = Library::read(&db.to_bytes()?)?;
        let d = &mut dice;
        let kind = d.below(16);
        // A song and a playlist; now and then one that isn't there.
        let (song, list, stray) = (d.next() as usize, d.next() as usize, d.below(12));
        let id = if stray == 0 || lib.tracks.is_empty() { 0xDEAD_BEEF } else { lib.tracks[song % lib.tracks.len()].id };
        let list = lib.playlists.get(list % lib.playlists.len().max(1));
        let pid = if stray == 1 { 0 } else { list.map_or(0, |p| p.pid) };
        let done = match kind {
            0 | 1 => {
                let text: Vec<&str> = (0..5).map(|_| TEXTS[d.below(8)]).collect();
                let n: Vec<u32> = (0..8).map(|_| d.u32() % 90_000).collect();
                let (dbid, added) = (d.next(), d.u32() | 1);
                let (is_mp3, media_type) = (d.below(2) == 1, [1, 2, 0x20, 0x40, 0][d.below(5)]);
                let (has_lyrics, cover) = (d.below(2) == 1, d.below(2) == 1);
                let id = db.free_track_id().ok_or("no id left")?;
                db.add_track(&NewTrack {
                    id, dbid, title: text[0], artist: text[1], album: text[2], genre: text[3], file_type: text[4],
                    location: ":iPod_Control:Music:F07:ÁBCD.mp3", file_size: n[0], length_ms: n[1], bitrate: n[2], sample_rate: n[3] % 65_536,
                    year: n[4], track_number: n[5], total_tracks: n[6], is_mp3, media_type, added, has_lyrics,
                    cover: cover.then_some(Cover { image_id: n[7], size: n[0] }),
                })?;
                true
            }
            2 => db.remove_tracks(&HashSet::from([id])) > 0,
            3..=6 => {
                let text: Vec<Option<&str>> = (0..7).map(|_| (d.below(8), d.below(3))).map(|(t, set)| (set == 0).then_some(TEXTS[t])).collect();
                let n: Vec<Option<u32>> = (0..7).map(|_| (d.u32() % 3000, d.below(3))).map(|(n, set)| (set == 0).then_some(n)).collect();
                let edit = TrackEdit {
                    title: text[0], artist: text[1], album: text[2], album_artist: text[3], genre: text[4], composer: text[5], comment: text[6],
                    year: n[0], track_number: n[1], total_tracks: n[2], disc_number: n[3], total_discs: n[4], play_count: n[5],
                    last_played: None,
                    rating: n[6].map(|n| (n % 6 * 20) as u8),
                };
                db.edit_track(id, &edit)
            }
            7 => {
                let (image_id, size) = (d.u32(), d.u32());
                db.set_cover(id, Cover { image_id, size })
            }
            8 => {
                let size = d.u32();
                if size.is_multiple_of(5) {
                    db.clear_covers();
                }
                db.set_lyrics(id, if size.is_multiple_of(3) { 0 } else { size })
            }
            9 => {
                let (name, pid) = (TEXTS[d.below(8)], d.next() | 1);
                db.create_playlist_as(name, pid)?;
                true
            }
            10 => db.rename_playlist(pid, TEXTS[d.below(8)]),
            11 | 12 => {
                let ids: Vec<u32> = (0..d.below(20)).map(|_| if lib.tracks.is_empty() { 7 } else { lib.tracks[d.below(lib.tracks.len())].id }).collect();
                if kind == 11 { db.add_to_playlist(pid, &ids) } else { db.set_playlist(pid, &ids) }
            }
            13 => {
                let mut ids = list.map_or(vec![], |p| p.tracks.clone());
                for i in (1..ids.len()).rev() {
                    ids.swap(i, d.below(i + 1));
                }
                ids.truncate(ids.len() - ids.len() / 5);
                if d.below(3) > 0 { db.reorder_playlist(pid, &ids) } else { ids.truncate(3); db.remove_from_playlist(pid, &ids.into_iter().collect()) }
            }
            14 => d.below(4) == 0 && db.remove_playlist(pid),
            _ => {
                let entries: Vec<Entry> = (0..db.track_count() + (stray == 2) as usize)
                    .map(|_| (d.below(4), d.below(5), d.below(6), d.below(5)))
                    .map(|(p, plays, r, stars)| Entry { plays: if p == 0 { plays as u32 } else { 0 }, last: 0, rating: if r == 0 { stars as u8 * 20 } else { 0 } })
                    .collect();
                let entries = play_counts::parse(&play_counts_file(&entries)).ok_or("not a Play Counts file")?;
                let mut shown = lib.clone();
                let changed = play_counts::show(&entries, &db, &mut shown);
                writeln!(out, "  shown {changed} {}", digest(dump(&shown).as_bytes()))?;
                play_counts::fold(&entries, &mut db)?
            }
        };
        let bytes = db.to_bytes()?;
        writeln!(out, "{i} {kind} {} {} {}", done as u8, bytes.len(), digest(&bytes))?;
    }
    writeln!(out, "{}", digest(dump(&Library::read(&db.to_bytes()?)?).as_bytes()))?;
    say(&out)
}

fn play_counts_file(entries: &[Entry]) -> Vec<u8> {
    let mut b = b"mhdp".to_vec();
    b.extend([0x60u32, 0x1C, entries.len() as u32].iter().flat_map(|n| n.to_le_bytes()));
    b.resize(0x60, 0);
    for e in entries {
        b.extend([e.plays, 0, 0, e.rating as u32, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()));
    }
    b
}

fn signatures(path: &str, seed: u64, count: u64) -> Done {
    let data = read(path)?;
    let mut out = String::new();
    for case in seed..seed + count {
        // Every fourth GUID has a zero byte, a case of its own in the key.
        let guid = Dice(case).next() & if case.is_multiple_of(4) { 0xFFFF_00FF_FFFF_FFFF } else { u64::MAX };
        let guid = format!("{guid:016X}");
        let mut signed = data.clone();
        sign::sign(&mut signed, sign::Scheme::Hash58, Some(&guid))?;
        let known = sign::matches(&signed, &guid);
        signed[0x200] ^= 1;
        writeln!(out, "{guid} {} {known:?} {:?}", digest(&signed), sign::matches(&signed, &guid))?;
    }
    say(&out)
}

/// Times on this database grown to `songs` songs.
fn bench(path: &str, songs: u64) -> Done {
    let mut db = Database::parse(&read(path)?)?;
    while (db.track_count() as u64) < songs {
        let id = db.free_track_id().ok_or("no id left")?;
        let title = format!("Song {id}");
        db.add_track(&NewTrack { id, dbid: id as u64, title: &title, artist: "Artist", album: "Album", genre: "Rock", file_type: "MPEG audio file",
            location: ":iPod_Control:Music:F07:ABCD.mp3", media_type: 1, added: 1, ..Default::default() })?;
    }
    let data = db.to_bytes()?;
    let first = Instant::now();
    let lib = Library::read(&data)?;
    let first = first.elapsed();
    let mut times = [vec![], vec![], vec![]];
    for _ in 0..15 {
        let t = Instant::now();
        std::hint::black_box(Library::read(&data)?);
        times[0].push(t.elapsed());
        let t = Instant::now();
        let db = Database::parse(&data)?;
        times[1].push(t.elapsed());
        let t = Instant::now();
        std::hint::black_box(db.to_bytes()?);
        times[2].push(t.elapsed());
    }
    let [show, open, write] = times.map(|mut t| { t.sort(); t[7].as_secs_f64() * 1000.0 });
    say(&format!("{} songs, {} bytes: first read {:.2} ms, read {show:.2} ms, open for editing {open:.2} ms, write {write:.2} ms\n",
        lib.tracks.len(), data.len(), first.as_secs_f64() * 1000.0))
}
