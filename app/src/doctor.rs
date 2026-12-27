//! What is not as it should be on an iPod: songs without a file, files without a song, songs that are there twice.
//! [`examine`] only looks. What is put right is in [`crate::change`]; that looks once more before anything is deleted.

use crate::library;
use crate::words::{say, t};
use mixtape_core::device::{Device, file_at};
use mixtape_core::edit::TrackEdit;
use mixtape_core::put::{Writer, plain, replaced};
use mixtape_core::read::{self, Library};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::Metadata;
use std::io::ErrorKind::NotFound;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A song, as the list tells it from the others, and as it is called here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Named {
    pub id: u32,
    dbid: u64,
    location: String,
    pub name: String,
    pub album: String,
}

/// A file that no song names.
#[derive(Clone, Debug, PartialEq)]
pub struct Stray {
    pub location: String,
    pub size: u64,
    /// What its tags say; empty if they say nothing.
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// So many songs were looked at.
    pub songs: usize,
    /// Their files aren't there.
    pub missing: Vec<Named>,
    /// The one of each that stays, and the others.
    pub copies: Vec<(Named, Vec<Named>)>,
    pub strays: Vec<Stray>,
    /// Files that are shorter than the list says.
    pub short: Vec<Named>,
    /// Without a title, an artist or an album.
    pub untagged: Vec<Named>,
    /// Albums, and which numbers they lack.
    pub gaps: Vec<(String, String)>,
}

/// What is to be put right.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cure {
    pub missing: Vec<Named>,
    pub copies: Vec<(Named, Vec<Named>)>,
    pub strays: Vec<Stray>,
}

const MUSIC: [&str; 13] = ["mp3", "m4a", "m4b", "aac", "wav", "aif", "aiff", "m4v", "mp4", "mov", "alac", "flac", "aax"];

impl Cure {
    /// The files that go.
    pub fn files(&self, root: &Path) -> Vec<PathBuf> {
        self.copies.iter().flat_map(|c| &c.1).filter_map(|t| file_at(root, &t.location)).collect()
    }
}

impl Found {
    pub fn extra(&self) -> usize {
        self.copies.iter().map(|c| c.1.len()).sum()
    }

    #[cfg(test)]
    pub fn is_well(&self) -> bool {
        *self == Found { songs: self.songs, ..Found::default() }
    }
}

fn text(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or_default().trim()
}

fn named(t: &read::Track) -> Named {
    let location = t.location.clone().unwrap_or_default();
    let title = Some(text(&t.title)).filter(|s| !s.is_empty()).unwrap_or_else(|| location.rsplit(':').next().unwrap_or_default());
    let name = if text(&t.artist).is_empty() { title.to_string() } else { format!("{} – {title}", text(&t.artist)) };
    Named { id: t.id, dbid: t.dbid, name, album: text(&t.album).into(), location }
}

/// Small letters, and one space where there are several.
fn same(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// It came or was changed within the last hour. A copy may be as old as the file it was made of, but it was made now.
fn is_new(file: &Metadata) -> bool {
    let near = |time: SystemTime| time.elapsed().unwrap_or_else(|ahead| ahead.duration()) < Duration::from_secs(3600);
    // Linux lets no test make a file that came long ago.
    let came = file.created().ok().filter(|_| cfg!(any(windows, not(test))));
    came.into_iter().chain(file.modified()).any(near)
}

/// iTunes holds this file while it works with the iPod.
pub fn is_in_use(root: &Path) -> bool {
    let held = std::fs::File::options().write(true).open(root.join("iPod_Control").join("iTunes").join("iTunesLock"));
    held.is_err_and(|e| e.raw_os_error() == Some(32))
}

/// All files where an iPod has its songs: their plain names, and with them the names as they are, their sizes, and
/// whether they are new. An error if one of the folders can't be read: then songs would seem to be missing that are there.
fn files(root: &Path) -> std::io::Result<HashMap<String, (String, u64, bool)>> {
    let mut all = HashMap::new();
    let mut folders = vec![(root.join("iPod_Control").join("Music"), ":iPod_Control:Music".to_string())];
    while let Some((folder, name)) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Err(e) if e.kind() == NotFound => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let (is, name) = (entry.metadata()?, format!("{name}:{}", entry.file_name().to_string_lossy()));
            if is.is_dir() {
                folders.push((entry.path(), name));
            } else {
                all.insert(plain(&name), (name, is.len(), is_new(&is)));
            }
        }
    }
    Ok(all)
}

