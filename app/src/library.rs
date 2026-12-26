//! The music folder: which songs there are and what their tags say. What was read is kept in a file, so that the next
//! start shows the songs at once and only reads what changed.

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use mixtape_player::guard::guarded;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Goes up by one whenever more is read of a song.
const STAGE: u8 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Whose album it is, when that is said; else the artist.
    pub album_artist: String,
    /// Place on the album: 1000 for each disc, and the number.
    pub place: u32,
    pub seconds: f64,
    size: u64,
    changed: u64,
    /// What it says besides, read at this stage of the program: a song that was read earlier is read once more.
    #[serde(default)]
    stage: u8,
    #[serde(default)]
    year: u32,
    /// All that a search looks at, folded.
    #[serde(skip)]
    pub words: String,
    /// On an iPod: listed, but its file isn't there.
    #[serde(skip)]
    pub gone: bool,
    /// On an iPod: what its picture is found by there.
    #[serde(skip)]
    pub art: (u64, u32),
    /// On an iPod: its number in the list there, and what else the list says.
    #[serde(skip)]
    pub id: u32,
    #[serde(skip)]
    pub more: Option<Box<More>>,
}

/// What can be changed on an iPod's song besides its title, artist and album.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More {
    /// Only if the list says it.
    pub album_artist: String,
    pub genre: String,
    pub composer: String,
    pub year: u32,
    pub track: u32,
    pub disc: u32,
    /// 0 to 5.
    pub stars: u8,
}

impl Track {
    fn read(path: PathBuf, size: u64, changed: u64) -> Track {
        let mut t = Track { size, changed, stage: STAGE, ..Track::default() };
        let options = ParseOptions::new().read_cover_art(false);
        // A file whose tags can't be read is still shown, by its name: it may well play.
        let open = || Probe::open(&path).map(|p| p.options(options));
        // Some have an ending that isn't theirs.
        let read = || open().and_then(|p| p.read()).or_else(|_| open().and_then(|p| Ok(p.guess_file_type()?)).and_then(|p| p.read()));
        if let Some(Ok(file)) = guarded(read) {
            t.seconds = file.properties().duration().as_secs_f64();
            if let Some(tag) = file.primary_tag().or(file.first_tag()) {
                let text = |s: Option<std::borrow::Cow<str>>| s.map(|s| s.trim().to_string()).unwrap_or_default();
                (t.title, t.artist, t.album) = (text(tag.title()), text(tag.artist()), text(tag.album()));
                t.album_artist = tag.get_string(ItemKey::AlbumArtist).unwrap_or_default().trim().into();
                t.place = tag.disk().unwrap_or(1) * 1000 + tag.track().unwrap_or(0);
                t.year = tag.date().map_or(0, |d| d.year as u32);
            }
        }
        if t.title.is_empty() {
            t.title = path.file_stem().unwrap_or_default().to_string_lossy().into();
        }
        if t.album_artist.is_empty() {
            t.album_artist = t.artist.clone();
        }
        t.path = path;
        t.ready()
    }

    /// One that an iPod's database lists.
    pub fn on_ipod(t: &mixtape_core::read::Track, path: PathBuf, gone: bool) -> Track {
        let text = |s: &Option<String>| s.as_deref().unwrap_or_default().trim().to_string();
        let mut song = Track { path, title: text(&t.title), artist: text(&t.artist), album: text(&t.album), album_artist: text(&t.album_artist), gone, art: (t.dbid, t.image_id), ..Track::default() };
        song.more = Some(Box::new(More { album_artist: song.album_artist.clone(), genre: text(&t.genre), composer: text(&t.composer), year: t.year, track: t.track_number, disc: t.disc_number, stars: (t.rating / 20).min(5) }));
        (song.id, song.year) = (t.id, t.year);
        song.size = t.file_size as u64;
        song.place = t.disc_number.clamp(1, 1000) * 1000 + t.track_number.min(999);
        song.seconds = t.length_ms as f64 / 1000.0;
        if song.title.is_empty() {
            song.title = song.path.file_stem().unwrap_or_default().to_string_lossy().into();
        }
        if song.album_artist.is_empty() {
            song.album_artist = song.artist.clone();
        }
        song.ready()
    }

    /// A file that isn't in the library yet.
    pub fn at(path: PathBuf) -> Track {
        Track { path, ..Track::default() }
    }

    fn ready(mut self) -> Track {
        self.words = fold(&format!("{} {} {} {}", self.title, self.artist, self.album, self.album_artist));
        self
    }

    /// 0 if it isn't said.
    pub fn year(&self) -> u32 {
        self.year
    }

    /// Of its file, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    #[cfg(test)]
    pub fn named(title: &str, artist: &str, album: &str) -> Track {
        let path = format!("{artist}/{album}/{title}.flac").into();
        Track { path, title: title.into(), artist: artist.into(), album: album.into(), album_artist: artist.into(), seconds: 100.0, ..Track::default() }.ready()
    }
}

/// For searching and sorting: small letters without accents.
pub fn fold(s: &str) -> String {
    let base = |c: char| match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        '’' => '\'',
        c => c,
    };
    s.chars().flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(base).collect()
}

