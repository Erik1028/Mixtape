//! The music folder: which songs there are and what their tags say. What was read is kept in a file, so that the next
//! start shows the songs at once and only reads what changed.

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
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
    /// When it came here, in seconds since 1970: here its file, there the song. 0 if that isn't said.
    #[serde(default)]
    pub added: i64,
    /// How often it was heard, when last, and 0 to 5 stars: here by a file of our own, there by the iPod's list.
    #[serde(skip)]
    pub plays: u32,
    #[serde(skip)]
    pub last: i64,
    #[serde(skip)]
    pub stars: u8,
    /// All that a search looks at, folded.
    #[serde(skip)]
    pub words: String,
    /// On an iPod: listed, but its file isn't there.
    #[serde(skip)]
    pub gone: bool,
    /// It is a video.
    #[serde(skip)]
    pub film: bool,
    /// On an iPod: what its picture is found by there.
    #[serde(skip)]
    pub art: (u64, u32),
    /// On an iPod: its number in the list there, and what else the list says.
    #[serde(skip)]
    pub id: u32,
    #[serde(skip)]
    pub more: Option<Box<More>>,
}

/// What an iPod says of a song besides its title, artist and album.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More {
    /// Only if the list says it.
    pub album_artist: String,
    pub genre: String,
    pub composer: String,
    pub comment: String,
    pub year: u32,
    pub track: u32,
    pub disc: u32,
    /// kbit/s
    pub bitrate: u32,
    /// 0 to 5.
    pub stars: u8,
}

