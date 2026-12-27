//! Changes to playlists, and to what an iPod says of its songs. The songs' files stay as they are. Here they are made
//! on an iPod, see [`crate::lists`] for this computer.

use crate::words::{count, say, t};
use mixtape_core::words::fill;
use crate::album;
use crate::copy;
use crate::days;
use crate::doctor::{self, Cure};
use crate::ipod;
use crate::left::Left;
use crate::library::Track;
use crate::smart::{self, Put, Smart};
use crate::tidy::{self, Fix};
use mixtape_core::Error;
use mixtape_core::device::Device;
use mixtape_core::edit::TrackEdit;
use mixtape_core::pictures::Listed;
use mixtape_core::put::{self, Writer};
use mixtape_core::read::Library;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;

/// None: stays as it is. An empty text removes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    pub year: Option<u32>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    /// 0 to 5.
    pub stars: Option<u8>,
}

/// Its lasting identity, and its name for the message.
pub type ListName = (u64, String);

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    NewList(String, Vec<Arc<Track>>),
    Add(ListName, Vec<Arc<Track>>),
    /// A song may be in a list several times: which of them, from 0.
    Remove(ListName, Vec<(Arc<Track>, usize)>),
    /// These come before that one, or before the next if it is gone meanwhile; none: to the end.
    Order(ListName, Vec<(Arc<Track>, usize)>, Vec<(Arc<Track>, usize)>),
    Rename(ListName, String),
    Delete(ListName),
    /// Its rules are these now; a new playlist, if there is none with its identity.
    Smart(Smart),
    /// The songs that go by its rules by now.
    Refresh(Smart),
    Edit(Vec<Arc<Track>>, Edit),
    /// Off the iPod, with their files.
    DeleteSongs(Vec<Arc<Track>>),
    /// Photos off the iPod.
    DeletePhotos(Vec<Listed>),
    /// Songs without a file, songs that are there twice, and files without a song go.
    Cure(Cure),
    /// These tags are written in the other way.
    Tidy(Vec<Fix>),
    /// The list as it was before the last change; or else before the very first one. It is that old, by its file: another
    /// change may have come in between.
    Restore { first: bool, age: i64 },
}

/// One that is being written.
pub struct Changing(Option<JoinHandle<()>>);

impl Changing {
    /// `tell` hears what was done, or why it wasn't. `data` is where it is noted which files are to be deleted. The
    /// smart playlists of this iPod get the songs that go by their rules, since it is written anyway.
    pub fn start(root: PathBuf, change: Change, smarts: Vec<Smart>, data: PathBuf, tell: impl FnOnce(Result<String, String>) + Send + 'static) -> Changing {
        let run = move || {
            let done = apply(&root, &change, &smarts, &data);
            tell(done.and_then(|said| ipod::settle(&root).map(|()| said)));
        };
        Changing(Some(std::thread::Builder::new().name("changing".into()).spawn(run).expect("a thread")))
    }
}

impl Drop for Changing {
    /// Never leave in the middle.
    fn drop(&mut self) {
        if let Some(thread) = self.0.take() {
            let _ = thread.join();
        }
    }
}

