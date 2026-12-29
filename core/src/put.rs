//! Writing to an iPod: songs, and changes to what its database says. First the files, then the database that lists
//! them. Until the database is written, all that was copied can be taken back, and is, if anything goes wrong.

use crate::artwork::Picture;
use crate::covers::Covers;
use crate::pictures::Size;
use crate::words;
use crate::device::{Device, Generation, Generation::*, System};
use crate::edit::{Database, NewTrack, TrackEdit};
use crate::play_counts::{self, Entry};
use crate::read::{Library, Track};
use crate::safe_write::{self, Expected};
use crate::sign::{self, Scheme};
use crate::{Error, Result, mac_time};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What the iPod is told about a song.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub composer: String,
    pub year: u32,
    pub track_number: u32,
    pub total_tracks: u32,
    pub disc_number: u32,
    pub total_discs: u32,
    pub length_ms: u32,
    pub bitrate: u32,
    pub sample_rate: u32,
    /// "AAC audio file".
    pub kind: &'static str,
    pub has_lyrics: bool,
    /// It is a video.
    pub film: bool,
}

/// Why nothing is ever written to this iPod; None if it may be.
pub fn refusal(device: &Device, system: &System) -> Option<String> {
    let model = device.model.unwrap_or("iPod");
    Some(match (system, device.scheme, device.signature_matches) {
        (System::Encore(_) | System::Rockbox(_), ..) => crate::say!("This iPod runs {}, and its songs can't be changed from here yet", system.name().unwrap_or_default()),
        _ if device.generation == Generation::Unknown => words::t("It isn't known which iPod this is, so nothing is written to it").into(),
        _ if device.generation == Generation::Shuffle => words::t("An iPod shuffle can't be written to yet").into(),
        // The later ones want it signed: if it isn't, something is wrong already.
        (_, Scheme::None, _) if matches!(device.generation, Fourth | Photo | Mini1 | Mini2 | Video | Nano1 | Nano2) => return None,
        (_, Scheme::Hash58, Some(true)) if !matches!(device.generation, Nano5 | Nano6 | Nano7) => return None,
        (_, Scheme::Hash58, None) if device.guid.is_none() => crate::say!("This {} wants its list signed, but the ID that this needs isn't known", model),
        // It would show no songs at all afterwards.
        (_, Scheme::None | Scheme::Hash58, _) if !matches!(device.generation, Nano5 | Nano6 | Nano7) => crate::say!("This {} wants its list signed, and that can't be done for it yet", model),
        _ => crate::say!("The song list of an {} can't be signed, so nothing is written to it", model),
    })
}

/// What an iPod says when it is asked what it is, over its cable.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// The property list that iTunes asks for, too, and keeps as "SysInfoExtended".
    List(Vec<u8>),
    /// Only its FireWire GUID.
    Guid(String),
}

/// Nothing is written to it only because it isn't known well enough: it may know better itself.
pub fn may_know(device: &Device, system: &System) -> bool {
    let has_no_id = device.scheme == Scheme::Hash58 && device.guid.is_none();
    *system == System::Apple && (device.generation == Generation::Unknown || has_no_id) && refusal(device, system).is_some()
}

/// Keep on the iPod what it said, if its songs can be changed with that. If not, nothing is written.
pub fn introduce(device: &Device, drive_bytes: u64, said: &Said) -> Result<Device> {
    let folder = device.root.join("iPod_Control").join("Device");
    let (name, bytes) = match said {
        Said::List(list) => ("SysInfoExtended", list.clone()),
        Said::Guid(guid) => {
            // One more line after those that are there.
            let mut lines = fs::read(folder.join("SysInfo")).unwrap_or_default();
            lines.truncate(lines.iter().rposition(|b| !b.is_ascii_whitespace() && *b != 0).map_or(0, |i| i + 1));
            if !lines.is_empty() {
                lines.push(b'\n');
            }
            lines.extend(format!("FirewireGuid: 0x{guid}\n").bytes());
            ("SysInfo", lines)
        }
    };
    let find = |instead| Device::find_with(&device.root, drive_bytes, instead).ok_or_else(|| Error::Refused(words::t("The iPod isn't there any more").into()));
    let system = System::find(&device.root);
    let known = find(Some((name, &bytes)))?;
    if known.signature_matches == Some(false) {
        return Err(Error::Refused(words::t("The ID that the iPod says doesn't fit its song list, so nothing was written to it").into()));
    }
    if let Some(why) = refusal(&known, &system) {
        return Err(Error::Refused(crate::say!("What the iPod says doesn't help: {}", why)));
    }
    safe_write::write_plain(&folder.join(name), &bytes)?;
    find(None).and_then(|now| match refusal(&now, &system) {
        None => Ok(now),
        Some(why) => Err(Error::NotVerified(why)),
    })
}

