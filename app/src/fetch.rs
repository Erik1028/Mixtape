//! Songs of an iPod into the music folder of this computer, by artist and album. The iPod is only read.
//!
//! A file on an iPod often says less, or something older, than the iPod's list: then the copy is told what the list says.
//! That happens to a second copy, and only if all of its sound is still the same is it the one that is kept.

use crate::copy::{Copying, Order, Outcome, Temp, Told};
use crate::library::Track;
use crate::words::{say, t};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{FileType, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt};
use mixtape_player::decode::same_sound;
use mixtape_player::guard::guarded;
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// So much stays free on this computer.
pub const SPARE: u64 = 300_000_000;

/// Longer paths than this are a trouble for many programs.
const LONGEST: usize = 250;

/// `root` is the iPod, `folder` where the songs go.
pub fn start(root: PathBuf, folder: PathBuf, order: Order, tell: impl Fn(Told) + Send + 'static) -> Copying {
    Copying::run(move |stop, tell| fetch(&root, &folder, &order.songs, &|| !stop.load(Relaxed), tell), tell)
}

/// Why a song isn't here.
enum Why {
    Stopped,
    /// This one can't be; maybe the next one.
    Song(String),
    /// Nor can any other.
    All(String),
}

fn fetch(root: &Path, folder: &Path, songs: &[Arc<Track>], go_on: &dyn Fn() -> bool, tell: &dyn Fn(Told)) -> Outcome {
    let mut outcome = Outcome::default();
    // Not a song to anybody until it is whole. What a crash has left is written over and deleted the next time.
    let parts = ["Mixtape copying.part", "Mixtape copying 2.part"].map(|name| Temp(folder.join(name)));
    for (i, song) in songs.iter().enumerate() {
        tell(Told::At(i, song.title.clone()));
        let why = match one(song, folder, &parts, go_on) {
            Ok((file, is_new)) => {
                *(if is_new { &mut outcome.copied } else { &mut outcome.there }) += 1;
                outcome.made.insert(song.path.clone(), file);
                continue;
            }
            Err(why) => why,
        };
        match why {
            Why::Stopped => outcome.stopped = true,
            Why::All(why) => outcome.trouble = Some(why),
            Why::Song(_) if !root.join("iPod_Control").is_dir() => outcome.trouble = Some(t("The iPod was disconnected").into()),
            Why::Song(why) => {
                outcome.failed.push((song.title.clone(), why));
                continue;
            }
        }
        break;
    }
    outcome
}

/// Where it is now, and whether it wasn't there before.
fn one(song: &Track, folder: &Path, [part, told]: &[Temp; 2], go_on: &dyn Fn() -> bool) -> Result<(PathBuf, bool), Why> {
    take(&song.path, &part.0, go_on)?;
    let ending = song.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (names, is_told) = tell_it(song, &ending, &part.0, &told.0);
    let (file, is_new) = put(if is_told { &told.0 } else { &part.0 }, folder, &names, &ending).map_err(|e| if e.kind() == ErrorKind::InvalidFilename { Why::Song(e.to_string()) } else { write_error(e) })?;
    Ok((as_written(&file, folder), is_new))
}

/// A path as the disk has it. Big letters and small ones are the same to Windows, but not to a playlist here, which finds
/// its songs by the paths that reading the folder gives.
fn as_written(file: &Path, folder: &Path) -> PathBuf {
    let rest = || Some(std::fs::canonicalize(file).ok()?.strip_prefix(std::fs::canonicalize(folder).ok()?).ok()?.to_path_buf());
    rest().map_or_else(|| file.into(), |rest| folder.join(rest))
}

/// Copy a file as it is.
fn take(from: &Path, to: &Path, go_on: &dyn Fn() -> bool) -> Result<(), Why> {
    let read_error = |e: std::io::Error| Why::Song(if e.kind() == ErrorKind::NotFound { t("its file isn't there any more").into() } else { say!("its file can't be read: {}", e) });
    let mut from = File::open(from).map_err(read_error)?;
    let mut to = patiently(|| File::create(to)).map_err(write_error)?;
    let (mut part, mut all) = (vec![0; 1 << 20], 0);
    loop {
        if !go_on() {
            return Err(Why::Stopped);
        }
        let n = from.read(&mut part).map_err(read_error)?;
        if n == 0 {
            break;
        }
        to.write_all(&part[..n]).map_err(write_error)?;
        all += n;
    }
    if all == 0 {
        return Err(Why::Song(t("its file on the iPod is empty").into()));
    }
    // Somebody may delete the other one soon.
    to.sync_all().map_err(write_error)
}