/// What is wrong with what this list says of the iPod there. `names`: strays are opened, to say what song they are.
pub fn examine(device: &Device, library: &Library, names: bool) -> Result<Found, String> {
    let trouble = |e: std::io::Error| say!("The iPod can't be read: {}", e);
    let files = files(&device.root).map_err(trouble)?;
    let mut found = Found { songs: library.tracks.len(), ..Found::default() };
    let mut listed = HashSet::new();
    let mut whole: Vec<&read::Track> = vec![];
    for t in &library.tracks {
        let location = t.location.as_deref().unwrap_or_default();
        let key = plain(location);
        let size = match files.get(&key) {
            Some((_, size, _)) => Some(*size),
            // Somewhere else on the iPod, or nowhere.
            None => match device.file(location).filter(|_| !location.is_empty()).map(std::fs::metadata) {
                Some(Ok(m)) if m.is_file() => Some(m.len()),
                Some(Err(e)) if e.kind() != NotFound => return Err(trouble(e)),
                _ => None,
            },
        };
        listed.insert(key);
        match size {
            None => found.missing.push(named(t)),
            Some(size) if t.file_size != 0 && t.file_size != u32::MAX && size < t.file_size as u64 => found.short.push(named(t)),
            Some(_) => {}
        }
        if t.is_video() {
            continue;
        }
        let is_named = |s: &Option<String>| !text(s).is_empty() && !["unknown", "ismeretlen"].iter().any(|no| text(s).eq_ignore_ascii_case(no));
        if ![&t.title, &t.artist, &t.album].into_iter().all(is_named) {
            found.untagged.push(named(t));
        }
        if size.is_some() {
            whole.push(t);
        }
    }
    let short: HashSet<u32> = found.short.iter().map(|t| t.id).collect();
    found.copies = copies(whole, &short);
    found.gaps = gaps(library);

    let is_music = |name: &str| name.rsplit_once('.').is_some_and(|(_, e)| MUSIC.contains(&e.to_lowercase().as_str()));
    // Another program may be copying: it lists its files when all of them are there.
    let is_stray = |key: &String, (name, _, is_new): &(String, u64, bool)| !listed.contains(key) && is_music(name) && !is_new;
    let mut strays: Vec<_> = files.into_iter().filter(|(key, file)| is_stray(key, file)).map(|(_, (location, size, _))| Stray { location, size, name: String::new() }).collect();
    strays.sort_by(|a, b| a.location.cmp(&b.location));
    if names {
        name(device, &mut strays);
    }
    found.strays = strays;
    // Pulled out in the middle: then nothing of this is true.
    if !device.root.join("iPod_Control").is_dir() {
        return Err(t("The iPod was disconnected").into());
    }
    Ok(found)
}

/// Their own names are only letters and numbers.
fn name(device: &Device, strays: &mut [Stray]) {
    let paths: Vec<_> = strays.iter().take(300).filter_map(|s| device.file(&s.location)).collect();
    let songs = library::read_these(&paths, &[]);
    let songs: HashMap<&Path, _> = songs.iter().map(|t| (t.path.as_path(), t)).collect();
    for s in strays {
        let Some(t) = device.file(&s.location).and_then(|p| songs.get(p.as_path()).copied()) else { continue };
        if !t.artist.is_empty() {
            s.name = format!("{} – {}", t.artist, t.title);
        }
    }
}

/// The same recording several times: all that says which song it is must be the same, and the length nearly. The best
/// file stays.
fn copies(mut songs: Vec<&read::Track>, short: &HashSet<u32>) -> Vec<(Named, Vec<Named>)> {
    songs.sort_by_key(|t| (short.contains(&t.id), std::cmp::Reverse((t.bitrate, t.play_count)), t.id));
    let mut groups: HashMap<[String; 3], Vec<Vec<&read::Track>>> = HashMap::new();
    for t in songs {
        let key = [&t.title, &t.artist, &t.album].map(|s| same(text(s)));
        if key[0].is_empty() || key[1].is_empty() && key[2].is_empty() {
            continue;
        }
        let one = |a: u32, b: u32| a == b || a == 0 || b == 0;
        let is_one = |a: &read::Track| a.length_ms.abs_diff(t.length_ms) <= 2000 && one(a.track_number, t.track_number) && one(a.disc_number, t.disc_number);
        let all = groups.entry(key).or_default();
        match all.iter_mut().find(|g| g.iter().all(|a| is_one(a))) {
            Some(group) => group.push(t),
            None => all.push(vec![t]),
        }
    }
    let mut all: Vec<_> = groups.into_values().flatten().filter(|g| g.len() > 1).map(|g| (named(g[0]), g[1..].iter().map(|t| named(t)).collect::<Vec<_>>())).collect();
    all.sort_by_cached_key(|(t, _)| (library::fold(&t.name), t.id));
    all
}