/// An iPod that is being changed. Dropped without [`Writer::save`], the files it copied are deleted again.
pub struct Writer {
    device: Device,
    database: Database,
    /// The database as it was, to see that nobody else has written it meanwhile.
    was: Vec<u8>,
    warnings: usize,
    /// So many master playlists there are to be once it is written.
    masters: usize,
    /// The database with what the iPod itself has counted, before anything else is changed.
    counted: Vec<u8>,
    /// That is all of what its file says, so the file has to go.
    is_counted: bool,
    /// The lists that were made on the iPod itself, and their files. It forgets them when its database changes. They are
    /// empty if they may belong to another database.
    on_the_go: Vec<(PathBuf, Vec<u32>)>,
    /// The same as they will be in the new database.
    made_there: Vec<Vec<u32>>,
    /// The folders in Music, and how many files are in each.
    folders: Vec<(String, usize)>,
    copied: Vec<PathBuf>,
    /// The files of songs that were taken out: they go once the list is written.
    leaving: Vec<PathBuf>,
    covers: Covers,
}

/// A song's file on the iPod: where the list says it is, and its size; 0 if it may not be whole.
pub type Placed = (String, u32);

/// What came of [`Writer::save`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub added: usize,
    /// So many files of songs that were taken out couldn't be deleted.
    pub left: usize,
    /// Why the songs have no covers, although this iPod shows some.
    pub no_covers: Option<String>,
}