fn apply(root: &Path, change: &Change, smarts: &[Smart], data: &Path) -> Result<String, String> {
    // One of them says where a good list is: it must be heard.
    let there = |why: Error| if root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_)) { why.to_string() } else { t("The iPod was disconnected").into() };
    if let Change::Restore { first, age } = change {
        // The one that is there may be damaged: that is no reason not to go back.
        if !ipod::may_write(root) {
            return Err(t("This is a test: a real iPod is only read").into());
        }
        let copy = &put::copies(root)[*first as usize];
        let now = ipod::age(copy).ok_or(t("That copy of the song list isn't there any more"))?;
        // FAT32 counts in steps of two seconds.
        if now.abs_diff(*age) > 2 {
            return Err(t("The iPod's list was changed meanwhile. Look once more which one is to come back").into());
        }
        let device = Device::find(root, ipod::space(root).map_or(0, |s| s.1)).ok_or(t("The iPod isn't there"))?;
        let songs = put::go_back(device, copy).map_err(there)?;
        return Ok(say!("The earlier song list is back, with {}", count(songs, "song")));
    }
    if let Change::DeletePhotos(photos) = change {
        return album::delete(root, photos);
    }
    let mut writer = copy::open(root)?;
    let library = writer.library().map_err(there)?;
    if let Change::DeleteSongs(songs) = change {
        // Those that aren't listed any more are deleted already.
        let find = finder(&library);
        let (songs, ids): (Vec<&Arc<Track>>, HashSet<u32>) = songs.iter().filter_map(|s| Some((s, find(s)?))).unzip();
        if ids.is_empty() {
            return Err(t("They aren't in the iPod's list any more").into());
        }
        let mut left = Left::clean(data, &writer);
        left.add(writer.remove(&ids).map_err(there)?);
        smart::refresh(&mut writer, smarts, days::now());
        let saved = writer.save();
        let is_there = root.join("iPod_Control").is_dir();
        // Those that couldn't be deleted now are tried again the next time, unless they are listed then.
        if is_there && saved.as_ref().is_ok_and(|s| s.left == 0) {
            left.settle();
        }
        let left = saved.map_err(there)?.left;
        let done = match &songs[..] {
            [one] => say!("“{}” was deleted from the iPod", one.title),
            all => say!("{} were deleted from the iPod", count(all.len(), if all.iter().all(|t| t.film) { "video" } else { "song" })),
        };
        return Ok(match left {
            0 => done,
            _ if !is_there => say!("{}, but it was disconnected before all of the files were. The rest goes the next time", done),
            1 => say!("{}, but one file is still there. It goes the next time", done),
            n => say!("{}, but {} files are still there. They go the next time", done, n),
        });
    }
    if let Change::Smart(smart) | Change::Refresh(smart) = change {
        let is_there = library.playlists.iter().find(|p| p.pid == smart.pid && !p.is_master);
        let is_new = matches!(change, Change::Smart(_));
        match is_there {
            None if !is_new => return Err(gone(&smart.name)),
            None => writer.database().create_playlist_as(&smart.name, smart.pid).map_err(|e| e.to_string())?,
            Some(list) if is_new && list.name != smart.name => drop(writer.database().rename_playlist(smart.pid, &smart.name)),
            Some(_) => {}
        }
        let done = match (smart::put(&mut writer, smart, days::now()), is_there) {
            (Put::Gone, _) => return Err(say!("“{}” can't be a smart playlist", smart.name)),
            (Put::New(n) | Put::Same(n), None) => made(&smart.name, n),
            (Put::Same(n), _) if !is_new => say!("“{}” is up to date, with {}", smart.name, count(n, "song")),
            (Put::New(n) | Put::Same(n), _) => say!("“{}” has {} now", smart.name, count(n, "song")),
        };
        smart::refresh(&mut writer, smarts, days::now());
        writer.save().map_err(there)?;
        return Ok(done);
    }
    if let Change::Cure(wish) = change {
        return cure(writer, wish, smarts, data).map_err(there);
    }
    if let Change::Tidy(fixes) = change {
        let edits = tidy::edits(&library.tracks, fixes);
        for (id, new) in &edits {
            if !writer.database().edit_track(*id, &tidy::edit(new)) {
                return Err(t("Its song list doesn't let these songs be changed").into());
            }
        }
        if edits.is_empty() {
            return Err(t("There was nothing left to tidy").into());
        }
        smart::refresh(&mut writer, smarts, days::now());
        writer.save().map_err(there)?;
        return Ok(if edits.len() == 1 { t("1 song was tidied").into() } else { say!("{} were tidied", count(edits.len(), "song")) });
    }
    let db = writer.database();
    let list = |(pid, name): &ListName| library.playlists.iter().find(|p| p.pid == *pid && *pid != 0 && !p.is_master).ok_or_else(|| gone(name));
    let done = match change {
        Change::NewList(name, songs) => {
            let ids = ids(&library, songs)?;
            let pid = db.create_playlist(name).map_err(|e| e.to_string())?;
            db.add_to_playlist(pid, &ids);
            made(name, ids.len())
        }
        Change::Add(to, songs) => {
            let known: HashSet<u32> = list(to)?.tracks.iter().copied().collect();
            let ids = ids(&library, songs)?;
            let new: Vec<_> = ids.iter().copied().filter(|i| !known.contains(i)).collect();
            db.add_to_playlist(to.0, &new);
            added(songs, new.len(), &to.1)
        }
        Change::Remove(from, songs) => {
            let all = &list(from)?.tracks;
            let find = finder(&library);
            let gone = places(all, songs, |t| find(t));
            if gone.is_empty() {
                return Err(not_in(songs, &from.1));
            }
            let rest: Vec<u32> = without(all, &gone);
            let ids: HashSet<u32> = gone.iter().map(|i| all[*i]).collect();
            if rest.iter().any(|id| ids.contains(id)) {
                db.set_playlist(from.0, &rest);
            } else {
                db.remove_from_playlist(from.0, &ids);
            }
            removed(songs, gone.len(), &from.1)
        }
        Change::Order(which, songs, before) => {
            let all = &list(which)?.tracks;
            let find = finder(&library);
            let new = ordered(all, songs, before, |t| find(t)).ok_or_else(|| not_there(all, songs, &which.1, |t| find(t)))?;
            if all.iter().collect::<HashSet<_>>().len() == all.len() {
                // So each entry keeps what the iPod or iTunes noted there.
                db.reorder_playlist(which.0, &new);
            } else {
                db.set_playlist(which.0, &new);
            }
            db.sort_by_hand(which.0);
            reordered(&which.1)
        }
        Change::Rename(from, name) => {
            list(from)?;
            db.rename_playlist(from.0, name);
            renamed(&from.1, name)
        }
        Change::Delete(which) => {
            list(which)?;
            db.remove_playlist(which.0);
            deleted(&which.1)
        }
        Change::Edit(songs, edit) => {
            let new = TrackEdit {
                title: edit.title.as_deref(),
                artist: edit.artist.as_deref(),
                album: edit.album.as_deref(),
                album_artist: edit.album_artist.as_deref(),
                genre: edit.genre.as_deref(),
                composer: edit.composer.as_deref(),
                year: edit.year,
                track_number: edit.track,
                disc_number: edit.disc,
                rating: edit.stars.map(|s| s.min(5) * 20),
                ..TrackEdit::default()
            };
            for (id, song) in ids(&library, songs)?.into_iter().zip(songs) {
                if !db.edit_track(id, &new) {
                    return Err(say!("“{}” can't be changed", song.title));
                }
            }
            match &songs[..] {
                [one] if *edit == (Edit { stars: edit.stars, ..Edit::default() }) => match edit.stars.unwrap_or(0) {
                    0 => say!("“{}” has no stars now", one.title),
                    1 => say!("“{}” has one star now", one.title),
                    n => say!("“{}” has {} stars now", one.title, n),
                },
                [one] => say!("“{}” was changed", edit.title.as_ref().unwrap_or(&one.title)),
                all => say!("{} were changed", count(all.len(), "song")),
            }
        }
        Change::DeleteSongs(_) | Change::Smart(_) | Change::Refresh(_) | Change::Cure(_) | Change::Tidy(_) | Change::DeletePhotos(_) | Change::Restore { .. } => unreachable!("done above"),
    };
    smart::refresh(&mut writer, smarts, days::now());
    writer.save().map_err(there)?;
    Ok(done)
}

