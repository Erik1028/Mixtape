//! Writing to an iPod: songs, and changes to what its database says. First the files, then the database that lists
//! them. Until the database is written, all that was copied can be taken back, and is, if anything goes wrong.

use crate::device::{Device, Generation, Generation::*, System};
use crate::edit::{Database, NewTrack, TrackEdit};
use crate::play_counts::{self, Entry};
use crate::read::Library;
use crate::safe_write::{self, Expected};
use crate::sign::{self, Scheme};
use crate::{Error, Result, mac_time};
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
}

/// Why nothing is ever written to this iPod; None if it may be.
pub fn refusal(device: &Device, system: &System) -> Option<String> {
    let model = device.model.unwrap_or("iPod");
    Some(match (system, device.scheme, device.signature_matches) {
        (System::Encore(_) | System::Rockbox(_), ..) => format!("This iPod runs {}, and its songs can't be changed from here yet", system.name().unwrap_or_default()),
        _ if device.generation == Generation::Unknown => "It isn't known which iPod this is, so nothing is written to it".into(),
        _ if device.generation == Generation::Shuffle => "An iPod shuffle can't be written to yet".into(),
        // The later ones want it signed: if it isn't, something is wrong already.
        (_, Scheme::None, _) if matches!(device.generation, Fourth | Photo | Mini1 | Mini2 | Video | Nano1 | Nano2) => return None,
        (_, Scheme::Hash58, Some(true)) if !matches!(device.generation, Nano5 | Nano6 | Nano7) => return None,
        // It would show no songs at all afterwards.
        (_, Scheme::None | Scheme::Hash58, _) if !matches!(device.generation, Nano5 | Nano6 | Nano7) => format!("This {model} wants its list signed, and that can't be done for it yet"),
        _ => format!("The song list of an {model} can't be signed, so nothing is written to it"),
    })
}

/// An iPod that is being changed. Dropped without [`Writer::save`], the files it copied are deleted again.
pub struct Writer {
    device: Device,
    database: Database,
    /// The database as it was, to see that nobody else has written it meanwhile.
    was: Vec<u8>,
    warnings: usize,
    /// The iPod's own count of plays is in the new database, so its file has to go.
    counted: bool,
    /// The folders in Music, and how many files are in each.
    folders: Vec<(String, usize)>,
    copied: Vec<PathBuf>,
}

/// A file that was copied: where the list says it is, and its size.
pub type Copied = (String, u32);