impl Writer {
    pub fn open(device: Device) -> Result<Writer> {
        if let Some(why) = refusal(&device, &System::find(&device.root)) {
            return Err(Error::Refused(why));
        }
        let was = fs::read(device.database()).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Error::Refused(words::t("This iPod has no song list yet: it has to be set up in iTunes first").into()),
            _ => e.into(),
        })?;
        let library = Library::read(&was)?;
        let mut database = Database::parse(&was)?;
        if !library.warnings.is_empty() || library.tracks.len() != database.track_count() || database.master_count() == 0 {
            return Err(Error::Refused(words::t("Part of this iPod's song list is damaged, so nothing is written to it").into()));
        }
        // By place in the list: so before anything is added to it.
        let counts = fs::read(counts_file(&device)).ok().and_then(|f| play_counts::parse(&f));
        let is_counted = counts.as_ref().is_some_and(|c| play_counts::fold(c, &mut database).unwrap_or(false) || c.iter().all(|e| *e == Entry::default()));
        let counted = database.to_bytes()?;

        // These are by place, too. Another program may have changed the list since: the count of plays shows that, or else
        // the time does. (The iPod's own clock may be wrong, so that comes second.)
        let ids: Vec<_> = database.track_ids().collect();
        let time = |file: &Path| fs::metadata(file).and_then(|m| m.modified()).ok();
        let fits = |file: &Path, places: &[u32]| places.iter().all(|p| (*p as usize) < ids.len()) && counts.as_ref().map_or(time(file) >= time(&device.database()), |c| c.len() == ids.len());
        let mut on_the_go = vec![];
        for file in fs::read_dir(device.database().with_file_name("")).into_iter().flatten().flatten() {
            let (name, file) = (file.file_name().to_string_lossy().to_ascii_lowercase(), file.path());
            if name.starts_with("otgplaylistinfo") && !name.ends_with(".bak") && let Some(places) = fs::read(&file).ok().and_then(|f| play_counts::on_the_go(&f)) {
                let songs = if fits(&file, &places) { places.into_iter().filter_map(|p| ids[p as usize]).collect() } else { vec![] };
                on_the_go.push((file, songs));
            }
        }
        on_the_go.sort_by_key(|(file, _)| (file.as_os_str().len(), file.clone())); // …Info, …Info_1, …Info_10

        let music = device.root.join("iPod_Control").join("Music");
        let is_ours = |n: &String| n.len() == 3 && n.starts_with(['F', 'f']) && n[1..].bytes().all(|b| b.is_ascii_digit());
        let names = fs::read_dir(&music).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned());
        let mut folders: Vec<_> = names.filter(is_ours).map(|n| (n.clone(), fs::read_dir(music.join(n)).map_or(0, Iterator::count))).collect();
        folders.sort();
        if folders.is_empty() {
            folders = (0..20).map(|i| (format!("F{i:02}"), 0)).collect();
        }
        let made_there = on_the_go.iter().map(|(_, songs)| songs.clone()).collect();
        Ok(Writer { masters: database.master_count(), device, database, was, warnings: library.warnings.len(), counted, is_counted, on_the_go, made_there, folders, copied: vec![], leaving: vec![], covers: Covers::default() })
    }

    /// The iPod was pulled out once, and these files may have been left that nothing names: delete them. Those that
    /// can't be deleted now.
    pub fn clean(&self, left: Vec<Placed>) -> Vec<Placed> {
        // Another program may have listed them by now.
        if left.is_empty() || !fs::read(self.device.database()).is_ok_and(|now| now == self.was) {
            return left;
        }
        let Ok(library) = self.library() else { return left };
        let listed: HashSet<String> = library.tracks.iter().filter_map(|t| t.location.as_deref().map(plain)).collect();
        let stays = |(location, size): &Placed| {
            let Some(file) = self.own_file(location).filter(|_| !listed.contains(&plain(location))) else { return false };
            match fs::metadata(&file) {
                Ok(m) => m.is_file() && (*size == 0 || m.len() == *size as u64) && !delete(&file),
                Err(e) => !is_gone(&file, &e),
            }
        };
        left.into_iter().filter(stays).collect()
    }

    /// A song's file, if it is where only songs are.
    fn own_file(&self, location: &str) -> Option<PathBuf> {
        self.device.file(location).filter(|_| plain(location).starts_with("ipod_control:music:"))
    }

    /// Which iPod it is: this stays the same when its list is written. Two that were restored from one backup have the
    /// same list, so that isn't enough.
    pub fn identity(&self) -> String {
        let list = self.library().ok().and_then(|l| l.playlists.iter().find(|p| p.is_master).map(|p| p.pid)).unwrap_or(0);
        let own = self.device.guid.as_ref().or(self.device.serial.as_ref());
        format!("{list:x}{}", own.map(|o| format!("-{o}")).unwrap_or_default())
    }

    /// Take these songs out of the list and of all playlists; [`Writer::save`] deletes their files. Which files those
    /// are: when the iPod is pulled out in between, only the caller can know of them, see [`Writer::clean`].
    pub fn remove(&mut self, ids: &HashSet<u32>) -> Result<Vec<Placed>> {
        let library = self.library()?;
        let (go, stay): (Vec<_>, Vec<_>) = library.tracks.iter().partition(|t| ids.contains(&t.id));
        // If two have the same number, the wrong one would go as well.
        if go.len() != ids.len() {
            return Err(Error::Refused(words::t("The iPod's song list doesn't tell these songs from others, so nothing was deleted").into()));
        }
        self.database.remove_tracks(ids);
        self.covers.is_untidy = true;
        // Two songs may have the same file.
        let mut named: HashSet<String> = stay.iter().filter_map(|t| t.location.as_deref().map(plain)).collect();
        let mut files = vec![];
        for location in go.iter().filter_map(|t| t.location.as_deref()) {
            let Some(file) = self.own_file(location).filter(|_| named.insert(plain(location))) else { continue };
            let Some(there) = fs::metadata(&file).ok().filter(|m| m.is_file()) else { continue }; // nothing to delete
            files.push((location.to_string(), there.len().min(u32::MAX as u64) as u32));
            self.leaving.push(file);
        }
        Ok(files)
    }

    /// What it lists, as it was found.
    pub fn library(&self) -> Result<Library> {
        Library::read(&self.was)
    }

    /// What it will list once it is saved, all changes so far included.
    pub fn library_now(&self) -> Result<Library> {
        Library::read(&self.database.to_bytes()?)
    }

    /// One song takes the place of another, which is to go, in the lists that were made on the iPod.
    pub fn replace(&mut self, instead: &HashMap<u32, u32>) {
        for songs in &mut self.made_there {
            *songs = replaced(songs, instead);
        }
    }

    /// Go back to a list that was kept, instead of all changes so far. What was heard since stays counted, and stars and
    /// lists that wait on the iPod stay.
    fn restore(&mut self, then: &Library, mut database: Database) -> Result<()> {
        let (before, now) = (self.library()?, self.library_now()?);
        let known: HashMap<u64, &Track> = then.tracks.iter().filter(|t| t.dbid != 0).map(|t| (t.dbid, t)).collect();
        for (was, new) in before.tracks.iter().zip(&now.tracks) {
            let Some(old) = known.get(&new.dbid) else { continue };
            let edit = TrackEdit {
                play_count: Some(new.play_count).filter(|n| *n > old.play_count),
                last_played: Some(new.last_played).filter(|t| *t > old.last_played),
                rating: Some(new.rating).filter(|r| *r != was.rating && *r != old.rating),
                ..TrackEdit::default()
            };
            if (edit.play_count, edit.last_played, edit.rating) != (None, None, None) {
                database.edit_track(old.id, &edit);
            }
        }
        // The numbers of the songs may be others there.
        let ids: HashMap<u32, u32> = now.tracks.iter().filter_map(|t| Some((t.id, known.get(&t.dbid)?.id))).collect();
        for songs in &mut self.made_there {
            *songs = songs.iter().filter_map(|id| ids.get(id).copied()).collect();
        }
        (self.masters, self.database) = (database.master_count(), database);
        Ok(())
    }

    /// Instead of the list that is there. That one is kept with all that the iPod has noted: its files go now, so if
    /// somebody goes back, nothing else says it any more.
    fn write(&self) -> Result<()> {
        let place = self.device.database();
        if fs::read(&place)? != self.was {
            return Err(Error::Refused(words::t("Another program has changed the iPod's song list meanwhile, so it was left alone").into()));
        }
        let mut before = Database::parse(&self.counted)?;
        keep_on_the_go(&mut before, self.on_the_go.iter().map(|(_, songs)| &songs[..]))?;
        let signed = |database: &Database| {
            let mut bytes = database.to_bytes()?;
            sign::sign(&mut bytes, self.device.scheme, self.device.guid.as_deref()).map(|()| bytes)
        };
        let expected = Expected { tracks: self.database.track_count(), masters: self.masters, warnings: self.warnings };
        safe_write::write(&place, &signed(&self.database)?, Some(&signed(&before)?), expected)
    }

    /// Where its lists are, and what it is.
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// To change what it says of the songs and playlists it has.
    pub fn database(&mut self) -> &mut Database {
        &mut self.database
    }

    /// Copy a file and list it: the song's number. `go_on` is asked all the time; once it says no, this ends with
    /// "interrupted". `begins` hears where the file will be before there is anything in it: see [`Writer::clean`].
    pub fn add(&mut self, from: &Path, song: &Song, go_on: &dyn Fn() -> bool, begins: &mut dyn FnMut(Placed)) -> Result<u32> {
        let id = self.database.free_track_id().ok_or_else(|| Error::Refused(words::t("This iPod's song list has no numbers left").into()))?;
        let (location, to, size) = self.copy(from, go_on, begins)?;
        self.copied.push(to);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        self.database.add_track(&NewTrack {
            id, dbid: random().max(1), title: &song.title, artist: &song.artist, album: &song.album, genre: &song.genre, file_type: song.kind, location: &location,
            file_size: size, length_ms: song.length_ms, bitrate: song.bitrate, sample_rate: song.sample_rate.min(u16::MAX as u32), year: song.year,
            track_number: song.track_number, total_tracks: song.total_tracks, is_mp3: song.kind == MP3, media_type: if song.film { 2 } else { 1 }, added: mac_time::from_unix(now), has_lyrics: song.has_lyrics, cover: None,
        })?;
        let some = |s: &str| !s.is_empty();
        self.database.edit_track(id, &TrackEdit {
            album_artist: Some(song.album_artist.as_str()).filter(|s| some(s) && *s != song.artist),
            composer: Some(song.composer.as_str()).filter(|s| some(s)),
            disc_number: Some(song.disc_number).filter(|n| *n > 0),
            total_discs: Some(song.total_discs).filter(|n| *n > 0),
            ..TrackEdit::default()
        });
        Ok(id)
    }

    /// In which sizes this iPod wants covers. None if it shows none, or if nothing can be done with those that are there.
    pub fn cover_sizes(&mut self) -> Vec<Size> {
        self.covers.sizes(&self.device)
    }

    /// Why there are none, if there should be some.
    pub fn no_covers(&self) -> Option<String> {
        self.covers.trouble.clone()
    }

    /// A song's cover, instead of the one it had, in each of [`Writer::cover_sizes`]. True if it has it once this is saved.
    pub fn set_cover(&mut self, id: u32, ready: &[Picture]) -> Result<bool> {
        self.covers.give(&self.device, &mut self.database, id, ready)
    }

    fn copy(&mut self, from: &Path, go_on: &dyn Fn() -> bool, begins: &mut dyn FnMut(Placed)) -> Result<(String, PathBuf, u32)> {
        let mut source = File::open(from)?;
        let size = source.metadata()?.len();
        let small = u32::try_from(size).ok().filter(|n| *n > 0);
        let small = small.ok_or_else(|| Error::Refused(if size == 0 { words::t("the file is empty") } else { words::t("the file is over 4 GB") }.into()))?;
        let ending = from.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let folder = self.folders.iter_mut().min_by_key(|f| f.1).expect("one at least");
        let place = self.device.root.join("iPod_Control").join("Music").join(&folder.0);
        fs::create_dir_all(&place)?;
        let (location, to, mut file) = loop {
            let name = format!("ipcm{:06}.{ending}", random() % 1_000_000);
            let to = place.join(&name);
            // Only a name that is free: nothing is ever written over.
            match File::options().write(true).create_new(true).open(&to) {
                Ok(file) => break (format!(":iPod_Control:Music:{}:{name}", folder.0), to, file),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        };
        begins((location.clone(), 0));
        let mut all = || -> Result<()> {
            let mut part = vec![0; 1 << 18];
            loop {
                if !go_on() {
                    return Err(io::Error::from(io::ErrorKind::Interrupted).into());
                }
                match source.read(&mut part)? {
                    0 => break,
                    n => file.write_all(&part[..n])?,
                }
            }
            // The list must not name a file that is still on its way.
            file.sync_all()?;
            let there = fs::metadata(&to)?.len();
            if there == size { Ok(()) } else { Err(Error::NotVerified(crate::say!("only {} of {} bytes arrived", there, size))) }
        };
        if let Err(why) = all() {
            drop(file);
            let _ = fs::remove_file(&to);
            return Err(why);
        }
        folder.1 += 1;
        Ok((location, to, small))
    }

    /// Write the list with all that was added and changed. Nothing is written if it is the same as before: what the iPod
    /// has noted can wait.
    pub fn save(mut self) -> Result<Saved> {
        let added = self.copied.len();
        self.covers.save(&mut self.database);
        if self.database.to_bytes()? == self.counted {
            return Ok(Saved { no_covers: self.covers.trouble.take(), ..Saved::default() });
        }
        keep_on_the_go(&mut self.database, self.made_there.iter().map(|songs| &songs[..]))?;
        if let Err(why) = self.write() {
            if matches!(why, Error::NotRestored(_)) {
                self.copied.clear(); // nobody knows which list is there now: it may name them
            } else {
                self.covers.undo();
            }
            return Err(why);
        }
        self.copied.clear();
        // Going back was broken off once, and is over now: the last copy is another one.
        let _ = fs::remove_file(self.device.database().with_file_name(HELD));
        // Those that didn't fit the old list must not fit the new one by accident.
        let aside = |file: &Path| {
            let mut name = file.as_os_str().to_owned();
            name.push(".bak");
            fs::rename(file, name).unwrap_or_else(|_| forget(file));
        };
        let counts = counts_file(&self.device);
        if self.is_counted { forget(&counts) } else { aside(&counts) }
        self.on_the_go.iter().for_each(|(file, _)| aside(file));
        let left = self.leaving.iter().filter(|f| !delete(f)).count();
        if self.covers.is_untidy && let Ok(now) = self.library_now() {
            self.covers.tidy(&self.device, &now.tracks);
        }
        Ok(Saved { added, left, no_covers: self.covers.trouble.take() })
    }
}

