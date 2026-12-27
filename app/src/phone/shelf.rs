//! What a phone is told of the songs here: one long answer that is made once for each change, and the covers.

use super::lock;
use crate::library::{Track, tagged};
use crate::ipod::List;
use crate::{art, cover, settings, wma};
use flate2::write::GzEncoder;
use lofty::file::TaggedFileExt;
use lofty::tag::{Accessor, ItemKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// A cover is made in one of these sizes.
const SIZES: [u32; 4] = [128, 300, 600, 1200];
/// So many are kept, and so many bytes of them; and so many are made at a time.
const COVERS: usize = 64;
const COVER_BYTES: usize = 24 << 20;
const HANDS: usize = 2;
/// What the songs say is kept each time that so many were read.
const KEEP: usize = 500;

/// What a song's file says that the library doesn't keep.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Tags {
    /// The file as it was then: how long, and when it was changed.
    stamp: (u64, u64),
    genre: String,
    album_artist: String,
    year: u32,
    track: u32,
    disc: u32,
    /// It has a cover in it.
    picture: bool,
}

impl Tags {
    /// None if the file can't be opened now: then it is tried again another time.
    fn read(song: &Track) -> Option<Tags> {
        let mut all = Tags { stamp: song.stamp(), ..Tags::default() };
        if wma::is_wma(&song.path) {
            let known = wma::tags(&song.path);
            if known.is_none() {
                std::fs::File::open(&song.path).ok()?;
            }
            if let Some(w) = known {
                (all.genre, all.year, all.track, all.disc, all.picture) = (w.genre, w.year, w.track.0, w.disc.0, w.picture.is_some());
                all.album_artist = w.album_artist;
            }
        } else if let Some(file) = tagged(&song.path, true) {
            all.picture = file.tags().iter().any(|t| t.picture_count() > 0);
            if let Some(tag) = file.primary_tag().or(file.first_tag()) {
                all.genre = tag.genre().unwrap_or_default().trim().into();
                all.album_artist = tag.get_string(ItemKey::AlbumArtist).unwrap_or_default().trim().into();
                (all.track, all.disc) = (tag.track().unwrap_or(0), tag.disk().unwrap_or(0));
                all.year = tag.date().map_or(0, |d| d.year as u32);
            }
        } else {
            std::fs::File::open(&song.path).ok()?;
        }
        Some(all)
    }

    /// What the library knows.
    fn of(song: &Track) -> Tags {
        Tags { year: song.year(), track: song.place % 1000, disc: song.place / 1000, album_artist: song.album_artist.clone(), ..Tags::default() }
    }
}

pub struct Reply {
    pub json: Vec<u8>,
    pub gzip: Vec<u8>,
    /// Another one whenever anything else in it is.
    pub sig: u32,
}

/// The songs and playlists as they were at one time.
pub struct Books {
    songs: Vec<Arc<Track>>,
    lists: Vec<List>,
    /// The songs' numbers, and the other way.
    ids: OnceLock<(Vec<String>, HashMap<String, usize>)>,
    reply: OnceLock<Reply>,
}

type Has = Result<Arc<Books>, &'static str>;

pub struct Shelf {
    now: Mutex<Has>,
    tags: Mutex<Option<HashMap<PathBuf, Tags>>>,
    /// Where these are kept: a few thousand files are a lot to read.
    kept: PathBuf,
    /// Only one makes an answer.
    making: Mutex<()>,
}

impl Shelf {
    pub fn new(kept: PathBuf) -> Shelf {
        Shelf { now: Mutex::new(Err("scanning")), tags: Mutex::default(), kept, making: Mutex::default() }
    }

    pub fn set(&self, songs: Result<(Vec<Arc<Track>>, Vec<List>), &'static str>) {
        *lock(&self.now) = songs.map(|(songs, lists)| Arc::new(Books { songs, lists, ids: OnceLock::new(), reply: OnceLock::new() }));
    }

    pub fn now(&self) -> Has {
        lock(&self.now).clone()
    }

    /// Make the answer for the songs that are there now, if there is none yet. It can take long. `looks`: make it once
    /// more, there may be other covers; those that come from then on need another one.
    pub fn make(&self, looks: Option<&AtomicBool>) {
        let _only = lock(&self.making);
        looks.iter().for_each(|l| l.store(false, Relaxed));
        let Ok(books) = self.now() else { return };
        let fill = |books: &Books| {
            books.reply.get_or_init(|| books.make(&self.tags(&books.songs, true)));
        };
        if looks.is_none() || books.reply().is_none() {
            return fill(&books);
        }
        // The old one is good until the new one is there.
        let new = Books { songs: books.songs.clone(), lists: books.lists.clone(), ids: OnceLock::new(), reply: OnceLock::new() };
        fill(&new);
        let mut now = lock(&self.now);
        if now.as_ref().is_ok_and(|n| Arc::ptr_eq(n, &books)) {
            *now = Ok(Arc::new(new));
        }
    }