impl Writer {
    pub fn open(device: Device) -> Result<Writer> {
        if let Some(why) = refusal(&device, &System::find(&device.root)) {
            return Err(Error::Refused(why));
        }
        let was = fs::read(device.database()).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Error::Refused("This iPod has no song list yet: it has to be set up in iTunes first".into()),
            _ => e.into(),
        })?;
        let library = Library::read(&was)?;
        let mut database = Database::parse(&was)?;
        if !library.warnings.is_empty() || library.tracks.len() != database.track_count() || database.master_count() == 0 {
            return Err(Error::Refused("Part of this iPod's song list is damaged, so nothing is written to it".into()));
        }
        // By place in the list: so before anything is added to it.
        let counts = fs::read(counts_file(&device)).ok().and_then(|f| play_counts::parse(&f));
        let counted = counts.is_some_and(|c| play_counts::fold(&c, &mut database).unwrap_or(false) || c.iter().all(|e| *e == Entry::default()));

        let music = device.root.join("iPod_Control").join("Music");
        let is_ours = |n: &String| n.len() == 3 && n.starts_with(['F', 'f']) && n[1..].bytes().all(|b| b.is_ascii_digit());
        let names = fs::read_dir(&music).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned());
        let mut folders: Vec<_> = names.filter(is_ours).map(|n| (n.clone(), fs::read_dir(music.join(n)).map_or(0, Iterator::count))).collect();
        folders.sort();
        if folders.is_empty() {
            folders = (0..20).map(|i| (format!("F{i:02}"), 0)).collect();
        }
        Ok(Writer { device, database, was, warnings: library.warnings.len(), counted, folders, copied: vec![] })
    }

    /// The iPod was pulled out once before the list was written, and these were left: nothing names them. Delete them.
    pub fn clean(&self, left: &[Copied]) -> usize {
        let Ok(library) = self.library() else { return 0 };
        let is_listed = |location: &str| library.tracks.iter().any(|t| t.location.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(location)));
        let ours = |(location, size): &&Copied| location.starts_with(":iPod_Control:Music:") && !is_listed(location) && *size > 0;
        let files = left.iter().filter(ours).filter_map(|(location, size)| Some((self.device.file(location)?, *size as u64)));
        files.filter(|(file, size)| fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() == *size) && fs::remove_file(file).is_ok()).count()
    }

    /// What it lists, as it was found.
    pub fn library(&self) -> Result<Library> {
        Library::read(&self.was)
    }

    /// To change what it says of the songs and playlists it has.
    pub fn database(&mut self) -> &mut Database {
        &mut self.database
    }

    /// Copy a file and list it. `go_on` is asked all the time; once it says no, this ends with "interrupted".
    pub fn add(&mut self, from: &Path, song: &Song, go_on: &dyn Fn() -> bool) -> Result<Copied> {
        let id = self.database.free_track_id().ok_or_else(|| Error::Refused("This iPod's song list has no numbers left".into()))?;
        let (location, to, size) = self.copy(from, go_on)?;
        self.copied.push(to);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        self.database.add_track(&NewTrack {
            id, dbid: random().max(1), title: &song.title, artist: &song.artist, album: &song.album, genre: &song.genre, file_type: song.kind, location: &location,
            file_size: size, length_ms: song.length_ms, bitrate: song.bitrate, sample_rate: song.sample_rate.min(u16::MAX as u32), year: song.year,
            track_number: song.track_number, total_tracks: song.total_tracks, is_mp3: song.kind == MP3, media_type: 1, added: mac_time::from_unix(now), has_lyrics: song.has_lyrics, cover: None,
        })?;
        let some = |s: &str| !s.is_empty();
        self.database.edit_track(id, &TrackEdit {
            album_artist: Some(song.album_artist.as_str()).filter(|s| some(s) && *s != song.artist),
            composer: Some(song.composer.as_str()).filter(|s| some(s)),
            disc_number: Some(song.disc_number).filter(|n| *n > 0),
            total_discs: Some(song.total_discs).filter(|n| *n > 0),
            ..TrackEdit::default()
        });
        Ok((location, size))
    }

    fn copy(&mut self, from: &Path, go_on: &dyn Fn() -> bool) -> Result<(String, PathBuf, u32)> {
        let mut source = File::open(from)?;
        let size = source.metadata()?.len();
        let small = u32::try_from(size).ok().filter(|n| *n > 0);
        let small = small.ok_or_else(|| Error::Refused(if size == 0 { "the file is empty" } else { "the file is over 4 GB" }.into()))?;
        let ending = from.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let folder = self.folders.iter_mut().min_by_key(|f| f.1).expect("one at least");
        let place = self.device.root.join("iPod_Control").join("Music").join(&folder.0);
        fs::create_dir_all(&place)?;
        let (name, to, mut file) = loop {
            let name = format!("ipcm{:06}.{ending}", random() % 1_000_000);
            let to = place.join(&name);
            // Only a name that is free: nothing is ever written over.
            match File::options().write(true).create_new(true).open(&to) {
                Ok(file) => break (name, to, file),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        };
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
            if there == size { Ok(()) } else { Err(Error::NotVerified(format!("only {there} of {size} bytes arrived"))) }
        };
        if let Err(why) = all() {
            drop(file);
            let _ = fs::remove_file(&to);
            return Err(why);
        }
        folder.1 += 1;
        Ok((format!(":iPod_Control:Music:{}:{name}", folder.0), to, small))
    }

    /// Write the list with all that was added and changed. How many songs were added. Nothing is written if it is the
    /// same as before.
    pub fn save(mut self) -> Result<usize> {
        let added = self.copied.len();
        let mut bytes = self.database.to_bytes()?;
        if bytes == self.was {
            return Ok(0);
        }
        let place = self.device.database();
        if fs::read(&place)? != self.was {
            return Err(Error::Refused("Another program has changed the iPod's song list meanwhile, so it was left alone".into()));
        }
        sign::sign(&mut bytes, self.device.scheme, self.device.guid.as_deref())?;
        let expected = Expected { tracks: self.database.track_count(), masters: Database::parse(&self.was)?.master_count(), warnings: self.warnings };
        match safe_write::write(&place, &bytes, expected) {
            Ok(()) => {}
            Err(why) => {
                if matches!(why, Error::NotRestored(_)) {
                    self.copied.clear(); // nobody knows which list is there now: it may name them
                }
                return Err(why);
            }
        }
        self.copied.clear();
        if self.counted {
            // Or they would be counted again the next time.
            let file = counts_file(&self.device);
            let _ = fs::remove_file(&file).or_else(|e| if file.exists() { fs::write(&file, []) } else { Err(e) });
        }
        Ok(added)
    }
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

fn counts_file(device: &Device) -> PathBuf {
    device.database().with_file_name("Play Counts")
}

/// Good enough for names and numbers that must only be different.
fn random() -> u64 {
    RandomState::new().hash_one(SystemTime::now())
}
