//! What the iPod itself noted since the last save: how often a song was played, and stars given on it. They are in a
//! file of their own ("Play Counts"), one entry for each song in the order of the database.

use crate::Result;
use crate::chunk::get_u32;
use crate::edit::{Database, TrackEdit};
use crate::read::Library;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
    pub plays: u32,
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
    let entries = file.get(header..)?.chunks_exact(size).take(count as usize);
    Some(entries.map(|e| Entry { plays: get_u32(e, 0).unwrap_or(0), rating: e.get(12).copied().filter(|_| size >= 16).unwrap_or(0) }).collect())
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

/// Show them on the songs. How many songs that changed: none when the file belongs to another state of the database.
pub fn show(entries: &[Entry], db: &Database, library: &mut Library) -> usize {
    if db.track_count() != entries.len() {
        return 0;
    }
    let mut by_id: HashMap<u32, _> = library.tracks.iter_mut().map(|t| (t.id, t)).collect();
    let mut changed = 0;
    for (id, e) in db.track_ids().zip(entries).filter(|(_, e)| **e != Entry::default()) {
        if let Some(track) = id.and_then(|id| by_id.get_mut(&id)) {
            track.play_count = track.play_count.saturating_add(e.plays);
            if e.rating > 0 {
                track.rating = e.rating;
            }
            changed += 1;
        }
    }
    changed
}

/// Put them into the database, to be saved. True when it did: then the file must go once the database is safely
/// written, or the same plays would be added again. All or nothing: a song whose header has no room for its count
/// would lose it with the file.
pub fn fold(entries: &[Entry], db: &mut Database) -> Result<bool> {
    if db.track_count() != entries.len() || entries.iter().all(|e| *e == Entry::default()) {
        return Ok(false);
    }
    let room = |i: usize, e: &Entry| db.track_header_len(i).is_some_and(|h| h >= if e.plays > 0 { 0x54 } else { 0x20 });
    if !entries.iter().enumerate().all(|(i, e)| *e == Entry::default() || room(i, e)) {
        return Ok(false);
    }
    let ids: Vec<_> = db.track_ids().collect();
    let mut changed = false;
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| **e != Entry::default()) {
        let play_count = (e.plays > 0).then(|| db.track_field(i, 0x50).unwrap_or(0).saturating_add(e.plays));
        let edit = TrackEdit { play_count, rating: (e.rating > 0).then_some(e.rating), ..Default::default() };
        changed |= ids[i].is_some_and(|id| db.edit_track(id, &edit));
    }
    Ok(changed)
}