    /// Those that have their answer, or why there are none.
    pub fn ready(&self, most: Duration) -> Has {
        let until = Instant::now() + most;
        loop {
            let books = self.now()?;
            if books.reply().is_some() {
                return Ok(books);
            }
            if Instant::now() > until {
                return Err("scanning");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Those of these songs, read if they aren't known. `all`: these are all there are, and what was read is kept.
    fn tags(&self, songs: &[Arc<Track>], all: bool) -> Vec<Tags> {
        let known = |song: &Track| lock(&self.tags).get_or_insert_with(|| settings::read(&self.kept).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()).get(&song.path).filter(|t| t.stamp == song.stamp()).cloned();
        let missing: Vec<_> = songs.iter().filter(|s| known(s).is_none()).collect();
        // Many can take minutes: what is read by then isn't lost.
        for some in missing.chunks(KEEP) {
            let next = AtomicUsize::new(0);
            std::thread::scope(|hands| {
                for _ in 0..some.len().min(4) {
                    hands.spawn(|| {
                        while let Some(song) = some.get(next.fetch_add(1, Relaxed)) {
                            if let Some(tags) = Tags::read(song) {
                                lock(&self.tags).get_or_insert_default().insert(song.path.clone(), tags);
                            }
                        }
                    });
                }
            });
            if all {
                self.keep(songs);
            }
        }
        songs.iter().map(|s| known(s).unwrap_or_else(|| Tags::of(s))).collect()
    }

    /// What is known of the songs that are there now, for the next start.
    fn keep(&self, songs: &[Arc<Track>]) {
        let there: HashSet<&Path> = songs.iter().map(|s| s.path.as_path()).collect();
        let json = {
            let mut tags = lock(&self.tags);
            let tags = tags.get_or_insert_default();
            tags.retain(|path, _| there.contains(path.as_path()));
            serde_json::to_vec(tags)
        };
        if let Ok(json) = json {
            settings::write(&self.kept, &json);
        }
    }
}

fn sixteen(text: &str) -> String {
    Sha256::digest(text)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The pictures in the songs' folders, each looked into once.
type Beside = HashMap<PathBuf, Vec<(String, PathBuf)>>;

/// Songs with the same cover have the same word for it; "" if there is none anywhere.
fn art_of(song: &Track, tags: &Tags, beside: &mut Beside) -> String {
    if tags.picture {
        let whose = if tags.album_artist.is_empty() { &song.artist } else { &tags.album_artist };
        let what = if song.album.is_empty() { song.path.to_string_lossy().to_lowercase() } else { format!("{}|{}", whose.to_lowercase(), song.album.to_lowercase()) };
        return sixteen(&format!("e|{what}"));
    }
    // As .NET counts it: so the word is the same that the other Mixtape has said.
    let ticks = |file: &Path| std::fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| (d.as_nanos() / 100) as u64 + 621_355_968_000_000_000);
    let folder = song.path.parent().unwrap_or(Path::new(""));
    if !beside.contains_key(folder) {
        beside.insert(folder.into(), cover::pictures_in(folder));
    }
    match cover::choose(&song.path, &beside[folder], true).map(|f| (ticks(&f), f)) {
        Some((ticks, file)) => sixteen(&format!("f|{}|{ticks}", file.to_string_lossy().to_lowercase())),
        None => art::file(song).map_or(String::new(), |f| sixteen(&format!("d|{}", f.to_string_lossy().to_lowercase()))),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SongSays<'a> {
    id: &'a str,
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    album_artist: &'a str,
    genre: &'a str,
    year: u32,
    track: u32,
    disc: u32,
    ms: u64,
    size: u64,
    ext: String,
    art: String,
    plays: u32,
    rating: u8,
}

#[derive(Serialize)]
struct ListSays<'a> {
    id: String,
    name: &'a str,
    songs: Vec<&'a str>,
}

#[derive(Serialize)]
struct Says<'a> {
    songs: Vec<SongSays<'a>>,
    playlists: Vec<ListSays<'a>>,
}

impl Books {
    fn ids(&self) -> &(Vec<String>, HashMap<String, usize>) {
        self.ids.get_or_init(|| {
            let ids: Vec<_> = self.songs.iter().map(|s| sixteen(&s.path.to_string_lossy())).collect();
            let back = ids.iter().cloned().enumerate().map(|(i, id)| (id, i)).collect();
            (ids, back)
        })
    }

    pub fn song(&self, id: &str) -> Option<&Arc<Track>> {
        self.ids().1.get(&id.to_ascii_lowercase()).map(|i| &self.songs[*i])
    }

    #[cfg(test)]
    pub fn all(&self) -> (Vec<Arc<Track>>, Vec<List>) {
        (self.songs.clone(), self.lists.clone())
    }

    /// Once it is made.
    pub fn reply(&self) -> Option<&Reply> {
        self.reply.get()
    }

    fn make(&self, tags: &[Tags]) -> Reply {
        let ids = &self.ids().0;
        let mut beside = Beside::new();
        let songs = self.songs.iter().zip(tags).zip(ids).map(|((s, tags), id)| SongSays {
            id,
            title: &s.title,
            artist: &s.artist,
            album: &s.album,
            album_artist: &tags.album_artist,
            genre: &tags.genre,
            year: tags.year,
            track: tags.track,
            disc: tags.disc,
            ms: (s.seconds * 1000.0).round() as u64,
            size: s.size(),
            ext: s.path.extension().unwrap_or_default().to_string_lossy().to_lowercase(),
            art: art_of(s, tags, &mut beside),
            plays: s.plays,
            rating: s.stars.min(5),
        });
        let songs: Vec<_> = songs.collect();
        let by_path: HashMap<&Path, &str> = self.songs.iter().zip(ids).map(|(s, id)| (s.path.as_path(), &id[..])).collect();
        let untitled = crate::words::t("Untitled");
        let playlists = self.lists.iter().enumerate().map(|(i, l)| ListSays { id: format!("pc:{i}"), name: if l.name.is_empty() { untitled } else { &l.name }, songs: l.songs.iter().filter_map(|s| by_path.get(s.path.as_path()).copied()).collect() });
        let rest = serde_json::to_vec(&Says { songs, playlists: playlists.collect() }).unwrap_or_default();
        let hash = Sha256::digest(&rest);
        // So small that every language there has a number for it.
        let sig = (u32::from_le_bytes([hash[0], hash[1], hash[2], hash[3]]) & 0x7fff_ffff).max(1);
        let mut json = format!("{{\"api\":1,\"name\":\"Local Music\",\"sig\":{sig},").into_bytes();
        json.extend_from_slice(rest.get(1..).unwrap_or_default());
        Reply { gzip: gzip(&json), json, sig }
    }
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut to = GzEncoder::new(vec![], flate2::Compression::default());
    // Into memory: that can't fail.
    let _ = to.write_all(bytes);
    to.finish().unwrap_or_default()
}

struct Made {
    /// The word for it, and its size.
    of: (String, u32),
    /// The song it was made of, as that was: once it is another one, so may its cover be.
    from: (PathBuf, (u64, u64)),
    jpeg: Option<Arc<Vec<u8>>>,
}

#[derive(Default)]
pub struct Covers {
    /// The one that was wanted last is the last one.
    made: Mutex<VecDeque<Made>>,
    /// How many are being made.
    busy: (Mutex<usize>, Condvar),
}

impl Covers {
    fn known(&self, of: &(String, u32), song: &Track) -> Option<Option<Arc<Vec<u8>>>> {
        let mut made = lock(&self.made);
        let i = made.iter().position(|m| m.of == *of && (m.from.0 != song.path || m.from.1 == song.stamp()))?;
        let one = made.remove(i)?;
        let jpeg = one.jpeg.clone();
        made.push_back(one);
        Some(jpeg)
    }

    /// The longer side is as long as this, or the next size up; but no picture becomes bigger than it is.
    pub fn of(&self, song: &Arc<Track>, size: u32, shelf: &Shelf) -> Option<Arc<Vec<u8>>> {
        let size = SIZES.into_iter().find(|s| size <= *s).unwrap_or(SIZES[3]);
        let tags = shelf.tags(std::slice::from_ref(song), false);
        let art = art_of(song, &tags[0], &mut Beside::new());
        let of = (if art.is_empty() { song.path.to_string_lossy().into() } else { art }, size);
        if let Some(known) = self.known(&of, song) {
            return known;
        }
        let (busy, bell) = &self.busy;
        *bell.wait_while(lock(busy), |n| *n >= HANDS).unwrap_or_else(|e| e.into_inner()) += 1;
        // Somebody else may have made it meanwhile.
        let jpeg = self.known(&of, song).unwrap_or_else(|| {
            let jpeg = mixtape_player::guard::guarded(|| jpeg(song, size)).flatten().map(Arc::new);
            if jpeg.is_none() && std::fs::File::open(&song.path).is_err() {
                return None; // its drive may come back
            }
            let mut made = lock(&self.made);
            made.retain(|m| m.of != of);
            made.push_back(Made { of, from: (song.path.clone(), song.stamp()), jpeg: jpeg.clone() });
            while made.len() > COVERS || made.len() > 1 && made.iter().filter_map(|m| m.jpeg.as_ref()).map(|j| j.len()).sum::<usize>() > COVER_BYTES {
                made.pop_front();
            }
            jpeg
        });
        *lock(busy) -= 1;
        bell.notify_one();
        jpeg
    }
}

fn jpeg(song: &Track, size: u32) -> Option<Vec<u8>> {
    let picture = cover::large(song, size)?;
    // Such a file has nothing to see through: that becomes white.
    let flat = image::RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, a] = picture.get_pixel(x, y).0.map(|v| v as u32);
        image::Rgb([r, g, b].map(|v| ((v * a + 255 * (255 - a) + 127) / 255) as u8))
    });
    let mut bytes = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88).encode_image(&flat).ok()?;
    Some(bytes)
}