/// Lists that were made on the iPod become playlists as any other, as iTunes does it.
fn keep_on_the_go<'a>(database: &mut Database, made_there: impl Iterator<Item = &'a [u32]>) -> Result<()> {
    let mut made_there = made_there.filter(|songs| !songs.is_empty()).peekable();
    if made_there.peek().is_none() {
        return Ok(());
    }
    let there: HashSet<u32> = database.track_ids().flatten().collect();
    let lists = Library::read(&database.to_bytes()?)?.playlists;
    let mut names: HashSet<String> = lists.iter().map(|p| p.name.clone()).collect();
    // It was pulled out after the list was written, before their files were put aside: they are there already.
    let is_there = |songs: &[u32]| lists.iter().any(|p| p.name.starts_with("On-The-Go ") && p.tracks == songs);
    for songs in made_there {
        let songs: Vec<u32> = songs.iter().copied().filter(|id| there.contains(id)).collect();
        if !songs.is_empty() && !is_there(&songs) {
            let name = (1..).map(|i| format!("On-The-Go {i}")).find(|n| names.insert(n.clone())).expect("endless");
            let pid = database.create_playlist(&name)?;
            database.set_playlist(pid, &songs);
        }
    }
    Ok(())
}

/// The list from before the last change, the one from before the very first, the first of them while it comes back, and
/// one that nobody could read.
const LAST: &str = "iTunesDB.bak";
const ORIGINAL: &str = "iTunesDB.original";
const HELD: &str = "iTunesDB.kept";
const DAMAGED: &str = "iTunesDB.damaged";