fn write_error(e: std::io::Error) -> Why {
    Why::All(match e.kind() {
        ErrorKind::StorageFull => t("There is no room left on this computer").into(),
        ErrorKind::NotFound => t("The music folder isn't there any more").into(),
        _ => say!("The music folder can't be written to: {}", e),
    })
}

/// What its folders and its file are called after.
#[derive(Debug, Default, PartialEq)]
struct Names {
    artist: String,
    album: String,
    title: String,
    track: u32,
    disc: u32,
}

/// What the iPod's list says of a song, and where that isn't what its file says, a second copy that says the same.
/// True if there is one, and it sounds the same to the last bit.
fn tell_it(song: &Track, ending: &str, part: &Path, told: &Path) -> (Names, bool) {
    let stem = song.path.file_stem().unwrap_or_default().to_string_lossy();
    let file = FileType::from_ext(ending).and_then(|kind| {
        let file = File::open(part).ok()?;
        // By what is in it, if that can be told.
        guarded(|| Probe::new(std::io::BufReader::new(file)).set_file_type(kind).options(ParseOptions::new()).guess_file_type().ok()?.read().ok()).flatten()
    });
    let kind = file.as_ref().map(|f| f.primary_tag_type());
    let tag = file.as_ref().and_then(|f| f.primary_tag().or(f.first_tag()));
    let text = |s: Option<&str>| s.unwrap_or_default().trim().to_string();
    let of = |key: ItemKey| text(tag.and_then(|t| t.get_string(key)));
    let number = |n: Option<u32>| n.unwrap_or(0);
    let is = |key: ItemKey| match key {
        // As the library reads them.
        ItemKey::TrackTitle => text(tag.and_then(|t| t.title()).as_deref()),
        ItemKey::TrackArtist => text(tag.and_then(|t| t.artist()).as_deref()),
        ItemKey::AlbumTitle => text(tag.and_then(|t| t.album()).as_deref()),
        ItemKey::Genre => text(tag.and_then(|t| t.genre()).as_deref()),
        key => of(key),
    };
    // A song of its folder "Music" says all there is to say itself.
    let more = song.more.as_deref();
    let listed = |s: &str| if more.is_some() { s.trim().to_string() } else { String::new() };
    // Without a title in the list it is called after its file, and that is called anything.
    let title = if song.title == stem { String::new() } else { listed(&song.title) };
    let texts = [
        (ItemKey::TrackTitle, title),
        (ItemKey::TrackArtist, listed(&song.artist)),
        (ItemKey::AlbumTitle, listed(&song.album)),
        (ItemKey::AlbumArtist, more.map(|m| m.album_artist.clone()).unwrap_or_default()),
        (ItemKey::Genre, more.map(|m| m.genre.clone()).unwrap_or_default()),
        (ItemKey::Composer, more.map(|m| m.composer.clone()).unwrap_or_default()),
    ];
    let (track, disc, year) = more.map_or((0, 0, 0), |m| (m.track, m.disc, m.year));
    let new: Vec<_> = texts.iter().filter(|(key, says)| !says.is_empty() && !says_that(&is(*key), says, *key)).collect();
    let was = (number(tag.and_then(|t| t.track())), tag.and_then(|t| t.disk()).unwrap_or(1), tag.and_then(|t| t.date()).map_or(0, |d| d.year as u32));
    let new_track = Some(track).filter(|n| *n > 0 && *n != was.0);
    let new_disc = Some(disc).filter(|n| *n > 0 && *n != was.1);
    let new_year = Some(year).filter(|n| (1..=9999).contains(n) && *n != was.2);

    let either = |n: usize| if texts[n].1.is_empty() { is(texts[n].0) } else { texts[n].1.clone() };
    let first = |all: [String; 3]| all.into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let names = Names {
        artist: first([either(3), either(1), "Unknown Artist".into()]),
        album: first([either(2), "Unknown Album".into(), String::new()]),
        title: first([either(0), stem.to_string(), "Unknown".into()]),
        track: if track > 0 { track } else { was.0 },
        disc: if disc > 0 { disc } else { was.1 },
    };

    let Some(kind) = kind.filter(|_| !new.is_empty() || new_track.or(new_disc).or(new_year).is_some()) else { return (names, false) };
    let mut tag = tag.cloned().unwrap_or_else(|| Tag::new(kind));
    if tag.tag_type() != kind {
        tag.re_map(kind);
    }
    for (key, says) in new {
        tag.insert_text(*key, says.clone());
    }
    new_track.into_iter().for_each(|n| tag.set_track(n));
    new_disc.into_iter().for_each(|n| tag.set_disk(n));
    new_year.into_iter().for_each(|n| tag.set_date(Timestamp { year: n as u16, ..Timestamp::default() }));
    let write = || {
        std::fs::copy(part, told).ok()?;
        let mut file = File::options().read(true).write(true).open(told).ok()?;
        // Version 2.3 of these tags is what most programs know, Windows' own too.
        tag.save_to(&mut file, WriteOptions::new().use_id3v23(true)).ok()?;
        file.sync_all().ok()?;
        same_sound(part, told).ok()
    };
    // Whatever another program does with a new file, it is soon done with it.
    let is_good = (0..4).any(|i| {
        std::thread::sleep(Duration::from_millis(i * 100));
        guarded(write).flatten().unwrap_or(false)
    });
    (names, is_good)
}

