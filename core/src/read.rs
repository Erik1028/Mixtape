//! The database as the app shows it: songs and playlists.

use crate::chunk::{Reader, add};
use crate::{Error, Result};
use std::collections::HashSet;

/// A song on the iPod.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// What playlists refer to it by. It may change whenever iTunes rewrites the database.
    pub id: u32,
    /// Its lasting identity.
    pub dbid: u64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    pub comment: Option<String>,
    /// "MPEG audio file" and the like.
    pub file_type: Option<String>,
    /// Where the file is: ":iPod_Control:Music:F12:ABCD.mp3".
    pub location: Option<String>,
    pub file_size: u32,
    pub length_ms: u32,
    pub track_number: u32,
    pub total_tracks: u32,
    pub disc_number: u32,
    pub total_discs: u32,
    pub year: u32,
    /// kbit/s
    pub bitrate: u32,
    /// Hz
    pub sample_rate: u32,
    pub play_count: u32,
    /// Stars times 20.
    pub rating: u8,
    /// 1 = music; see [`Track::is_video`].
    pub media_type: u32,
    /// These two in the iPod's time; see [`crate::mac_time`].
    pub added: u32,
    pub last_played: u32,
    pub has_lyrics: bool,
    /// Its picture's number, or 0; see [`crate::artwork`].
    pub image_id: u32,
}

impl Track {
    /// A film (2), a music video (0x20) or a TV episode (0x40).
    pub fn is_video(&self) -> bool {
        self.media_type & 0x62 != 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    pub name: String,
    /// Its lasting identity.
    pub pid: u64,
    /// The one with every song.
    pub is_master: bool,
    pub is_podcast: bool,
    /// Rules choose its songs.
    pub is_smart: bool,
    pub sort_order: u32,
    /// [`Track::id`]s, in order.
    pub tracks: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub version: u32,
    pub header_len: u32,
    pub pid: u64,
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    /// What looked wrong but could be read around: a list that ends early, no master playlist.
    pub warnings: Vec<String>,
}

impl Library {
    pub fn read(data: &[u8]) -> Result<Library> {
        let r = Reader::new(data)?;
        let header_len = database_header(&r)?;
        let mut db = Library { header_len, version: r.u32(0x10)?, pid: r.u64(0x48)?, ..Default::default() };
        let mut pids = HashSet::new();

        let (declared, mut found) = (r.u32(0x14)?, 0);
        let mut at = header_len as i32;
        while found < declared {
            let Some(set) = r.chunk(at, b"mhsd", r.len())? else { break };
            if set.header < 12 {
                break;
            }
            let list = add(at, set.header);
            match r.u32(at + 0x0C)? {
                1 => db.read_tracks(&r, list)?,
                // iTunes writes every playlist into both a type 2 and a type 3 list; `pids` keeps one of each.
                2 | 3 => db.read_playlists(&r, list, &mut pids)?,
                _ => {} // albums, genius and such
            }
            at = add(at, set.total);
            found += 1;
        }

        if found < declared {
            db.warnings.push(format!("Expected {declared} datasets but read {found}; the database may be truncated or unusual."));
        }
        let masters = db.playlists.iter().filter(|p| p.is_master).count();
        if !db.playlists.is_empty() && masters != 1 {
            db.warnings.push(format!("Expected exactly one master playlist but found {masters}."));
        }
        Ok(db)
    }

    fn read_tracks(&mut self, r: &Reader, list: i32) -> Result<()> {
        if list.wrapping_add(12) > r.len() || !r.is(list, b"mhlt")? {
            return Ok(());
        }
        let (mut at, declared, mut found) = (add(list, r.u32(list + 4)?), r.u32(list + 8)?, 0);
        while found < declared {
            let Some(item) = r.chunk(at, b"mhit", r.len())? else { break };
            self.tracks.push(read_track(r, at)?);
            at = add(at, item.total);
            found += 1;
        }
        if found < declared {
            self.warnings.push(format!("Track list declared {declared} tracks but only {found} were readable."));
        }
        Ok(())
    }

    fn read_playlists(&mut self, r: &Reader, list: i32, pids: &mut HashSet<u64>) -> Result<()> {
        if list.wrapping_add(12) > r.len() || !r.is(list, b"mhlp")? {
            return Ok(());
        }
        let (mut at, declared, mut found) = (add(list, r.u32(list + 4)?), r.u32(list + 8)?, 0);
        while found < declared {
            let Some(item) = r.chunk(at, b"mhyp", r.len())? else { break };
            let playlist = self.read_playlist(r, at)?;
            if playlist.pid == 0 || pids.insert(playlist.pid) {
                self.playlists.push(playlist);
            }
            at = add(at, item.total);
            found += 1;
        }
        if found < declared {
            self.warnings.push(format!("Playlist list declared {declared} playlists but only {found} were readable."));
        }
        Ok(())
    }