/// All files that can be played in the folders, with size and time of change.
fn files(folders: &[PathBuf]) -> Vec<(PathBuf, u64, u64)> {
    let mut found = vec![];
    let mut open = folders.to_vec();
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            // Without following links: one that leads back up would never end.
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                open.push(path);
            } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| mixtape_player::decode::ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
                && !entry.file_name().to_string_lossy().starts_with("._")
                && let Ok(meta) = entry.metadata()
            {
                let changed = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                found.push((path, meta.len(), changed));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// What a scan tells while it runs.
pub enum Found {
    /// The songs so far, and how many files there are.
    Some(Vec<Arc<Track>>, usize),
    All(Vec<Arc<Track>>),
}

/// Reads the folders on threads of its own. Only the newest scan tells anything.
#[derive(Clone, Default)]
pub struct Scanner(Arc<AtomicU64>);

impl Scanner {
    pub fn start(&self, folders: Vec<PathBuf>, known: Vec<Arc<Track>>, tell: impl Fn(Found) + Send + 'static) {
        let mine = self.0.fetch_add(1, Relaxed) + 1;
        let newest = self.0.clone();
        std::thread::spawn(move || {
            if let Some(all) = scan(&folders, &known, &|| newest.load(Relaxed) == mine, &tell) {
                tell(Found::All(all));
            }
        });
    }
}

pub fn scan(folders: &[PathBuf], known: &[Arc<Track>], go_on: &(dyn Fn() -> bool + Sync), tell: &dyn Fn(Found)) -> Option<Vec<Arc<Track>>> {
    // A folder that can't be opened now (its drive is not there) keeps the songs it had.
    let away: Vec<&PathBuf> = folders.iter().filter(|f| std::fs::read_dir(f).is_err()).collect();
    let mut kept: Vec<_> = known.iter().filter(|t| away.iter().any(|f| t.path.starts_with(f))).cloned().collect();
    let known: HashMap<&Path, &Arc<Track>> = known.iter().map(|t| (t.path.as_path(), t)).collect();
    let files = files(folders);
    let same = |f: &(PathBuf, u64, u64)| known.get(f.0.as_path()).filter(|t| (t.size, t.changed, t.stage) == (f.1, f.2, STAGE)).map(|t| Arc::clone(t));
    let songs: Vec<_> = files.iter().map(|f| Mutex::new(same(f))).collect();
    let new: Vec<usize> = (0..files.len()).filter(|i| songs[*i].lock().unwrap().is_none()).collect();
    let next = AtomicUsize::new(0);
    let so_far = || songs.iter().filter_map(|s| s.lock().unwrap().clone()).collect::<Vec<_>>();
    std::thread::scope(|s| {
        let read = || {
            while let Some(i) = new.get(next.fetch_add(1, Relaxed)).filter(|_| go_on()) {
                let (path, size, changed) = files[*i].clone();
                let track = Track::read(path, size, changed);
                *songs[*i].lock().unwrap() = Some(Arc::new(track));
            }
        };
        let threads: Vec<_> = (0..4).map(|_| s.spawn(read)).collect();
        let mut told = Instant::now();
        while threads.iter().any(|t| !t.is_finished()) {
            std::thread::sleep(Duration::from_millis(15));
            if told.elapsed() > Duration::from_millis(400) && go_on() {
                tell(Found::Some(so_far(), files.len()));
                told = Instant::now();
            }
        }
    });
    go_on().then(|| {
        kept.extend(so_far());
        kept
    })
}

pub fn load(file: &Path) -> Vec<Arc<Track>> {
    let read = || serde_json::from_slice::<Vec<Track>>(&std::fs::read(file).ok()?).ok();
    read().unwrap_or_default().into_iter().map(|t| Arc::new(t.ready())).collect()
}

pub fn save(file: &Path, tracks: &[Arc<Track>]) {
    let tracks: Vec<&Track> = tracks.iter().map(|t| &**t).collect();
    if let Ok(json) = serde_json::to_vec(&tracks) {
        crate::settings::write(file, &json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_fold() {
        assert_eq!(fold("Árvíztűrő TÜKÖRFÚRÓGÉP"), "arvizturo tukorfurogep");
        assert_eq!(fold("Beyonce\u{301} Łódź İstanbul Straße"), "beyonce lodz istanbul straße");
    }

    #[test]
    fn a_folder_is_read_once_and_then_only_what_changed() {
        let folder = std::env::temp_dir().join(format!("mixtape-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("b/c")).unwrap();
        for name in ["one.mp3", "b/two.FLAC", "b/c/three.ogg", "b/._two.flac", "cover.jpg"] {
            std::fs::write(folder.join(name), [1, 2, 3]).unwrap();
        }
        let folders = [folder.clone(), folder.join("b")]; // one inside the other: nothing twice
        let first = scan(&folders, &[], &|| true, &|_| {}).unwrap();
        let titles = |t: &[Arc<Track>]| t.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&first), ["three", "two", "one"]);

        let file = folder.join("library.json");
        save(&file, &first);
        let known = load(&file);
        assert_eq!(known, first);
        std::fs::write(folder.join("one.mp3"), [1, 2, 3, 4]).unwrap();
        std::fs::remove_file(folder.join("b/c/three.ogg")).unwrap();
        let second = scan(&folders, &known, &|| true, &|_| {}).unwrap();
        assert_eq!(titles(&second), ["two", "one"]);
        assert!(Arc::ptr_eq(&second[0], &known[1]) && second[1].size == 4);
        let away = scan(&[folder.join("away"), folder.clone()], &[Arc::new(Track { path: folder.join("away/x.mp3"), ..Track::default() })], &|| true, &|_| {}).unwrap();
        assert_eq!(away.len(), 3);
        assert!(scan(&folders, &known, &|| false, &|_| {}).is_none());
        assert!(load(&folder.join("not there")).is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