/// The file says what the list says, or that and more: some programs give an iPod only the first of several artists.
fn says_that(file: &str, list: &str, key: ItemKey) -> bool {
    let is_artist = matches!(key, ItemKey::TrackArtist | ItemKey::AlbumArtist);
    file == list || is_artist && file.split([';', ',', '/', '&']).next().is_some_and(|first| first.trim() == list)
}

/// Give a file its name and place; never over another one. If one with the very same sound has the name already, that is
/// it.
fn put(part: &Path, folder: &Path, names: &Names, ending: &str) -> std::io::Result<(PathBuf, bool)> {
    let folder = folder.join(safe(&names.artist, 60)).join(safe(&names.album, 80));
    let number = match (names.disc, names.track) {
        (_, 0) => String::new(),
        (0 | 1, n) => format!("{n:02} "),
        (disc, n) => format!("{disc}-{n:02} "),
    };
    let room = LONGEST.saturating_sub(folder.as_os_str().len() + ending.len() + " (99).".len() + 1);
    let name = safe(&format!("{number}{}", names.title), room.clamp(30, 120));
    let dot = if ending.is_empty() { "" } else { "." };
    for n in 1..1000 {
        let file = folder.join(if n == 1 { format!("{name}{dot}{ending}") } else { format!("{name} ({n}){dot}{ending}") });
        match std::fs::symlink_metadata(&file) {
            Ok(there) if there.is_file() && (same_sound(part, &file).unwrap_or(false) || are_same(part, &file).unwrap_or(false)) => return Ok((file, false)),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {
                std::fs::create_dir_all(&folder)?;
                patiently(|| std::fs::rename(part, &file))?;
                // Of some names Windows says that it is done, and there is nothing.
                return if file.is_file() { Ok((file, true)) } else { Err(ErrorKind::InvalidFilename.into()) };
            }
            Err(e) => return Err(e),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// A virus scanner, or whatever makes a list of all files, may hold a new one for a moment.
fn patiently<T>(go: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut left = 20;
    loop {
        match go() {
            Err(e) if left > 0 && (e.kind() == ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33))) => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
        left -= 1;
    }
}

/// Two files, byte for byte.
fn are_same(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; 1 << 18], vec![0; 1 << 18]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        match b.read_exact(&mut y[..n]) {
            Ok(()) if x[..n] == y[..n] => {}
            Err(e) if e.kind() != ErrorKind::UnexpectedEof => return Err(e),
            _ => return Ok(false),
        }
    }
}

