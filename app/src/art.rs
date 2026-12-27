//! Covers that the songs' files don't have, from the internet: from Apple's music search, and what that doesn't know,
//! from the Cover Art Archive. Only the artist and the album are sent. A wrong cover is worse than none.

use crate::library::{Track, fold};
use image::RgbaImage;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const APPLE: &str = "itunes.apple.com";
/// So long it is believed that there is none, in seconds. An empty answer is what Apple says to who asks too often, too.
const NONE: u64 = 7 * 86_400;
const EMPTY: u64 = 6 * 3600;
/// After so many failures one after the other it rests: there may be no internet.
const FAILURES: u32 = 3;
const RESTS: Duration = Duration::from_secs(60);
/// A picture isn't bigger than this, nor smaller than that.
const MOST: usize = 6 << 20;
const LEAST: usize = 1024;

/// Asks a server, whose name comes first, for something; with the most bytes that are taken.
type Ask = dyn Fn(&str, &str, usize) -> Result<(u32, Vec<u8>), String> + Send + Sync;

pub struct Art {
    folder: PathBuf,
    ask: Box<Ask>,
    /// The addresses of the covers, by [`Album::key`]; or since when there is none: "!" and the seconds since 1970, "?" if the answer was empty.
    known: Mutex<BTreeMap<String, String>>,
    /// When Apple was asked last, and the others.
    last: [Mutex<Option<Instant>>; 2],
    /// Only one looks for an address at a time: the next one may want the same.
    looking: Mutex<()>,
    /// Those that are missing may be looked for, and what was found is shown.
    allowed: AtomicBool,
    /// Some were given up that might be found later.
    gave_up: AtomicBool,
    /// The albums whose covers are wanted, and how often that failed.
    wanted: Mutex<VecDeque<(Album, u32)>>,
    bell: Condvar,
}

/// What is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    pub artist: String,
    pub name: String,
}

impl Album {
    pub fn of(song: &Track) -> Option<Album> {
        let artist = if song.album_artist.is_empty() { &song.artist } else { &song.album_artist };
        // Of what nobody has named there is no cover either.
        let is_named = |s: &str| !["", "unknown", "unknown album", "unknown artist", "ismeretlen", "ismeretlen album", "ismeretlen eloado"].contains(&fold(s.trim()).as_str());
        (is_named(&song.album) && is_named(artist)).then(|| Album { artist: artist.trim().into(), name: song.album.trim().into() })
    }

    fn key(&self) -> String {
        format!("A\u{1f}{}\u{1f}{}", fold(first(&self.artist)), fold(&self.name))
    }
}

/// "Azahriah, DESH" is found better as the first of them. With spaces around, so that "Jay-Z" stays as it is.
fn first(artist: &str) -> &str {
    let mut name = artist;
    for between in [", ", "; ", " & ", " feat. ", " feat ", " ft. ", " ft ", " vs. ", " vs "] {
        let at = name.char_indices().map(|(i, _)| i).skip(1).find(|i| name.as_bytes()[*i..].get(..between.len()).is_some_and(|s| s.eq_ignore_ascii_case(between.as_bytes())));
        name = &name[..at.unwrap_or(name.len())];
    }
    name.trim()
}

fn words(s: &str) -> BTreeSet<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// How many of their words two names share: 1 if all.
fn alike(a: &str, b: &str) -> f32 {
    let (a, b) = (words(a), words(b));
    let most = a.len().max(b.len());
    if a.is_empty() || b.is_empty() { 0.0 } else { a.intersection(&b).count() as f32 / most as f32 }
}

/// Without what shops add to a name: "(Deluxe Edition)", "[Remastered]", " - Single".
fn plain(name: &str) -> String {
    let (mut out, mut inside) = (String::new(), 0);
    for c in name.chars() {
        match c {
            '(' | '[' => inside += 1,
            ')' | ']' => inside = (inside - 1).max(0),
            c if inside == 0 => out.push(c),
            _ => {}
        }
    }
    if let Some(at) = out.rfind(" - ") && let Some("single" | "ep" | "remaster" | "remastered") = fold(&out[at + 3..]).split_whitespace().find(|w| !w.starts_with(|c: char| c.is_ascii_digit())) {
        out.truncate(at);
    }
    // It may be all that there is.
    if words(&out).is_empty() { name.into() } else { out }
}