impl Change {
    /// The files that go with it: nothing may play them.
    pub fn files(&self, root: &Path) -> Vec<PathBuf> {
        match self {
            Change::DeleteSongs(songs) => songs.iter().map(|t| t.path.clone()).collect(),
            Change::Cure(cure) => cure.files(root),
            _ => vec![],
        }
    }
}

/// What was found is looked for once more: only what is still so is put right.
fn cure(mut writer: Writer, wish: &Cure, smarts: &[Smart], data: &Path) -> Result<String, Error> {
    let refused = |why: String| Error::Refused(why);
    if doctor::is_in_use(&writer.device().root) {
        return Err(refused(t("Another program is working with this iPod. Close it first").into()));
    }
    let mut left = Left::clean(data, &writer);
    let library = writer.library()?;
    let now = doctor::still(wish, &doctor::examine(writer.device(), &library, false).map_err(refused)?);
    let extra: Vec<_> = now.copies.iter().flat_map(|c| &c.1).collect();
    if now == Cure::default() {
        return Err(refused(t("There was nothing left to put right").into()));
    }
    // Nothing names these: they go at once, and make room.
    let strays: Vec<_> = now.strays.iter().map(|s| (s.location.clone(), s.size.min(u32::MAX as u64) as u32)).collect();
    let stuck = writer.clean(strays).len();
    doctor::merge(&mut writer, &now.copies).map_err(refused)?;
    let ids: HashSet<u32> = now.missing.iter().chain(extra.iter().copied()).map(|t| t.id).collect();
    left.add(writer.remove(&ids)?);
    smart::refresh(&mut writer, smarts, days::now());
    let root = writer.device().root.clone();
    let saved = writer.save();
    if root.join("iPod_Control").is_dir() && saved.as_ref().is_ok_and(|s| s.left == 0) {
        left.settle();
    }
    let still = saved?.left + stuck;
    let several = |n: usize, one: &'static str, all: &'static str| (n > 0).then(|| fill(t(if n == 1 { one } else { all }), &[&n]));
    let done = [
        several(now.missing.len(), "1 song without a file", "{} songs without a file"),
        several(extra.len(), "1 copy", "{} copies"),
        several(now.strays.len() - stuck, "1 stray file", "{} stray files"),
    ];
    let done: Vec<String> = done.into_iter().flatten().collect();
    let done = match &done[..] {
        [] => t("Nothing could be deleted").to_string(),
        [one] => say!("Gone from the iPod: {}", one),
        [all @ .., last] => say!("Gone from the iPod: {} and {}", all.join(", "), last),
    };
    Ok(match still {
        0 => done,
        1 => say!("{}. One file couldn't be deleted", done),
        n => say!("{}. {} files couldn't be deleted", done, n),
    })
}