/// A list of which nothing is missing.
fn whole(bytes: &[u8]) -> Option<(Library, Database)> {
    let (library, database) = (Library::read(bytes).ok()?, Database::parse(bytes).ok()?);
    (library.warnings.is_empty() && library.tracks.len() == database.track_count() && database.master_count() > 0).then_some((library, database))
}

/// The copies of an iPod's list that are kept beside it: from before the last change, and from before the very first.
pub fn copies(root: &Path) -> [PathBuf; 2] {
    let [last, original, held, now] = [LAST, ORIGINAL, HELD, "iTunesDB"].map(|name| root.join("iPod_Control").join("iTunes").join(name));
    // The iPod was pulled out while that one came back: then the last copy is of the list that is still there, or one of
    // the two isn't whole. (Once it is back, the list is newer than the copy.)
    let is_whole = |file: &Path| fs::read(file).is_ok_and(|bytes| whole(&bytes).is_some());
    let time = |file: &Path| fs::metadata(file).and_then(|m| m.modified()).ok();
    let is_held = || is_whole(&held) && (!is_whole(&last) || !is_whole(&now) || time(&last) >= time(&now));
    [if held.exists() && is_held() { held } else { last }, original]
}

/// The iPod as this copy of its list shows it. Its signature tells whether we can sign for this iPod, and the list that
/// is there may be damaged or gone.
fn by_copy(mut device: Device, kept: &[u8]) -> Device {
    if device.scheme == Scheme::Hash58 && device.signature_matches != Some(true) {
        device.signature_matches = device.guid.as_deref().and_then(|guid| sign::matches(kept, guid));
    }
    device
}