/// Two names of an album or a song mean the same: how sure that is, or None. "Vol. 1" isn't "Vol. 2", whatever else is the same.
fn same_title(a: &str, b: &str) -> Option<f32> {
    let numbers = |s: &str| words(s).into_iter().filter(|w| w.bytes().any(|b| b.is_ascii_digit())).collect::<BTreeSet<_>>();
    let (x, y) = (plain(a), plain(b));
    let sure = alike(&x, &y);
    (sure >= 0.6 && numbers(&x) == numbers(&y)).then(|| sure + 0.1 * alike(a, b))
}

/// The same for who made it: one of them may name others, too.
fn same_artist(a: &str, b: &str) -> Option<f32> {
    let names = |s: &str| words(s).into_iter().filter(|w| w != "the").collect::<BTreeSet<_>>();
    let (x, y) = (names(first(a)), names(b));
    let all = names(a);
    let sure = alike(a, b).max(alike(first(a), b)).max(alike(first(a), first(b)));
    let is_part = !x.is_empty() && !y.is_empty() && (x.is_subset(&y) || y.is_subset(&all));
    (is_part || sure >= 0.6).then_some(sure)
}

fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The server and what comes after it.
fn parts(address: &str) -> Option<(&str, &str)> {
    let rest = address.strip_prefix("https://").or(address.strip_prefix("http://"))?;
    let at = rest.find('/')?;
    Some((&rest[..at], &rest[at..]))
}