/// As the name of a file or a folder, no longer than so many letters.
fn safe(name: &str, most: usize) -> String {
    let (mut long, mut bytes) = (0, 0);
    let fits = |c: &char| {
        (long, bytes) = (long + c.len_utf16(), bytes + c.len_utf8());
        // Linux counts bytes, and has room for 255 of them.
        long <= most && (cfg!(windows) || bytes <= 2 * most)
    };
    let letters = name.trim().chars().map(|c| if c < ' ' || c == '\u{7f}' || "<>:\"/\\|?*".contains(c) { '_' } else { c });
    let name: String = letters.take_while(fits).collect();
    let name = name.trim_end_matches(['.', ' ']);
    // Names that Windows keeps for itself, whatever follows after a dot.
    let first = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let of_device = |n: &str| ["COM", "LPT"].iter().any(|d| n.strip_prefix(d).is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")));
    match () {
        () if name.is_empty() => "_".into(),
        () if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&first.as_str()) || of_device(&first) => format!("_{name}"),
        // Such files are left out when the folder is read: they are what Macs leave behind.
        () if name.starts_with("._") => format!("_{name}"),
        () => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copy::tests::wav;
    use crate::library::More;

    #[test]
    fn names_that_windows_takes() {
        let all = [("AC/DC", "AC_DC"), ("  What?  ", "What_"), ("...", "_"), ("", "_"), ("Etc...", "Etc"), ("con", "_con"), ("NUL.txt", "_NUL.txt"), ("Com1", "_Com1"), ("COM10", "COM10"), ("Lpt¹.a", "_Lpt¹.a"), ("CONcrete", "CONcrete"), ("a\u{1}b\u{7f}", "a_b_"), ("._x", "_._x"), ("...And", "...And"), ("Árvíztűrő: ♥", "Árvíztűrő_ ♥")];
        all.iter().for_each(|(name, good)| assert_eq!(safe(name, 60), *good));
        // Long ones, cut between two letters; what is left may end in a space.
        assert_eq!((safe(&"á".repeat(200), 60).chars().count(), safe("🎵🎵🎵", 5).as_str(), safe("abc def", 4).as_str()), (60, "🎵🎵", "abc"));
        // The longest name still has room on Linux for a number and an ending.
        assert!(cfg!(windows) || safe(&"語".repeat(200), 120).len() == 240);
    }

    #[test]
    fn who_says_more() {
        use ItemKey::{TrackArtist as A, TrackTitle as T};
        assert!(says_that("A; B", "A", A) && says_that("A", "A", A) && !says_that("A; B", "B", A) && !says_that("AB", "A", A) && !says_that("A/B", "A", T) && !says_that("", "A", A));
    }

    fn song(path: PathBuf, title: &str, artist: &str, album: &str, more: Option<More>) -> Arc<Track> {
        let mut t = Track::named(title, artist, album);
        (t.path, t.more) = (path, more.map(Box::new));
        Arc::new(t)
    }

    fn under(folder: &Path) -> Vec<String> {
        let mut open = vec![folder.to_path_buf()];
        let mut all = vec![];
        while let Some(f) = open.pop() {
            for e in std::fs::read_dir(f).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() { open.push(e) } else { all.push(e.strip_prefix(folder).unwrap().to_string_lossy().replace('\\', "/")) }
            }
        }
        all.sort();
        all
    }

    #[test]
    fn songs_come_by_artist_and_album_and_say_what_the_list_says() {
        let base = std::env::temp_dir().join(format!("mixtape-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (root, music) = (base.join("ipod"), base.join("music"));
        let on_it = root.join("iPod_Control/Music/F00");
        std::fs::create_dir_all(&on_it).unwrap();
        std::fs::create_dir_all(&music).unwrap();
        // The same length, but another sound: only the rate tells them apart.
        [("AAAA.wav", 44100), ("BBBB.WAV", 44100), ("CCCC.wav", 22050), ("DDDD.wav", 32000)].iter().for_each(|(name, rate)| wav(&on_it.join(name), *rate, 2));
        std::fs::write(on_it.join("EEEE.wav"), "").unwrap();
        std::fs::write(on_it.join("FFFF.xyz"), "not a song at all").unwrap();
        let more = |track, disc, album_artist: &str| Some(More { track, disc, year: 1974, genre: "Rock".into(), composer: "Šimić".into(), album_artist: album_artist.into(), ..More::default() });
        let songs = vec![
            song(on_it.join("AAAA.wav"), "Gyöngyhajú lány?", "Omega; Más", "10000 lépés", more(3, 1, "Omega")),
            song(on_it.join("BBBB.WAV"), "Gyöngyhajú lány?", "Omega; Más", "10000 lépés", more(3, 1, "Omega")),
            song(on_it.join("CCCC.wav"), "Gyöngyhajú lány?", "Omega; Más", "10000 lépés", more(3, 1, "Omega")),
            song(on_it.join("DDDD.wav"), "Two", "X", "", more(4, 2, "")),
            song(on_it.join("EEEE.wav"), "Empty", "X", "", more(0, 0, "")),
            song(on_it.join("FFFF.xyz"), "FFFF", "", "", more(0, 0, "")),
            song(on_it.join("GGGG.wav"), "Gone", "X", "", more(0, 0, "")),
        ];
        let before: Vec<_> = under(&root).iter().map(|f| std::fs::read(root.join(f)).unwrap()).collect();
        let told = std::cell::RefCell::new(vec![]);
        let tell = |t: Told| if let Told::At(i, title) = t { told.borrow_mut().push((i, title)) };
        let all = fetch(&root, &music, &songs, &|| true, &tell);
        // The second has the same sound and says the same, so it is the same file. The third isn't.
        assert_eq!((all.copied, all.there, all.stopped, all.trouble), (4, 1, false, None));
        assert_eq!(all.failed.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Empty", "Gone"]);
        let files = ["Omega/10000 lépés/03 Gyöngyhajú lány_ (2).wav", "Omega/10000 lépés/03 Gyöngyhajú lány_.wav", "Unknown Artist/Unknown Album/FFFF.xyz", "X/Unknown Album/2-04 Two.wav"];
        assert_eq!(under(&music), files);
        assert_eq!(all.made[&songs[1].path], music.join("Omega").join("10000 lépés").join("03 Gyöngyhajú lány_.wav"));
        assert_eq!((told.borrow().len(), told.borrow()[3].clone()), (7, (3, "Two".to_string())));
        assert_eq!(under(&root).iter().map(|f| std::fs::read(root.join(f)).unwrap()).collect::<Vec<_>>(), before, "the iPod stays as it is");

        // The library finds them under the names the iPod gave them; and the next time all are there.
        let library = crate::library::scan(std::slice::from_ref(&music), &[], &|| true, &|_| {}).unwrap();
        let one = library.iter().find(|t| t.path.ends_with("03 Gyöngyhajú lány_.wav")).unwrap();
        assert_eq!((one.title.as_str(), one.artist.as_str(), one.album.as_str(), one.album_artist.as_str(), one.place), ("Gyöngyhajú lány?", "Omega; Más", "10000 lépés", "Omega", 1003));
        assert!(same_sound(&one.path, &songs[0].path).unwrap() && !same_sound(&one.path, &songs[2].path).unwrap());
        let again = fetch(&root, &music, &songs[..4], &|| true, &|_| {});
        assert_eq!((again.copied, again.there, under(&music).len()), (0, 4, 4));

        // Another list writes the names in another way; the folders stay as they are, where that is the same to the computer.
        let big = song(on_it.join("DDDD.wav"), "TWO", "x", "UNKNOWN ALBUM", more(5, 1, ""));
        let made = fetch(&root, &music, std::slice::from_ref(&big), &|| true, &|_| {}).made;
        assert_eq!(made[&big.path].strip_prefix(&music).unwrap(), Path::new(if cfg!(windows) { "X/Unknown Album/05 TWO.wav" } else { "x/UNKNOWN ALBUM/05 TWO.wav" }));
        std::fs::remove_file(&made[&big.path]).unwrap();

        // A song that says all the same itself is copied to the last bit.
        let same = song(one.path.clone(), &one.title, &one.artist, &one.album, more(3, 1, "Omega"));
        let (other, bytes) = (base.join("other"), std::fs::read(&one.path).unwrap());
        std::fs::create_dir_all(&other).unwrap();
        fetch(&root, &other, &[same], &|| true, &|_| {});
        assert!(std::fs::read(other.join("Omega/10000 lépés/03 Gyöngyhajú lány_.wav")).unwrap() == bytes);

        // Stopped: nothing half is left. Without the iPod, or the folder, it ends at once.
        std::fs::remove_dir_all(&other).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let left = std::cell::Cell::new(3);
        let stopped = fetch(&root, &other, &songs, &|| left.replace(left.get() - 1) > 0, &|_| {});
        assert_eq!((stopped.stopped, stopped.copied, under(&other).len()), (true, 1, 1));
        let gone = fetch(&base.join("away"), &other, &songs[4..], &|| true, &|_| {});
        assert_eq!((gone.trouble.as_deref(), gone.failed.len()), (Some("The iPod was disconnected"), 0));
        let nowhere = fetch(&root, &base.join("nowhere"), &songs, &|| true, &|_| {});
        assert_eq!((nowhere.trouble.as_deref(), nowhere.copied), (Some("The music folder isn't there any more"), 0));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
