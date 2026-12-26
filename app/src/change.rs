//! Changes to playlists, and to what an iPod says of its songs. The songs' files stay as they are. Here they are made
//! on an iPod, see [`crate::lists`] for this computer.

use crate::copy;
use crate::left::Left;
use crate::library::Track;
use mixtape_core::Error;
use mixtape_core::edit::TrackEdit;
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
    Remove(ListName, Arc<Track>, usize),
    Rename(ListName, String),
    Delete(ListName),
    Edit(Vec<Arc<Track>>, Edit),
    /// Off the iPod, with their files.
    DeleteSongs(Vec<Arc<Track>>),
}

/// One that is being written.
pub struct Changing(Option<JoinHandle<()>>);

impl Changing {
    /// `tell` hears what was done, or why it wasn't. `data` is where it is noted which files are to be deleted.
    pub fn start(root: PathBuf, change: Change, data: PathBuf, tell: impl FnOnce(Result<String, String>) + Send + 'static) -> Changing {
        let run = move || tell(apply(&root, &change, &data));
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

fn apply(root: &Path, change: &Change, data: &Path) -> Result<String, String> {
    // One of them says where a good list is: it must be heard.
    let there = |why: Error| if root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_)) { why.to_string() } else { "The iPod was disconnected".into() };
    let mut writer = copy::open(root)?;
    let library = writer.library().map_err(there)?;
    if let Change::DeleteSongs(songs) = change {
        // Those that aren't listed any more are deleted already.
        let find = finder(&library);
        let (songs, ids): (Vec<&Arc<Track>>, HashSet<u32>) = songs.iter().filter_map(|s| Some((s, find(s)?))).unzip();
        if ids.is_empty() {
            return Err("They aren't in the iPod's list any more".into());
        }
        let mut left = Left::clean(data, &writer);
        left.add(writer.remove(&ids).map_err(there)?);
        let saved = writer.save();
        let is_there = root.join("iPod_Control").is_dir();
        // Those that couldn't be deleted now are tried again the next time, unless they are listed then.
        if is_there && saved.as_ref().is_ok_and(|s| s.left == 0) {
            left.settle();
        }
        let left = saved.map_err(there)?.left;
        let done = match &songs[..] {
            [one] => format!("“{}” was deleted from the iPod", one.title),
            all => format!("{} were deleted from the iPod", count(all.len())),
        };
        return Ok(match left {
            0 => done,
            _ if !is_there => format!("{done}, but it was disconnected before all of the files were. The rest goes the next time"),
            1 => format!("{done}, but one file is still there. It goes the next time"),
            n => format!("{done}, but {n} files are still there. They go the next time"),
        });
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
        Change::Remove(from, song, which) => {
            let mut all = list(from)?.tracks.clone();
            let id = ids(&library, std::slice::from_ref(song))?[0];
            let places: Vec<usize> = (0..all.len()).filter(|i| all[*i] == id).collect();
            let at = *places.get(*which).ok_or_else(|| not_in(song, &from.1))?;
            if places.len() == 1 {
                db.remove_from_playlist(from.0, &HashSet::from([id]));
            } else {
                all.remove(at);
                db.set_playlist(from.0, &all);
            }
            removed(song, &from.1)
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
                    return Err(format!("“{}” can't be changed", song.title));
                }
            }
            match &songs[..] {
                [one] => format!("“{}” was changed", edit.title.as_ref().unwrap_or(&one.title)),
                all => format!("{} were changed", count(all.len())),
            }
        }
        Change::DeleteSongs(_) => unreachable!("done above"),
    };
    writer.save().map_err(there)?;
    Ok(done)
}

pub fn gone(list: &str) -> String {
    format!("The playlist “{list}” isn't there any more")
}

pub fn not_in(song: &Track, list: &str) -> String {
    format!("“{}” isn't in “{list}” any more", song.title)
}

pub fn made(list: &str, songs: usize) -> String {
    format!("“{list}” was made{}", if songs == 0 { String::new() } else { format!(", with {}", count(songs)) })
}

/// `new` of them weren't in it yet.
pub fn added(songs: &[Arc<Track>], new: usize, list: &str) -> String {
    match (songs, new) {
        ([one], 0) => format!("“{}” is in “{list}” already", one.title),
        (_, 0) => format!("They are all in “{list}” already"),
        ([one], _) => format!("“{}” was added to “{list}”", one.title),
        (_, 1) => format!("1 song was added to “{list}”"),
        (_, n) => format!("{n} songs were added to “{list}”"),
    }
}

pub fn removed(song: &Track, list: &str) -> String {
    format!("“{}” was taken out of “{list}”", song.title)
}

pub fn renamed(from: &str, to: &str) -> String {
    format!("“{from}” is “{to}” now")
}

pub fn deleted(list: &str) -> String {
    format!("The playlist “{list}” was deleted, its songs are still there")
}

fn count(n: usize) -> String {
    if n == 1 { "1 song".into() } else { format!("{n} songs") }
}

/// The songs' numbers in the list as it is now: another program may have written it since it was read.
fn ids(library: &Library, songs: &[Arc<Track>]) -> Result<Vec<u32>, String> {
    let find = finder(library);
    songs.iter().map(|s| find(s).ok_or_else(|| format!("“{}” isn't in the iPod's list any more", s.title))).collect()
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
    fn songs_and_playlists_are_changed() {
        let root = made("all");
        let look = || ipod::look(&root, &root).unwrap();
        let apply = |change: Change| apply(&root, &change, &root);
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
        apply(Change::Remove(one.clone(), songs[1].clone(), 0)).unwrap();
        assert!(apply(Change::Remove(one.clone(), songs[1].clone(), 0)).unwrap_err().contains("any more"));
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
        let delete = |songs: &[Arc<Track>]| apply(&root, &Change::DeleteSongs(songs.to_vec()), &root);
        assert_eq!(delete(&songs[..1]).unwrap(), format!("“{}” was deleted from the iPod", songs[0].title));
        assert_eq!((look().songs.len(), file(1).exists(), file(2).exists(), note.exists()), (4, false, true, false));
        assert!(delete(&songs[..1]).unwrap_err().contains("any more") && look().songs.len() == 4);

        // Something holds a file: it stays for now, and is noted. The next deleting takes it along.
        let hold = |i: u32| std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::File::options().read(true), 1).open(file(i)).unwrap();
        let held = hold(2);
        // The first is gone already: that is no reason to keep the others.
        assert_eq!(delete(&songs[..3]).unwrap(), "2 songs were deleted from the iPod, but one file is still there. It goes the next time");
        assert_eq!((look().songs.len(), file(2).exists(), file(3).exists(), note.exists()), (2, true, false, true));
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