impl Art {
    fn new(folder: PathBuf, ask: Box<Ask>) -> Art {
        let known = crate::settings::read(&folder.join("art.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Art { folder, ask, known: Mutex::new(known), last: Default::default(), looking: Mutex::default(), allowed: AtomicBool::new(false), gave_up: AtomicBool::new(false), wanted: Mutex::default(), bell: Condvar::new() }
    }

    /// One question at a time, with a pause between two: they are free services.
    fn get(&self, host: &str, path: &str) -> Result<Vec<u8>, String> {
        let (last, pause) = if host == APPLE { (&self.last[0], 300) } else { (&self.last[1], 1100) };
        let mut last = lock(last);
        if let Some(last) = *last {
            std::thread::sleep(Duration::from_millis(pause).saturating_sub(last.elapsed()));
        }
        let mut said = (self.ask)(host, path, 2 << 20);
        // MusicBrainz is often busy for a moment.
        for more in 1..3 {
            if host == APPLE || !matches!(said, Ok((503, _))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(pause * more));
            said = (self.ask)(host, path, 2 << 20);
        }
        *last = Some(Instant::now());
        match said? {
            (200, bytes) => Ok(bytes),
            // It has nothing of that name.
            (404, _) => Ok(b"{}".to_vec()),
            (number, _) => Err(format!("{host} says {number}")),
        }
    }

    fn json(&self, host: &str, path: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.get(host, path)?).map_err(|e| e.to_string())
    }

    /// Where the cover of an album or, if `song` is one, of a song is; and whether there was anything to choose from.
    fn apple(&self, artist: &str, name: &str, song: bool) -> Result<(Option<String>, bool), String> {
        let short = first(artist);
        // Of "Greatest Hits" there are too many to know whose it is.
        if short.is_empty() {
            return Ok((None, true));
        }
        let (kind, title) = if song { ("song", "trackName") } else { ("album", "collectionName") };
        let said = self.json(APPLE, &format!("/search?term={}&entity={kind}&limit=5", escaped(format!("{short} {name}").trim())))?;
        let all = said["results"].as_array().cloned().unwrap_or_default();
        let best = all.iter().filter_map(|one| {
            let (cover, by) = (one["artworkUrl100"].as_str()?, one["artistName"].as_str().unwrap_or_default());
            Some((same_title(name, one[title].as_str().unwrap_or_default())? + 0.5 * same_artist(artist, by)?, cover))
        }).reduce(|a, b| if b.0 > a.0 { b } else { a });
        // The same in a size that is worth looking at.
        Ok((best.map(|b| b.1.replace("100x100bb", "512x512bb")), !all.is_empty()))
    }

    fn archive(&self, album: &Album) -> Result<Option<String>, String> {
        let artist = first(&album.artist);
        if artist.is_empty() {
            return Ok(None);
        }
        let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let query = format!("artist:\"{}\" AND release:\"{}\"", quoted(artist), quoted(&album.name));
        let said = self.json("musicbrainz.org", &format!("/ws/2/release/?query={}&fmt=json&limit=5", escaped(&query)))?;
        for one in said["releases"].as_array().into_iter().flatten() {
            let by: String = one["artist-credit"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str().or(a["artist"]["name"].as_str())).map(|n| format!("{n} ")).collect();
            if same_title(&album.name, one["title"].as_str().unwrap_or_default()).is_none() || same_artist(artist, by.trim()).is_none() {
                continue;
            }
            let Some(id) = one["id"].as_str().filter(|id| id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) else { continue };
            let pictures = self.json("coverartarchive.org", &format!("/release/{id}"))?;
            let front = pictures["images"].as_array().into_iter().flatten().find(|i| i["front"] == true);
            if let Some(cover) = front.and_then(|i| i["thumbnails"]["500"].as_str().or(i["thumbnails"]["large"].as_str()).or(i["image"].as_str())) {
                return Ok(Some(cover.replace("http://", "https://")));
            }
        }
        Ok(None)
    }

    /// What is known by now: None if it has to be asked.
    fn look_up(&self, key: &str) -> Option<Option<String>> {
        let known = lock(&self.known);
        let said = known.get(key)?;
        let since = |s: &str| seconds().saturating_sub(s.parse().unwrap_or(0));
        match said.split_at_checked(1)? {
            ("!", s) => (since(s) < NONE).then_some(None),
            ("?", s) => (since(s) < EMPTY).then_some(None),
            _ => Some(Some(said.clone())),
        }
    }

    fn note(&self, key: String, address: Option<&str>, empty: bool) {
        let mut known = lock(&self.known);
        known.insert(key, address.map_or_else(|| format!("{}{}", if empty { '?' } else { '!' }, seconds()), String::from));
        if let Ok(json) = serde_json::to_vec(&*known) {
            crate::settings::write(&self.folder.join("art.json"), &json);
        }
    }

    /// Where the album's cover is on the internet. This takes a while, if it isn't known.
    pub fn address(&self, album: &Album) -> Result<Option<String>, String> {
        let key = album.key();
        if let Some(known) = self.look_up(&key) {
            return Ok(known);
        }
        let _one = lock(&self.looking);
        if let Some(known) = self.look_up(&key) {
            return Ok(known);
        }
        let (found, any) = self.apple(&album.artist, &album.name, false)?;
        let (found, any) = match found {
            None => {
                let other = self.archive(album)?;
                (other, any)
            }
            found => (found, any),
        };
        self.note(key, found.as_deref(), !any);
        Ok(found)
    }

    /// The same for a song: that of its album, or its own. `asks`: if it isn't known, look for it; else that is None.
    pub fn address_of(&self, song: &Track, asks: bool) -> Option<Option<String>> {
        let known = |album: &Album| if asks { self.address(album).ok() } else { self.look_up(&album.key()) };
        if let Some(album) = Album::of(song) {
            match known(&album)? {
                None => {}
                found => return Some(found),
            }
        }
        if song.title.is_empty() {
            return Some(None);
        }
        let key = format!("S\u{1f}{}\u{1f}{}", fold(first(&song.artist)), fold(&song.title));
        let is = self.look_up(&key);
        if is.is_some() || !asks {
            return is;
        }
        let _one = lock(&self.looking);
        if let Some(is) = self.look_up(&key) {
            return Some(is);
        }
        let (found, any) = self.apple(&song.artist, &song.title, true).ok()?;
        self.note(key, found.as_deref(), !any);
        Some(found)
    }

    fn file(&self, album: &Album) -> PathBuf {
        let name: String = Sha256::digest(format!("{}\u{1}{}", fold(&album.name), fold(&album.artist))).iter().take(16).map(|b| format!("{b:02x}")).collect();
        self.folder.join("art").join(name + ".img")
    }

    /// The picture that was found before.
    fn kept(&self, song: &Track) -> Option<RgbaImage> {
        self.allowed.load(Relaxed).then_some(())?;
        decoded(&std::fs::read(self.file(&Album::of(song)?)).ok()?)
    }

    /// Get an album's cover. True if it is there now.
    fn fetch(&self, album: &Album) -> Result<bool, String> {
        let Some(address) = self.address(album)? else { return Ok(false) };
        let (host, path) = parts(&address).ok_or("no address")?;
        let (number, bytes) = (self.ask)(host, path, MOST)?;
        if number == 408 || number == 429 || number >= 500 {
            return Err(format!("{host} says {number}")); // it is busy
        }
        if number != 200 || bytes.len() < LEAST || decoded(&bytes).is_none() {
            // It isn't there any more, or isn't a picture: that doesn't become better soon.
            self.note(album.key(), None, true);
            return Ok(false);
        }
        Ok(crate::settings::write(&self.file(album), &bytes))
    }

    fn want(&self, song: &Track) {
        let Some(album) = Album::of(song).filter(|_| self.allowed.load(Relaxed)) else { return };
        if self.look_up(&album.key()) == Some(None) {
            return;
        }
        let mut wanted = lock(&self.wanted);
        if wanted.iter().all(|w| w.0 != album) {
            wanted.push_back((album, 0));
            // Those that were seen long ago can wait until they are seen again.
            if wanted.len() > 80 {
                wanted.pop_front();
                self.gave_up.store(true, Relaxed);
            }
            self.bell.notify_one();
        }
    }

    /// On a thread of its own, for as long as the program runs.
    fn work(&self, tell: impl Fn(Album)) {
        let mut failures = 0;
        loop {
            let mut wanted = lock(&self.wanted);
            while wanted.is_empty() || !self.allowed.load(Relaxed) {
                wanted = self.bell.wait(wanted).unwrap_or_else(|e| e.into_inner());
            }
            let Some((album, times)) = wanted.front().cloned() else { continue };
            drop(wanted);
            let done = self.fetch(&album);
            let mut wanted = lock(&self.wanted);
            wanted.retain(|w| w.0 != album);
            match done {
                Ok(true) => {
                    failures = 0;
                    drop(wanted);
                    tell(album);
                }
                Ok(false) => failures = 0,
                Err(_) => {
                    failures += 1;
                    if times < 4 {
                        wanted.push_back((album, times + 1));
                    } else {
                        self.gave_up.store(true, Relaxed);
                    }
                    drop(wanted);
                    if failures >= FAILURES {
                        std::thread::sleep(RESTS);
                    }
                }
            }
        }
    }
}

fn decoded(bytes: &[u8]) -> Option<RgbaImage> {
    mixtape_player::guard::guarded(|| crate::cover::decode(bytes)).flatten().filter(|p| p.width() >= 64 && p.height() >= 64)
}

static ART: OnceLock<Art> = OnceLock::new();

/// From now on there are covers from the internet, those that were found before and, if it is allowed, new ones.
/// `tell` is told of each that has come.
pub fn begin(folder: &Path, tell: impl Fn(Album) + Send + 'static) {
    if ART.set(Art::new(folder.into(), Box::new(crate::web::get))).is_ok() {
        std::thread::spawn(move || {
            if let Some(art) = ART.get() {
                art.work(tell);
            }
        });
    }
}

/// True if that was otherwise before.
pub fn allow(on: bool) -> bool {
    let Some(art) = ART.get() else { return false };
    let was = art.allowed.swap(on, Relaxed);
    // Not between its look at that and its sleep.
    drop(lock(&art.wanted));
    art.bell.notify_one();
    was != on
}

/// Whether some were given up since this was asked last.
pub fn gave_up() -> bool {
    ART.get().is_some_and(|art| art.gave_up.swap(false, Relaxed))
}

/// The cover that was found for a song's album; if there is none yet, it is looked for.
pub fn find(song: &Track) -> Option<RgbaImage> {
    let art = ART.get()?;
    let kept = art.kept(song);
    if kept.is_none() {
        art.want(song);
    }
    kept
}

/// The file it is in.
pub fn file(song: &Track) -> Option<PathBuf> {
    let art = ART.get().filter(|a| a.allowed.load(Relaxed))?;
    Some(art.file(&Album::of(song)?)).filter(|f| f.is_file())
}

/// The one that is here already.
pub fn kept(song: &Track) -> Option<RgbaImage> {
    ART.get()?.kept(song)
}

/// Where on the internet a song's cover is: see [`Art::address_of`].
pub fn address(song: &Track, asks: bool) -> Option<Option<String>> {
    ART.get().map_or(Some(None), |art| art.address_of(song, asks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn picture(side: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(vec![]);
        let noise = RgbaImage::from_fn(side, side, |x, y| image::Rgba([((x * 37) ^ (y * 91)) as u8, (x * y) as u8, (x + y * 13) as u8, 255]));
        noise.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    /// Answers by what the address has in it; and what was asked.
    fn art(name: &str, answers: Vec<(&'static str, u32, Vec<u8>)>) -> (Art, Arc<Mutex<Vec<String>>>) {
        let folder = std::env::temp_dir().join(format!("mixtape-art-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = asked.clone();
        let ask = move |host: &str, path: &str, _: usize| {
            log.lock().unwrap().push(format!("{host}{path}"));
            answers.iter().find(|a| format!("{host}{path}").contains(a.0)).map(|a| (a.1, a.2.clone())).ok_or("no internet".to_string())
        };
        (Art::new(folder, Box::new(ask)), asked)
    }

    fn song(artist: &str, album: &str) -> Track {
        Track::named("Title", artist, album)
    }

    #[test]
    fn names_that_are_alike() {
        assert_eq!((alike("Árnyék és Fény", "arnyek es feny"), alike("Greatest Hits", "50 Greatest Hits"), alike("a", ""), alike("one two", "three")), (1.0, 2.0 / 3.0, 0.0, 0.0));
        assert_eq!([first("Azahriah, DESH"), first("X feat. Y & Z"), first("Jay-Z"), first("& Juliet"), first("Süti & a Többiek"), first("A FT. B")], ["Azahriah", "X", "Jay-Z", "& Juliet", "Süti", "A"]);
        assert_eq!(parts("https://a.b/c/d?e"), Some(("a.b", "/c/d?e")));
        assert_eq!(parts("ftp://a.b/c"), None);
    }

    #[test]
    fn what_means_the_same() {
        let same = |a: &str, b: &str| same_title(a, b).is_some();
        for (a, b) in [("Discovery", "Discovery (Deluxe Edition)"), ("Thriller 25 [Remastered]", "Thriller 25"), ("Ősz - EP", "Ősz"), ("(What's the Story)", "(What's the Story)"), ("1989", "1989 (Taylor's Version)"), ("Song - 2011 Remaster", "Song")] {
            assert!(same(a, b), "{a} {b}");
        }
        for (a, b) in [("Live", "Live at Reading"), ("The Best of", "The Fragile"), ("Hits Vol. 1", "Hits Vol. 2"), ("Demo", "Demolition"), ("", "")] {
            assert!(!same(a, b), "{a} {b}");
        }
        let same = |a: &str, b: &str| same_artist(a, b).is_some();
        for (a, b) in [("Omega", "Omega Együttes"), ("Beatles", "The Beatles"), ("Azahriah, DESH", "DESH, Azahriah & Young Fly"), ("Simon & Garfunkel", "Simon & Garfunkel"), ("The The", "The The")] {
            assert!(same(a, b), "{a} {b}");
        }
        for (a, b) in [("John Smith", "John Williams"), ("The Who", "The Doors"), ("", "Queen")] {
            assert!(!same(a, b), "{a} {b}");
        }
        // The one that is written the same is better than one that only means the same.
        assert!(same_title("1989", "1989") > same_title("1989", "1989 (Taylor's Version)"));
        assert_eq!([song("Unknown Artist", "Unknown Album"), song("Somebody", "Unknown album"), song("", "Greatest Hits"), song("A", " ")].map(|s| Album::of(&s)), [const { None }; 4]);
    }

    #[test]
    fn only_what_matches() {
        let results = r#"{"results":[
            {"collectionName":"Greatest Hits","artistName":"Lifehouse","artworkUrl100":"https://x.y/wrong/100x100bb.jpg"},
            {"collectionName":"Greatest Hits","artistName":"Imagine Dragons","artworkUrl100":"https://x.y/other/100x100bb.jpg"},
            {"collectionName":"50 Greatest Hits","artistName":"Imagine Dragons","artworkUrl100":"https://x.y/right/100x100bb.jpg"},
            {"collectionName":"50 Greatest Hits","artistName":"Imagine Dragons"}]}"#;
        let (art, asked) = art("match", vec![("itunes", 200, results.into()), ("musicbrainz", 200, b"{\"releases\":[]}".to_vec())]);
        let is = art.address_of(&song("Imagine Dragons", "50 Greatest Hits"), true);
        assert_eq!(is, Some(Some("https://x.y/right/512x512bb.jpg".into())));
        assert_eq!(asked.lock().unwrap()[0], "itunes.apple.com/search?term=Imagine%20Dragons%2050%20Greatest%20Hits&entity=album&limit=5");
        // It is asked once for all songs of the album.
        assert_eq!(art.address_of(&song("Imagine Dragons", "50 Greatest Hits"), false), is);
        assert_eq!(asked.lock().unwrap().len(), 1);
        // Of others there is nothing: neither the album nor the song. That is believed for a while.
        assert_eq!(art.address_of(&song("Verges", "Drive"), false), None);
        assert_eq!(art.address_of(&song("Verges", "Drive"), true), Some(None));
        let n = asked.lock().unwrap().len();
        assert_eq!((n, art.address_of(&song("Verges", "Drive"), true)), (4, Some(None)));
        assert_eq!(asked.lock().unwrap().len(), n);
        // Also the next time.
        let again = Art::new(art.folder.clone(), Box::new(|_, _, _| Err("no".into())));
        assert_eq!((again.address_of(&song("Verges", "Drive"), true), again.address_of(&song("Imagine Dragons", "50 Greatest Hits"), true)), (Some(None), is));
        let _ = std::fs::remove_dir_all(&art.folder);
    }

    #[test]
    fn what_apple_does_not_know() {
        let releases = r#"{"releases":[
            {"id":"aaa","title":"Viharok","artist-credit":[{"name":"Somebody"}]},
            {"id":"bbb-1","title":"Viharok","artist-credit":[{"name":"Árvíz"}]}]}"#;
        let images = r#"{"images":[{"front":false,"image":"http://c.d/back.jpg"},{"front":true,"image":"http://c.d/big.jpg","thumbnails":{"500":"http://c.d/500.jpg"}}]}"#;
        let (art, asked) = art("archive", vec![("itunes", 200, b"{\"results\":[]}".to_vec()), ("musicbrainz", 200, releases.into()), ("coverartarchive.org/release/bbb-1", 200, images.into()), ("c.d/500", 200, picture(80))]);
        let vihar = song("Árvíz", "Viharok");
        assert!(art.kept(&vihar).is_none());
        assert_eq!(art.fetch(&Album::of(&vihar).unwrap()), Ok(true));
        assert!(art.kept(&vihar).is_none(), "it isn't allowed");
        art.allowed.store(true, Relaxed);
        assert_eq!(art.kept(&vihar).map(|p| p.width()), Some(80));
        assert!(art.kept(&song("Somebody", "Viharok")).is_none(), "another one's of the same name");
        assert!(asked.lock().unwrap().iter().any(|a| a.contains("artist%3A%22%C3%81rv%C3%ADz%22%20AND")), "{asked:?}");
        let _ = std::fs::remove_dir_all(&art.folder);
    }

    #[test]
    fn no_internet_is_no_answer() {
        let (art, asked) = art("offline", vec![("c.d/tiny", 200, picture(20)), ("itunes.apple.com/search?term=A%20B&", 200, br#"{"results":[{"collectionName":"B","artistName":"A","artworkUrl100":"https://c.d/tiny"}]}"#.to_vec()), ("itunes.apple.com/search?term=A%20C&", 503, vec![]),
            ("c.d/busy", 503, vec![]), ("itunes.apple.com/search?term=A%20E&", 200, br#"{"results":[{"collectionName":"E","artistName":"A","artworkUrl100":"https://c.d/busy"}]}"#.to_vec())]);
        for (album, is) in [("Drive", Err("no internet".to_string())), ("C", Err("itunes.apple.com says 503".into()))] {
            assert_eq!(art.fetch(&Album { artist: "A".into(), name: album.into() }), is);
        }
        assert!(lock(&art.known).is_empty());
        // What is no good picture isn't asked for again and again.
        let b = Album { artist: "A".into(), name: "B".into() };
        assert_eq!((art.fetch(&b), art.fetch(&b)), (Ok(false), Ok(false)));
        assert_eq!(asked.lock().unwrap().iter().filter(|a| a.starts_with("c.d")).count(), 1);
        // Only the server is busy: the address stays.
        assert_eq!(art.fetch(&Album { artist: "A".into(), name: "E".into() }), Err("c.d says 503".into()));
        assert_eq!(art.look_up(&Album { artist: "A".into(), name: "E".into() }.key()), Some(Some("https://c.d/busy".into())));
        // Only if it is allowed; and those without an album never.
        art.want(&song("A", "D"));
        assert!(lock(&art.wanted).is_empty());
        art.allowed.store(true, Relaxed);
        [song("A", "D"), song("A", "D"), song("A", ""), song("A", "B")].iter().for_each(|s| art.want(s));
        assert_eq!((lock(&art.wanted).len(), art.gave_up.load(Relaxed)), (1, false));
        (0..100).for_each(|i| art.want(&song("A", &format!("F{i}"))));
        assert_eq!((lock(&art.wanted).len(), art.gave_up.load(Relaxed)), (80, true));
        let _ = std::fs::remove_dir_all(&art.folder);
    }

    /// Really asks the servers: `cargo test --profile quick -p mixtape-app the_real_covers -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_real_covers() {
        let folder = std::env::temp_dir().join(format!("mixtape-art-real-{}", std::process::id()));
        let art = Art::new(folder.clone(), Box::new(crate::web::get));
        art.allowed.store(true, Relaxed);
        for (artist, album) in [("Daft Punk", "Discovery"), ("Omega", "Időrabló"), ("Nobody At All Xyz", "No Such Album Qqq")] {
            let song = song(artist, album);
            let done = art.fetch(&Album::of(&song).unwrap());
            eprintln!("{artist}, {album}: {done:?} {:?} {:?}", art.address_of(&song, false), art.kept(&song).map(|p| p.dimensions()));
        }
        eprintln!("MusicBrainz: {:?}", art.archive(&Album { artist: "Omega".into(), name: "Gammapolis".into() }));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