pub fn gone(list: &str) -> String {
    say!("The playlist “{}” isn't there any more", list)
}

pub fn not_in(songs: &[(Arc<Track>, usize)], list: &str) -> String {
    if let [(one, _)] = songs { say!("“{}” isn't in “{}” any more", one.title, list) } else { say!("They aren't in “{}” any more", list) }
}

/// Why they can't be put elsewhere.
pub fn not_there<T: PartialEq>(all: &[T], songs: &[(Arc<Track>, usize)], list: &str, name: impl Fn(&Track) -> Option<T>) -> String {
    if places(all, songs, name).is_empty() { not_in(songs, list) } else { say!("“{}” has changed meanwhile", list) }
}

/// Where these songs are in a list, in its order; those that aren't there any more are left out.
pub fn places<T: PartialEq>(all: &[T], songs: &[(Arc<Track>, usize)], name: impl Fn(&Track) -> Option<T>) -> Vec<usize> {
    let place = |(song, which): &(Arc<Track>, usize)| {
        let name = name(song)?;
        all.iter().enumerate().filter(|(_, t)| **t == name).nth(*which).map(|(i, _)| i)
    };
    let mut places: Vec<usize> = songs.iter().filter_map(place).collect();
    places.sort_unstable();
    places.dedup();
    places
}

pub fn without<T: Clone>(all: &[T], gone: &[usize]) -> Vec<T> {
    all.iter().enumerate().filter(|(i, _)| gone.binary_search(i).is_err()).map(|(_, t)| t.clone()).collect()
}

/// The list with these songs before the first of those that is there, or at its end if none is named. None if they
/// aren't there any more.
pub fn ordered<T: PartialEq + Clone>(all: &[T], songs: &[(Arc<Track>, usize)], before: &[(Arc<Track>, usize)], name: impl Fn(&Track) -> Option<T>) -> Option<Vec<T>> {
    let moved = places(all, songs, &name);
    let before = if before.is_empty() { all.len() } else { before.iter().find_map(|one| places(all, std::slice::from_ref(one), &name).first().copied())? };
    let at = (0..before).filter(|i| moved.binary_search(i).is_err()).count();
    let mut new = without(all, &moved);
    new.splice(at..at, moved.iter().map(|i| all[*i].clone()));
    (!moved.is_empty()).then_some(new)
}

pub fn made(list: &str, songs: usize) -> String {
    if songs == 0 { say!("“{}” was made", list) } else { say!("“{}” was made, with {}", list, count(songs, "song")) }
}

/// `new` of them weren't in it yet.
pub fn added(songs: &[Arc<Track>], new: usize, list: &str) -> String {
    match (songs, new) {
        ([one], 0) => say!("“{}” is in “{}” already", one.title, list),
        (_, 0) => say!("They are all in “{}” already", list),
        ([one], _) => say!("“{}” was added to “{}”", one.title, list),
        (_, 1) => say!("1 song was added to “{}”", list),
        (_, n) => say!("{} songs were added to “{}”", n, list),
    }
}

