//! What the iPod itself noted since the last save: how often a song was played, and stars given on it. They are in a
//! file of their own ("Play Counts"), one entry for each song in the order of the database.

use crate::Result;
use crate::chunk::get_u32;
use crate::edit::{Database, TrackEdit};
use crate::mac_time;
use crate::read::Library;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    pub plays: u32,
    /// When it was played last, in the iPod's time; 0 = not since then, or its clock isn't to be believed.
    pub last: u32,
    /// Stars times 20; 0 = none given.
    pub rating: u8,
}

/// The entries of the file; None when it isn't one.
pub fn parse(file: &[u8]) -> Option<Vec<Entry>> {
    if !file.starts_with(b"mhdp") {
        return None;
    }
    let (header, size, count) = (get_u32(file, 4)? as usize, get_u32(file, 8)? as usize, get_u32(file, 12)?);
    if header < 16 || size < 12 || count > 1_000_000 {
        return None;
    }
    // Without a battery for a while it is in another year.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (first, latest) = (mac_time::from_unix(978_307_200), mac_time::from_unix(now + 2 * 86_400)); // from 2001 on
    let last = |e: &[u8]| get_u32(e, 4).filter(|t| (first..=latest).contains(t)).unwrap_or(0);
    let entries = file.get(header..)?.chunks_exact(size).take(count as usize);
    Some(entries.map(|e| Entry { plays: get_u32(e, 0).unwrap_or(0), last: last(e), rating: e.get(12).copied().filter(|_| size >= 16).unwrap_or(0) }).collect())
}

/// The songs of an On-The-Go list, by place in the database: the iPod keeps one that was made on it in a file like the
/// above ("OTGPlaylistInfo"), until its database changes. None when it isn't one.
pub fn on_the_go(file: &[u8]) -> Option<Vec<u32>> {
    let (header, size, count) = (get_u32(file, 4)? as usize, get_u32(file, 8)? as usize, get_u32(file, 12)?);
    if !file.starts_with(b"mhpo") || header < 16 || size < 4 || count > 1_000_000 {
        return None;
    }
    Some(file.get(header..)?.chunks_exact(size).take(count as usize).filter_map(|e| get_u32(e, 0)).collect())
}

/// The database has them already: the iPod was pulled out right after it was written, before the file went. Every song
/// that was played says the same second there; one that is played again says a later one.
fn is_in(entries: &[Entry], db: &Database) -> bool {
    let mut played = entries.iter().enumerate().filter(|(_, e)| e.plays > 0).peekable();
    played.peek().is_some() && played.all(|(i, e)| e.last != 0 && db.track_field(i, 0x58) == Some(e.last))
}

/// Show them on the songs. How many songs that changed: none when the file belongs to another state of the database.
pub fn show(entries: &[Entry], db: &Database, library: &mut Library) -> usize {
    if db.track_count() != entries.len() || is_in(entries, db) {
        return 0;
    }
    let mut by_id: HashMap<u32, _> = library.tracks.iter_mut().map(|t| (t.id, t)).collect();
    let mut changed = 0;
    for (id, e) in db.track_ids().zip(entries).filter(|(_, e)| **e != Entry::default()) {
        if let Some(track) = id.and_then(|id| by_id.get_mut(&id)) {
            track.play_count = track.play_count.saturating_add(e.plays);
            track.last_played = track.last_played.max(e.last);
            if e.rating > 0 {
                track.rating = e.rating;
            }
            changed += 1;
        }
    }
    changed
}

/// Put them into the database, to be saved. True when they are in it: then the file must go once the database is safely
/// written, or the same plays would be added again. All or nothing: a song whose header has no room for its count
/// would lose it with the file.
pub fn fold(entries: &[Entry], db: &mut Database) -> Result<bool> {
    if db.track_count() != entries.len() || entries.iter().all(|e| *e == Entry::default()) {
        return Ok(false);
    }
    if is_in(entries, db) {
        return Ok(true);
    }
    let room = |i: usize, e: &Entry| db.track_header_len(i).is_some_and(|h| h >= if e.plays > 0 { 0x54 } else { 0x20 });
    if !entries.iter().enumerate().all(|(i, e)| *e == Entry::default() || room(i, e)) {
        return Ok(false);
    }
    let ids: Vec<_> = db.track_ids().collect();
    let mut changed = false;
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| **e != Entry::default()) {
        let play_count = (e.plays > 0).then(|| db.track_field(i, 0x50).unwrap_or(0).saturating_add(e.plays));
        let last_played = Some(e.last).filter(|t| *t > db.track_field(i, 0x58).unwrap_or(0));
        let edit = TrackEdit { play_count, last_played, rating: (e.rating > 0).then_some(e.rating), ..Default::default() };
        changed |= ids[i].is_some_and(|id| db.edit_track(id, &edit));
    }
    Ok(changed)
}