    fn read_playlist(&mut self, r: &Reader, at: i32) -> Result<Playlist> {
        let header = r.u32(at + 0x04)?;
        let (mhods, declared) = (r.u32(at + 0x0C)?, r.u32(at + 0x10)?);
        let mut p = Playlist { is_master: r.u8(at + 0x14)? != 0, pid: r.u64(at + 0x1C)?, ..Default::default() };
        if header >= 0x2C {
            p.is_podcast = r.u16(at + 0x2A)? != 0;
        }
        if header >= 0x30 {
            p.sort_order = r.u32(at + 0x2C)?;
        }

        let mut at = add(at, header);
        for _ in 0..mhods {
            let Some(mhod) = r.chunk(at, b"mhod", r.len())? else { break };
            match r.u32(at + 0x0C)? {
                1 => p.name = r.text(at)?,
                50 | 51 => p.is_smart = true,
                _ => {}
            }
            at = add(at, mhod.total);
        }
        let mut found = 0;
        while found < declared {
            let Some(item) = r.chunk(at, b"mhip", r.len())? else { break };
            p.tracks.push(r.u32(at + 0x18)?);
            at = add(at, item.total);
            found += 1;
        }
        if found < declared {
            let name = if p.name.is_empty() { "(unnamed)" } else { &p.name };
            self.warnings.push(format!("Playlist '{name}' declared {declared} items but only {found} were readable."));
        }
        Ok(p)
    }
}

/// The length of the database's own header, once it is certain that this is a database.
pub(crate) fn database_header(r: &Reader) -> Result<u32> {
    if r.len() < 0x68 || !r.is(0, b"mhbd")? {
        return Err(Error::Damaged(crate::words::t("Not an iTunesDB: the file does not start with an 'mhbd' header.").into()));
    }
    let len = r.u32(4)?;
    if len < 16 || len > r.len() as u32 {
        return Err(Error::Damaged(crate::say!("iTunesDB mhbd header length 0x{} is invalid for a {}-byte file.", format!("{len:X}"), r.len())));
    }
    Ok(len)
}

fn read_track(r: &Reader, at: i32) -> Result<Track> {
    let header = r.u32(at + 0x04)?;
    let mhods = r.u32(at + 0x0C)?;
    let mut t = Track {
        id: r.u32(at + 0x10)?,
        rating: r.u8(at + 0x1F)?,
        file_size: r.u32(at + 0x24)?,
        length_ms: r.u32(at + 0x28)?,
        track_number: r.u32(at + 0x2C)?,
        total_tracks: r.u32(at + 0x30)?,
        year: r.u32(at + 0x34)?,
        bitrate: r.u32(at + 0x38)?,
        sample_rate: r.u32(at + 0x3C)? >> 16,
        play_count: r.u32(at + 0x50)?,
        last_played: r.u32(at + 0x58)?,
        disc_number: r.u32(at + 0x5C)?,
        total_discs: r.u32(at + 0x60)?,
        added: r.u32(at + 0x68)?,
        dbid: r.u64(at + 0x70)?,
        ..Default::default()
    };
    // Older iPods have shorter headers, without these.
    if header >= 0xD4 {
        t.media_type = r.u32(at + 0xD0)?;
    }
    if header >= 0xB4 {
        t.has_lyrics = r.u8(at + 0xB0)? != 0;
    }
    if header >= 0x164 {
        t.image_id = r.u32(at + 0x160)?;
    }

    let mut at = add(at, header);
    for _ in 0..mhods {
        let Some(mhod) = r.chunk(at, b"mhod", r.len())? else { break };
        let field = match r.u32(at + 0x0C)? {
            1 => Some(&mut t.title),
            2 => Some(&mut t.location),
            3 => Some(&mut t.album),
            4 => Some(&mut t.artist),
            5 => Some(&mut t.genre),
            6 => Some(&mut t.file_type),
            8 => Some(&mut t.comment),
            12 => Some(&mut t.composer),
            22 => Some(&mut t.album_artist),
            _ => None, // sort keys, chapters, smart playlist rules
        };
        if let Some(field) = field {
            *field = Some(r.text(at)?);
        }
        at = add(at, mhod.total);
    }
    Ok(t)
}