/// Can the present list be replaced by a copy? That may be so although nothing else can be written.
pub fn may_go_back(device: &Device, system: &System) -> bool {
    let is_by_copy = |file: PathBuf| fs::read(file).is_ok_and(|kept| refusal(&by_copy(device.clone(), &kept), system).is_none());
    refusal(device, system).is_none() || device.scheme == Scheme::Hash58 && copies(&device.root).into_iter().any(is_by_copy)
}

/// Go back to a list that was kept, one of [`copies`]: how many songs it has. The one that is there now is kept as any
/// other that is written over.
pub fn go_back(device: Device, copy: &Path) -> Result<usize> {
    let kept = fs::read(copy)?;
    let device = by_copy(device, &kept);
    if let Some(why) = refusal(&device, &System::find(&device.root)) {
        return Err(Error::Refused(why));
    }
    let (library, database) = whole(&kept).ok_or_else(|| Error::Refused(words::t("That copy of the song list is damaged, so the present one was left alone").into()))?;
    let (place, songs) = (device.database(), library.tracks.len());
    let (last, held) = (place.with_file_name(LAST), place.with_file_name(HELD));
    let Ok(mut writer) = Writer::open(device.clone()) else {
        replace(&device, kept, Expected { tracks: songs, masters: database.master_count(), warnings: 0 })?;
        return Ok(songs);
    };
    // The present list gets this one's name, and the iPod may be pulled out in the middle of it.
    if copy == last {
        let _ = fs::remove_file(&held);
        fs::rename(&last, &held)?;
    }
    let done = writer.restore(&library, database).and_then(|()| writer.save());
    if copy == last || copy == held {
        match &done {
            // Nobody knows which list is there now.
            Err(Error::NotRestored(_)) => {}
            Ok(_) if last.exists() => drop(fs::remove_file(&held)),
            // It is as it was before.
            _ => drop((fs::remove_file(&last), fs::rename(&held, &last))),
        }
    }
    done.map(|_| songs)
}