pub fn removed(songs: &[(Arc<Track>, usize)], n: usize, list: &str) -> String {
    match songs {
        [(one, _)] => say!("“{}” was taken out of “{}”", one.title, list),
        _ if n == 1 => say!("1 song was taken out of “{}”", list),
        _ => say!("{} songs were taken out of “{}”", n, list),
    }
}

pub fn reordered(list: &str) -> String {
    say!("“{}” is in its new order", list)
}

pub fn renamed(from: &str, to: &str) -> String {
    say!("“{}” is “{}” now", from, to)
}

pub fn deleted(list: &str) -> String {
    say!("The playlist “{}” was deleted, its songs are still there", list)
}

/// The songs' numbers in the list as it is now: another program may have written it since it was read.
fn ids(library: &Library, songs: &[Arc<Track>]) -> Result<Vec<u32>, String> {
    let find = finder(library);
    songs.iter().map(|s| find(s).ok_or_else(|| say!("“{}” isn't in the iPod's list any more", s.title))).collect()
}

/// What says the number of a song in this list.
pub fn finder(library: &Library) -> impl Fn(&Track) -> Option<u32> {
    let by_id: HashMap<u32, _> = library.tracks.iter().map(|t| (t.id, t)).collect();
    move |song| {
        let lasting = song.art.0;
        // Without a lasting number the title has to do.
        let same_title = |title: &Option<String>| title.as_deref().map(str::trim).is_none_or(|t| t.is_empty() || t == song.title);
        if by_id.get(&song.id).is_some_and(|t| t.dbid == lasting && (lasting != 0 || same_title(&t.title))) {
            return Some(song.id);
        }
        let mut same = library.tracks.iter().filter(|t| t.dbid == lasting && lasting != 0);
        same.next().filter(|_| same.next().is_none()).map(|t| t.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipod;

    /// An iPod with a list of its own in a folder of its own.
    fn made(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mixtape-change-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in ["iPod_Control/iTunes", "iPod_Control/Device", "iPod_Control/Music/F00"] {
            std::fs::create_dir_all(root.join(f)).unwrap();
        }
        std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: M9807\n").unwrap();
        std::fs::write(root.join("iPod_Control/iTunes/iTunesDB"), mixtape_core::sample::database(5)).unwrap();
        root
    }

    #[test]
    fn a_song_that_is_there_twice() {
        let song = |i: usize| Arc::new(Track::named(&i.to_string(), "a", "b"));
        let name = |t: &Track| t.title.parse::<usize>().ok();
        let all = [1, 2, 1, 3, 1];
        let of = |songs: &[(usize, usize)]| songs.iter().map(|(i, which)| (song(*i), *which)).collect::<Vec<_>>();
        assert_eq!(places(&all, &of(&[(1, 2), (2, 0), (1, 0), (1, 3), (4, 0)]), name), [0, 1, 4]);
        assert_eq!(without(&all, &[0, 4]), [2, 1, 3]);
        let order = |songs: &[(usize, usize)], before: &[(usize, usize)]| ordered(&all, &of(songs), &of(before), name);
        assert_eq!(order(&[(1, 1)], &[(2, 0)]).unwrap(), [1, 1, 2, 3, 1]);
        assert_eq!(order(&[(3, 0)], &[(1, 0)]).unwrap(), [3, 1, 2, 1, 1]);
        assert_eq!(order(&[(1, 0), (1, 1)], &[]).unwrap(), [2, 3, 1, 1, 1]);
        // Before one of themselves is where that one is.
        assert_eq!(order(&[(1, 0), (3, 0)], &[(3, 0)]).unwrap(), [2, 1, 1, 3, 1]);
        // The next one, if that one is gone.
        assert_eq!(order(&[(1, 0)], &[(4, 0), (1, 3), (3, 0), (1, 2)]).unwrap(), [2, 1, 1, 3, 1]);
        assert!(order(&[(4, 0)], &[]).is_none() && order(&[(1, 0)], &[(4, 0)]).is_none());
        assert_eq!(not_there(&all, &of(&[(1, 0)]), "x", name), "“x” has changed meanwhile");
        assert_eq!(not_there(&all, &of(&[(4, 0)]), "x", name), "“4” isn't in “x” any more");
    }

    #[test]
    fn songs_and_playlists_are_changed() {
        let root = made("all");
        let look = || ipod::look(&root, &root).unwrap();
        let apply = |change: Change| apply(&root, &change, &[], &root);
        let first = look();
        let (songs, titles) = (first.songs.clone(), |l: &ipod::List| l.songs.iter().map(|t| t.title.clone()).collect::<Vec<_>>());
        assert_eq!((songs.len(), first.refuses.clone(), first.playlists.len()), (5, None, 0));

        assert_eq!(apply(Change::NewList("Őszi".into(), songs[..2].to_vec())).unwrap(), "“Őszi” was made, with 2 songs");
        assert_eq!(apply(Change::NewList("Üres".into(), vec![])).unwrap(), "“Üres” was made");
        let now = look();
        let name = |i: usize| (now.playlists[i].pid, now.playlists[i].name.clone());
        let (one, two) = (name(0), name(1));
        assert_eq!((one.1.as_str(), titles(&now.playlists[0]), titles(&now.playlists[1]).len()), ("Őszi", vec![songs[0].title.clone(), songs[1].title.clone()], 0));
        assert_eq!(apply(Change::Add(one.clone(), songs[1..4].to_vec())).unwrap(), "2 songs were added to “Őszi”");
        assert_eq!(apply(Change::Add(one.clone(), songs[..1].to_vec())).unwrap(), format!("“{}” is in “Őszi” already", songs[0].title));
        assert_eq!(apply(Change::Add(two.clone(), songs[4..].to_vec())).unwrap(), format!("“{}” was added to “Üres”", songs[4].title));
        apply(Change::Remove(one.clone(), vec![(songs[1].clone(), 0)])).unwrap();
        assert!(apply(Change::Remove(one.clone(), vec![(songs[1].clone(), 0)])).unwrap_err().contains("any more"));
        // Another order, and there and back again; then several out at once, of which one isn't there.
        let order = |moved: &[usize], before: Option<usize>| {
            apply(Change::Order(one.clone(), moved.iter().map(|i| (songs[*i].clone(), 0)).collect(), before.into_iter().map(|i| (songs[i].clone(), 0)).collect())).map(|_| titles(&look().playlists[0]))
        };
        let named = |all: &[usize]| all.iter().map(|i| songs[*i].title.clone()).collect::<Vec<_>>();
        assert_eq!(order(&[3], Some(0)).unwrap(), named(&[3, 0, 2]));
        assert_eq!(order(&[3, 0], None).unwrap(), named(&[2, 3, 0]));
        assert!(order(&[4], None).is_err() && order(&[2], Some(4)).is_err());
        assert_eq!(order(&[2], None).unwrap(), named(&[3, 0, 2]));
        assert_eq!(apply(Change::Remove(one.clone(), vec![(songs[2].clone(), 0), (songs[1].clone(), 0), (songs[3].clone(), 0)])).unwrap(), "2 songs were taken out of “Őszi”");
        assert_eq!(titles(&look().playlists[0]), named(&[0]));
        apply(Change::Add(one.clone(), songs[2..4].to_vec())).unwrap();
        apply(Change::Rename(one.clone(), "Tavaszi".into())).unwrap();
        let now = look();
        assert_eq!((now.playlists[0].name.as_str(), titles(&now.playlists[0])), ("Tavaszi", [0, 2, 3].map(|i| songs[i].title.clone()).to_vec()));
        apply(Change::Delete(one.clone())).unwrap();
        assert!(apply(Change::Rename(one, "x".into())).unwrap_err().contains("isn't there any more"));
        assert_eq!((look().playlists.len(), look().songs.len()), (1, 5));

        // One song, then several; what isn't named stays.
        let edit = Edit { title: Some("Új cím".into()), year: Some(1999), track: Some(7), stars: Some(4), genre: Some("Rock".into()), ..Edit::default() };
        assert_eq!(apply(Change::Edit(songs[..1].to_vec(), edit)).unwrap(), "“Új cím” was changed");
        assert_eq!(apply(Change::Edit(songs[..3].to_vec(), Edit { album: Some("Közös".into()), album_artist: Some("Mind".into()), ..Edit::default() })).unwrap(), "3 songs were changed");
        let now = look();
        let more = now.songs[0].more.as_ref().unwrap();
        assert_eq!((now.songs[0].title.as_str(), &now.songs[0].artist, more.year, more.track, more.stars, more.genre.as_str(), more.album_artist.as_str()), ("Új cím", &songs[0].artist, 1999, 7, 4, "Rock", "Mind"));
        assert!(now.songs[..3].iter().all(|t| t.album == "Közös" && t.album_artist == "Mind") && now.songs[3] == songs[3] && now.songs[2].title == songs[2].title);
        // An empty text removes it.
        apply(Change::Edit(songs[..1].to_vec(), Edit { genre: Some(String::new()), stars: Some(0), ..Edit::default() })).unwrap();
        let more = look().songs[0].more.clone().unwrap();
        assert_eq!((more.genre.as_str(), more.stars, more.year), ("", 0, 1999));

        // A song that isn't there, one whose number has changed meanwhile, and no iPod.
        let other = |id: u32, lasting: u64| {
            let mut t = Track::clone(&songs[2]);
            (t.id, t.art.0) = (id, lasting);
            vec![Arc::new(t)]
        };
        let before = std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap();
        assert!(apply(Change::Add(two.clone(), other(songs[2].id, 12345))).is_err() && apply(Change::NewList("x".into(), other(0, 0))).is_err());
        assert_eq!(std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap(), before);
        apply(Change::Add(two, other(songs[3].id, songs[2].art.0))).unwrap();
        assert_eq!(titles(&look().playlists[0]), [songs[4].title.clone(), songs[2].title.clone()]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(apply(Change::NewList("x".into(), vec![])).is_err());
    }

    #[test]
    fn songs_are_deleted_with_their_files() {
        let root = made("delete");
        let note = root.join("unfinished.json");
        let look = || ipod::look(&root, &root).unwrap();
        let file = |i: u32| root.join(format!("iPod_Control/Music/F00/{i}.mp3"));
        (1..=5).for_each(|i| std::fs::write(file(i), "music").unwrap());
        let songs = look().songs;
        let delete = |songs: &[Arc<Track>]| apply(&root, &Change::DeleteSongs(songs.to_vec()), &[], &root);
        assert_eq!(delete(&songs[..1]).unwrap(), format!("“{}” was deleted from the iPod", songs[0].title));
        assert_eq!((look().songs.len(), file(1).exists(), file(2).exists(), note.exists()), (4, false, true, false));
        assert!(delete(&songs[..1]).unwrap_err().contains("any more") && look().songs.len() == 4);

        // Something holds a file (only Windows lets it): it stays for now, and is noted. The next deleting takes it along.
        #[cfg(windows)]
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::File::options().read(true), 1).open(file(2)).unwrap();
        let (says, left) = if cfg!(windows) { ("2 songs were deleted from the iPod, but one file is still there. It goes the next time", true) } else { ("2 songs were deleted from the iPod", false) };
        // The first is gone already: that is no reason to keep the others.
        assert_eq!(delete(&songs[..3]).unwrap(), says);
        assert_eq!((look().songs.len(), file(2).exists(), file(3).exists(), note.exists()), (2, left, false, left));
        #[cfg(windows)]
        drop(held);
        assert_eq!(delete(&songs[3..4]).unwrap(), format!("“{}” was deleted from the iPod", songs[3].title));
        assert_eq!((look().songs.len(), file(2).exists(), file(4).exists(), file(5).exists(), note.exists()), (1, false, false, true, false));
        // The list can't be written: the file stays, whatever the note says.
        let list = root.join("iPod_Control/iTunes/iTunesDB");
        std::fs::create_dir_all(list.with_file_name("iTunesDB.tmp")).unwrap();
        assert!(delete(&songs[4..]).is_err());
        assert_eq!((look().songs.len(), file(5).exists()), (1, true));
        std::fs::remove_dir(list.with_file_name("iTunesDB.tmp")).unwrap();
        drop(Left::clean(&root, &copy::open(&root).unwrap()));
        assert_eq!((file(5).exists(), note.exists()), (true, false));
        assert!(delete(&songs[4..]).is_ok() && !file(5).exists() && !note.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