/// An album's discs by their number, each with the album's name and the numbers of its songs.
type Discs<'a> = BTreeMap<u32, (&'a str, HashSet<u32>)>;

/// Albums where a number between two others isn't there. Only a guess: one may have wanted no more of it.
fn gaps(library: &Library) -> Vec<(String, String)> {
    let mut albums: BTreeMap<[String; 2], Discs> = BTreeMap::new();
    for t in library.tracks.iter().filter(|t| !t.is_video() && !text(&t.album).is_empty() && (1..100).contains(&t.track_number)) {
        let whose = Some(text(&t.album_artist)).filter(|s| !s.is_empty()).unwrap_or(text(&t.artist));
        let discs = albums.entry([same(text(&t.album)), same(whose)]).or_default();
        discs.entry(t.disc_number.max(1)).or_insert_with(|| (text(&t.album), HashSet::new())).1.insert(t.track_number);
    }
    let mut all = vec![];
    for discs in albums.values() {
        for (disc, (album, numbers)) in discs {
            let last = numbers.iter().max().copied().unwrap_or(0);
            if numbers.len() >= 3 && last <= 60 && last as usize > numbers.len() {
                let name = if discs.len() > 1 { say!("{}, disc {}", album, disc) } else { album.to_string() };
                all.push((name, ranges((1..last).filter(|n| !numbers.contains(n)))));
            }
        }
    }
    all
}

/// "3, 7–9".
fn ranges(numbers: impl Iterator<Item = u32>) -> String {
    let mut all: Vec<(u32, u32)> = vec![];
    for n in numbers {
        match all.last_mut() {
            Some((_, to)) if *to + 1 == n => *to = n,
            _ => all.push((n, n)),
        }
    }
    all.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}–{b}") }).collect::<Vec<_>>().join(", ")
}

/// What of it is still so: only that is put right.
pub fn still(wish: &Cure, now: &Found) -> Cure {
    let those = |wish: &[Named], now: &[Named]| now.iter().filter(|t| wish.contains(t)).cloned().collect::<Vec<_>>();
    let copies = |(stays, extra): &(Named, Vec<Named>)| {
        let wished = wish.copies.iter().find(|w| w.0 == *stays)?;
        Some((stays.clone(), those(&wished.1, extra))).filter(|c| !c.1.is_empty())
    };
    let is = |s: &&Stray| wish.strays.iter().any(|w| (&w.location, w.size) == (&s.location, s.size));
    Cure { missing: those(&wish.missing, &now.missing), copies: now.copies.iter().filter_map(copies).collect(), strays: now.strays.iter().filter(is).cloned().collect() }
}

/// The songs that go leave their place in all playlists to the one that stays, and it has been heard as often as all of
/// them together.
pub fn merge(writer: &mut Writer, copies: &[(Named, Vec<Named>)]) -> Result<(), String> {
    let library = writer.library_now().map_err(|e| e.to_string())?;
    let by_id: HashMap<u32, &read::Track> = library.tracks.iter().map(|t| (t.id, t)).collect();
    let instead: HashMap<u32, u32> = copies.iter().flat_map(|(stays, extra)| extra.iter().map(|t| (t.id, stays.id))).collect();
    for (stays, extra) in copies {
        let all: Vec<_> = std::iter::once(stays).chain(extra).filter_map(|t| by_id.get(&t.id)).collect();
        let most = |of: &dyn Fn(&read::Track) -> u32| all.iter().map(|t| of(t)).max();
        let edit = TrackEdit {
            play_count: Some(all.iter().fold(0u32, |n, t| n.saturating_add(t.play_count))),
            last_played: most(&|t| t.last_played),
            rating: all.iter().map(|t| t.rating).max(),
            ..TrackEdit::default()
        };
        writer.database().edit_track(stays.id, &edit);
    }
    for list in library.playlists.iter().filter(|p| !p.is_master && !p.is_podcast && p.pid != 0) {
        if list.tracks.iter().any(|id| instead.contains_key(id)) {
            writer.database().set_playlist(list.pid, &replaced(&list.tracks, &instead));
        }
    }
    writer.replace(&instead);
    Ok(())
}

#[cfg(test)]
pub mod tests;