/// Nobody can read the list that is there, if there is one. It is put aside, but not where the good copies are.
fn replace(device: &Device, mut bytes: Vec<u8>, expected: Expected) -> Result<()> {
    sign::sign(&mut bytes, device.scheme, device.guid.as_deref())?;
    let place = device.database();
    let aside = place.with_file_name(DAMAGED);
    let had_one = place.exists();
    if had_one {
        fs::rename(&place, &aside)?;
    }
    if let Err(why) = safe_write::write(&place, &bytes, None, expected) {
        if had_one {
            let _ = fs::rename(&aside, &place);
        }
        return Err(why);
    }
    // Its plays are by place in that list.
    let counts = counts_file(device);
    let _ = fs::rename(&counts, counts.with_extension("bak"));
    Ok(())
}

/// These songs, but others instead of some; one that is there already doesn't come a second time.
pub fn replaced(songs: &[u32], instead: &HashMap<u32, u32>) -> Vec<u32> {
    let mut there: HashSet<u32> = songs.iter().copied().filter(|id| !instead.contains_key(id)).collect();
    songs.iter().filter_map(|id| instead.get(id).map_or(Some(*id), |to| there.insert(*to).then_some(*to))).collect()
}

/// It is in the list now, and would be counted again the next time.
fn forget(file: &Path) {
    let _ = fs::remove_file(file).or_else(|e| if file.exists() { fs::write(file, []) } else { Err(e) });
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.copied.iter().for_each(|f| drop(fs::remove_file(f)));
    }
}

pub const MP3: &str = "MPEG audio file";
pub const AAC: &str = "AAC audio file";
pub const LOSSLESS: &str = "Apple Lossless audio file";
pub const WAV: &str = "WAV audio file";
pub const AIFF: &str = "AIFF audio file";
pub const FILM: &str = "MPEG-4 video file";

/// To compare places: an iPod doesn't tell large letters from small ones, nor how many colons are in front.
pub fn plain(location: &str) -> String {
    location.trim_start_matches(':').to_lowercase()
}

/// It isn't there, but the iPod is: when that is pulled out, all of its files seem to be gone.
fn is_gone(file: &Path, why: &io::Error) -> bool {
    why.kind() == io::ErrorKind::NotFound && file.ancestors().any(|f| f.ends_with("iPod_Control") && f.is_dir())
}

/// True if it isn't there any more.
fn delete(file: &Path) -> bool {
    let go = || fs::remove_file(file).map_or_else(|e| is_gone(file, &e), |()| true);
    go() || {
        // A file that was read-only where it came from may be so here.
        if let Ok(mut may) = fs::metadata(file).map(|m| m.permissions()) && may.readonly() {
            #[allow(clippy::permissions_set_readonly_false)] // FAT knows nothing of users
            may.set_readonly(false);
            let _ = fs::set_permissions(file, may);
        }
        go()
    }
}

fn counts_file(device: &Device) -> PathBuf {
    device.database().with_file_name("Play Counts")
}

/// Good enough for names and numbers that must only be different.
fn random() -> u64 {
    RandomState::new().hash_one(SystemTime::now())
}