impl Track {
    fn read(File { path, size, changed, made }: File) -> Track {
        let mut t = Track { size, changed, added: made, stage: STAGE, ..Track::default() };
        if let Some(w) = Some(&path).filter(|p| crate::wma::is_wma(p)).and_then(|p| crate::wma::tags(p)) {
            (t.title, t.artist, t.album, t.album_artist) = (w.title, w.artist, w.album, w.album_artist);
            (t.seconds, t.year, t.place) = (w.seconds, w.year, w.disc.0.max(1) * 1000 + w.track.0);
        // A file whose tags can't be read is still shown, by its name: it may well play.
        } else if let Some(file) = tagged(&path, false) {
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
        let mut song = Track { path, title: text(&t.title), artist: text(&t.artist), album: text(&t.album), album_artist: text(&t.album_artist), gone, film: t.is_video(), art: (t.dbid, t.image_id), ..Track::default() };
        song.more = Some(Box::new(More { album_artist: song.album_artist.clone(), genre: text(&t.genre), composer: text(&t.composer), comment: text(&t.comment), bitrate: t.bitrate, year: t.year, track: t.track_number, disc: t.disc_number, stars: (t.rating / 20).min(5) }));
        (song.id, song.year) = (t.id, t.year);
        let when = |mac| mixtape_core::mac_time::to_unix(mac).unwrap_or(0).max(0);
        (song.added, song.last, song.plays, song.stars) = (when(t.added), when(t.last_played), t.play_count, (t.rating / 20).min(5));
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

    pub fn ready(mut self) -> Track {
        self.words = fold(&format!("{} {} {} {}", self.title, self.artist, self.album, self.album_artist));
        self
    }

    /// 0 if it isn't said.
    pub fn year(&self) -> u32 {
        self.year
    }

    /// Its file as it was read: how long, and when it was changed.
    pub fn stamp(&self) -> (u64, u64) {
        (self.size, self.changed)
    }

    /// Of its file, in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    #[cfg(test)]
    pub fn read_one(path: &Path) -> Track {
        Track::read(File { path: path.into(), size: 1, changed: 0, made: 0 })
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

/// It is this folder, or somewhere in it. To Windows big and small letters are the same.
pub fn is_in(path: &Path, folder: &Path) -> bool {
    if cfg!(not(windows)) {
        return path.starts_with(folder);
    }
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    parts(path).starts_with(&parts(folder))
}

/// The music folders with these, too, and how many of them are new. One that is in another one isn't needed.
pub fn with_folders(known: &[PathBuf], new: &[PathBuf]) -> (Vec<PathBuf>, usize) {
    let (mut all, mut n) = (known.to_vec(), 0);
    for folder in new {
        if all.iter().any(|k| is_in(folder, k)) {
            continue;
        }
        // It comes to the place of the first one that is in it: the first of all is where an iPod's songs go.
        let at = all.iter().position(|k| is_in(k, folder)).unwrap_or(all.len());
        all.retain(|k| !is_in(k, folder));
        all.insert(at.min(all.len()), folder.clone());
        n += 1;
    }
    (all, n)
}

/// Something that can be played, by its name.
/// `pictures`: with these, then without how long it plays.
pub fn tagged(path: &Path, pictures: bool) -> Option<TaggedFile> {
    let options = ParseOptions::new().read_cover_art(pictures).read_properties(!pictures);
    let open = || Probe::open(path).map(|p| p.options(options));
    // Some have an ending that isn't theirs.
    guarded(|| open().and_then(|p| p.read()).or_else(|_| open().and_then(|p| Ok(p.guess_file_type()?)).and_then(|p| p.read())))?.ok()
}

pub fn is_music(path: &Path) -> bool {
    mixtape_player::decode::is_music(path)
        && !path.file_name().unwrap_or_default().to_string_lossy().starts_with("._")
}

/// A file that can be played, with its size and when it was changed and made, in seconds since 1970.
#[derive(Clone, PartialEq, PartialOrd, Eq, Ord)]
struct File {
    path: PathBuf,
    size: u64,
    changed: u64,
    made: i64,
}

impl File {
    fn new(path: PathBuf, meta: &std::fs::Metadata) -> File {
        let seconds = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let changed = seconds(meta.modified());
        // A copy keeps the time of its change, but is made when it comes; a corrected tag changes only the other one.
        let made = Some(seconds(meta.created())).filter(|m| *m > 0).unwrap_or(changed) as i64;
        File { path, size: meta.len(), changed, made }
    }
}

/// All files that can be played in the folders.
fn files(folders: &[PathBuf]) -> Vec<File> {
    let mut found = vec![];
    let mut open = folders.to_vec();
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            // Without following links: one that leads back up would never end.
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                // On a whole drive: what was deleted there, and what Windows keeps for itself.
                if !["$recycle.bin", "system volume information"].contains(&entry.file_name().to_string_lossy().to_lowercase().as_str()) {
                    open.push(path);
                }
            } else if is_music(&path) && let Ok(meta) = entry.metadata() {
                found.push(File::new(path, &meta));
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
    let kept: Vec<_> = known.iter().filter(|t| away.iter().any(|f| t.path.starts_with(f))).cloned().collect();
    let with_kept = |songs: Vec<Arc<Track>>| kept.iter().cloned().chain(songs).collect::<Vec<_>>();
    let tell = |found| tell(if let Found::Some(songs, of) = found { Found::Some(with_kept(songs), of + kept.len()) } else { found });
    Some(with_kept(read(files(folders), known, go_on, &tell)?))
}

/// The songs among these files, and in these folders, wherever they are.
pub fn read_these(paths: &[PathBuf], known: &[Arc<Track>]) -> Vec<Arc<Track>> {
    let (folders, single): (Vec<PathBuf>, Vec<PathBuf>) = paths.iter().cloned().partition(|p| p.is_dir());
    let mut all = files(&folders);
    all.extend(single.into_iter().filter(|p| is_music(p)).filter_map(|p| std::fs::metadata(&p).ok().map(|m| File::new(p, &m))));
    all.sort();
    all.dedup();
    read(all, known, &|| true, &|_| {}).unwrap_or_default()
}

/// What these files are; those that are known and haven't changed aren't opened.
fn read(files: Vec<File>, known: &[Arc<Track>], go_on: &(dyn Fn() -> bool + Sync), tell: &dyn Fn(Found)) -> Option<Vec<Arc<Track>>> {
    let known: HashMap<&Path, &Arc<Track>> = known.iter().map(|t| (t.path.as_path(), t)).collect();
    let same = |f: &File| {
        let t = *known.get(f.path.as_path()).filter(|t| (t.size, t.changed, t.stage) == (f.size, f.changed, STAGE))?;
        Some(if t.added == f.made { Arc::clone(t) } else { Arc::new(Track { added: f.made, ..Track::clone(t) }) })
    };
    let songs: Vec<_> = files.iter().map(|f| Mutex::new(same(f))).collect();
    let new: Vec<usize> = (0..files.len()).filter(|i| songs[*i].lock().unwrap().is_none()).collect();
    let next = AtomicUsize::new(0);
    let so_far = || songs.iter().filter_map(|s| s.lock().unwrap().clone()).collect::<Vec<_>>();
    std::thread::scope(|s| {
        let read = || {
            while let Some(i) = new.get(next.fetch_add(1, Relaxed)).filter(|_| go_on()) {
                let track = Track::read(files[*i].clone());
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
    go_on().then(so_far)
}

pub fn load(file: &Path) -> Vec<Arc<Track>> {
    let read = || serde_json::from_slice::<Vec<Track>>(&std::fs::read(file).ok()?).ok();
    read().unwrap_or_default().into_iter().map(|t| Arc::new(t.ready())).collect()
}

pub fn save(file: &Path, tracks: &[Arc<Track>]) {
    let tracks: Vec<&Track> = tracks.iter().map(|t| &**t).filter(|t| crate::settings::is_plain(&t.path)).collect();
    if let Ok(json) = serde_json::to_vec(&tracks) {
        crate::settings::write(file, &json);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The same file by another path.
    pub fn otherwise(file: &Path) -> PathBuf {
        let folder = file.parent().unwrap();
        folder.join("..").join(folder.file_name().unwrap()).join(file.file_name().unwrap())
    }

    #[test]
    fn letters_fold() {
        assert_eq!(fold("Árvíztűrő TÜKÖRFÚRÓGÉP"), "arvizturo tukorfurogep");
        assert_eq!(fold("Beyonce\u{301} Łódź İstanbul Straße"), "beyonce lodz istanbul straße");
    }

    #[test]
    fn folders_in_folders() {
        let paths = |all: &[&str]| all.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert!(is_music(Path::new("x/Ő.FLAC")) && !is_music(Path::new("x/._a.mp3")) && !is_music(Path::new("x/mp3")) && !is_music(Path::new("x/a.jpg")));
        if cfg!(not(windows)) {
            assert!(is_in(Path::new("/m/Új"), Path::new("/m/")) && !is_in(Path::new("/m/Új"), Path::new("/M")) && !is_in(Path::new("/mm"), Path::new("/m")));
            assert_eq!(with_folders(&paths(&["/a/1", "/b"]), &paths(&["/a", "/b/c", "/A"])), (paths(&["/a", "/b", "/A"]), 2));
            return;
        }
        assert!(is_in(Path::new("C:/Zene/Új"), Path::new("c:/zene")) && is_in(Path::new("C:/ZENE/"), Path::new("C:\\zene")) && !is_in(Path::new("C:/Zenék"), Path::new("C:/Zene")) && !is_in(Path::new("C:/"), Path::new("C:/Zene")));
        let with = |known: &[&str], new: &[&str]| with_folders(&paths(known), &paths(new));
        assert_eq!(with(&["C:/a"], &["D:/b", "c:/A", "D:/b/c", "E:/"]), (paths(&["C:/a", "D:/b", "E:/"]), 2));
        assert_eq!(with(&["X:/x", "C:/a/1", "D:/d", "C:/a/2"], &["C:/a"]), (paths(&["X:/x", "C:/a", "D:/d"]), 1));
        assert_eq!(with(&[], &["C:/a/1", "C:/a"]), (paths(&["C:/a"]), 2));
    }

    #[test]
    fn a_folder_is_read_once_and_then_only_what_changed() {
        let folder = std::env::temp_dir().join(format!("mixtape-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("b/c")).unwrap();
        std::fs::create_dir_all(folder.join("$RECYCLE.BIN/S-1")).unwrap();
        for name in ["one.mp3", "b/two.FLAC", "b/c/three.ogg", "b/._two.flac", "cover.jpg", "$RECYCLE.BIN/S-1/$R1.mp3"] {
            std::fs::write(folder.join(name), [1, 2, 3]).unwrap();
        }
        let folders = [folder.clone(), folder.join("b")]; // one inside the other: nothing twice
        let first = scan(&folders, &[], &|| true, &|_| {}).unwrap();
        let titles = |t: &[Arc<Track>]| t.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&first), ["three", "two", "one"]);

        let some = read_these(&[folder.join("b/c"), folder.join("one.mp3"), folder.join("cover.jpg"), folder.join("b/c/three.ogg"), folder.join("gone.mp3")], &first);
        assert_eq!(titles(&some), ["three", "one"]);
        assert!(Arc::ptr_eq(&some[1], &first[2]) && read_these(&[folder.join("cover.jpg")], &[]).is_empty());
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

    /// Names from an old disk, of bytes that are no letters.
    #[cfg(not(windows))]
    #[test]
    fn one_odd_name_keeps_nothing_else_from_being_saved() {
        use std::os::unix::ffi::OsStrExt;
        let folder = std::env::temp_dir().join(format!("mixtape-odd-{}", std::process::id()));
        let odd = folder.join(std::ffi::OsStr::from_bytes(b"\xF5sz.mp3"));
        let track = |path: &Path| Arc::new(Track { path: path.into(), ..Track::default() });
        let good = folder.join("good.mp3");
        save(&folder.join("library.json"), &[track(&odd), track(&good)]);
        let there = load(&folder.join("library.json"));
        assert_eq!(there.iter().map(|t| &t.path).collect::<Vec<_>>(), [&good]);
        let settings = crate::settings::Settings { folders: vec![good.clone(), odd.clone()], last: Some((odd.clone(), 3.0)), volume: 0.25, ..Default::default() };
        settings.save(&folder);
        let there = crate::settings::Settings::load(&folder, &folder.join("none"));
        assert_eq!((there.folders, there.last, there.volume), (vec![good], None, 0.25));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
