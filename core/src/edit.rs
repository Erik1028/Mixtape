//! The database as it is edited: every chunk kept as the bytes it was, whether understood or not. An edit replaces,
//! adds or removes whole chunks or single fields, and [`Database::to_bytes`] works out only the lengths and counts
//! above them. A database nothing was changed in comes back byte for byte.

use crate::words;
use crate::chunk::{Reader, add, get_u32, get_u64, header, put, put_u32, text_mhod};
use crate::read::database_header;
use crate::{Error, Result, order};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Debug)]
pub struct Database {
    header: Vec<u8>,
    datasets: Vec<Dataset>,
    trailing: Vec<u8>,
    /// Song id to its place in the song list; made when first needed, dropped when songs come or go.
    places: Option<HashMap<u32, usize>>,
}

#[derive(Clone, Debug)]
struct Dataset {
    kind: u32,
    /// The mhsd header and the header of the list in it. Both empty when the set is kept whole.
    header: Vec<u8>,
    list: Vec<u8>,
    items: Items,
    trailing: Vec<u8>,
}

#[derive(Clone, Debug)]
enum Items {
    /// Each a whole mhit with its mhods.
    Tracks(Vec<Vec<u8>>),
    Playlists(Vec<List>),
    /// Albums, genius and such: not touched.
    Whole(Vec<u8>),
}

#[derive(Clone, Debug, Default)]
struct List {
    /// The mhyp header, the name and the view settings: all before the first member.
    prefix: Vec<u8>,
    /// Each a whole mhip.
    members: Vec<Vec<u8>>,
    trailing: Vec<u8>,
}

/// What to change on a song. None leaves a field as it is; an empty text removes it.
#[derive(Clone, Debug, Default)]
pub struct TrackEdit<'a> {
    pub title: Option<&'a str>,
    pub artist: Option<&'a str>,
    pub album: Option<&'a str>,
    pub album_artist: Option<&'a str>,
    pub genre: Option<&'a str>,
    pub composer: Option<&'a str>,
    pub comment: Option<&'a str>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub total_tracks: Option<u32>,
    pub disc_number: Option<u32>,
    pub total_discs: Option<u32>,
    /// Stars times 20.
    pub rating: Option<u8>,
    pub play_count: Option<u32>,
    /// In the iPod's time; see [`crate::mac_time`].
    pub last_played: Option<u32>,
}

impl TrackEdit<'_> {
    /// Its place among the others may be another one now.
    fn sorts(&self) -> bool {
        [self.title, self.artist, self.album, self.album_artist, self.genre, self.composer].iter().any(Option::is_some) || self.track_number.is_some() || self.disc_number.is_some()
    }
}

/// A song to put into the database. Its file is on the iPod already.
#[derive(Clone, Debug, Default)]
pub struct NewTrack<'a> {
    pub id: u32,
    pub dbid: u64,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub genre: &'a str,
    pub file_type: &'a str,
    /// ":iPod_Control:Music:F12:ABCD.mp3"
    pub location: &'a str,
    pub file_size: u32,
    pub length_ms: u32,
    pub bitrate: u32,
    pub sample_rate: u32,
    pub year: u32,
    pub track_number: u32,
    pub total_tracks: u32,
    pub is_mp3: bool,
    pub media_type: u32,
    /// In the iPod's time; see [`crate::mac_time`].
    pub added: u32,
    pub has_lyrics: bool,
    pub cover: Option<Cover>,
}

/// What a song says of its picture, as it is written there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HasCover {
    count: [u8; 2],
    size: [u8; 4],
    has: u8,
    image_id: [u8; 4],
}

/// A song's picture in the iPod's artwork database.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub image_id: u32,
    /// All its sizes together, in bytes.
    pub size: u32,
}

impl Database {
    pub fn parse(data: &[u8]) -> Result<Database> {
        let r = Reader::new(data)?;
        let header_len = database_header(&r)? as i32;
        let mut datasets = Vec::new();
        let mut at = header_len;
        for _ in 0..r.u32(0x14)? {
            let Some(set) = r.chunk(at, b"mhsd", r.len())? else { break };
            if set.header < 12 {
                break;
            }
            datasets.push(Dataset::parse(&r, at, set.header as i32, set.total as i32)?);
            at += set.total as i32;
        }
        Ok(Database {
            header: r.slice(0, header_len)?.to_vec(),
            datasets,
            trailing: r.slice(at, r.len() - at)?.to_vec(),
            places: None,
        })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = self.header.clone();
        for set in &self.datasets {
            set.write(&mut out)?;
        }
        out.extend(&self.trailing);
        let total = length(out.len())?;
        put_u32(&mut out[..self.header.len()], 0x08, total)?;
        put_u32(&mut out[..self.header.len()], 0x14, self.datasets.len() as u32)?;
        Ok(out)
    }

    // ---- songs ----

    fn tracks(&self) -> &[Vec<u8>] {
        self.datasets.iter().find(|d| d.kind == 1).map_or(&[], |d| if let Items::Tracks(t) = &d.items { t } else { &[] })
    }

    fn tracks_mut(&mut self) -> Option<&mut Vec<Vec<u8>>> {
        let set = self.datasets.iter_mut().find(|d| d.kind == 1)?;
        if let Items::Tracks(t) = &mut set.items { Some(t) } else { None }
    }

    pub fn track_count(&self) -> usize {
        self.tracks().len()
    }

    /// Every song's id in the order of the database, None for one too short to have any.
    pub fn track_ids(&self) -> impl Iterator<Item = Option<u32>> {
        self.tracks().iter().map(|t| get_u32(t, 0x10))
    }

    /// An id no song has, nor a podcast in its playlist; None when they have run out.
    pub fn free_track_id(&self) -> Option<u32> {
        let lists = self.datasets.iter().filter_map(|d| if let Items::Playlists(p) = &d.items { Some(p) } else { None });
        let podcasts = lists.flatten().flat_map(|p| &p.members).filter(|m| is_podcast(m)).filter_map(|m| get_u32(m, 0x14));
        self.track_ids().flatten().chain(podcasts).max().unwrap_or(0).checked_add(1)
    }

    /// A field of a song's header, when the header reaches that far.
    pub(crate) fn track_field(&self, place: usize, at: usize) -> Option<u32> {
        let t = self.tracks().get(place)?;
        let header = get_u32(t, 4)? as usize;
        if at + 4 <= header { get_u32(t, at) } else { None }
    }

    pub(crate) fn track_header_len(&self, place: usize) -> Option<usize> {
        let t = self.tracks().get(place)?;
        get_u32(t, 4).map(|h| h as usize).filter(|h| *h <= t.len())
    }

    /// The bytes of a song: a new one gets a member in every copy of the master playlist too.
    pub fn add_track(&mut self, new: &NewTrack) -> Result<()> {
        let tracks = self.tracks_mut().ok_or_else(|| Error::Damaged(words::t("The database has no song list to add to.").into()))?;
        tracks.push(new.to_chunk());
        self.places = None;
        self.each_prefix(order::dropped);
        for lists in self.playlist_sets() {
            // Only a real master: a set whose first playlist is the podcasts' has none.
            if let Some(master) = lists.iter_mut().find(|p| p.is_master()) {
                let member = member(master.members.first(), new.id);
                master.members.push(member);
            }
        }
        Ok(())
    }

    /// Take songs out of the library and out of every playlist. How many there were.
    pub fn remove_tracks(&mut self, ids: &HashSet<u32>) -> usize {
        let listed = |chunk: &[u8], at| get_u32(chunk, at).is_some_and(|id| ids.contains(&id));
        let Some(tracks) = self.tracks_mut() else { return 0 };
        let gone: Vec<bool> = tracks.iter().map(|t| listed(t, 0x10)).collect();
        let removed = gone.iter().filter(|g| **g).count();
        if removed > 0 {
            tracks.retain(|t| !listed(t, 0x10));
            self.places = None;
            for list in self.playlist_sets().flatten() {
                let before = list.members.len();
                list.members.retain(|m| is_podcast(m) || !listed(m, 0x18));
                if list.members.len() < before {
                    // A podcast none of whose episodes are left.
                    let with: HashSet<_> = list.members.iter().filter(|m| !is_podcast(m)).map(|m| get_u32(m, 0x20)).collect();
                    list.members.retain(|m| !is_podcast(m) || with.contains(&get_u32(m, 0x14)));
                }
            }
            self.each_prefix(|p| order::without(p, &gone));
        }
        removed
    }

    /// Change what is before the songs in the playlists.
    pub(crate) fn each_prefix(&mut self, change: impl Fn(&[u8]) -> Option<Vec<u8>>) {
        for list in self.playlist_sets().flatten() {
            if let Some(new) = change(&list.prefix) {
                list.prefix = new;
            }
        }
    }

    /// Change a song. False when it isn't there or is damaged; then nothing changed.
    pub fn edit_track(&mut self, id: u32, edit: &TrackEdit) -> bool {
        let Some(track) = self.track_mut(id) else { return false };
        match edited(track, edit) {
            Some(new) => {
                *track = new;
                if edit.sorts() {
                    self.each_prefix(order::dropped);
                }
                true
            }
            None => false,
        }
    }

    /// A song's lasting number, and what it says of its picture. None if it isn't there or its header is too short for one.
    pub(crate) fn has_cover(&mut self, id: u32) -> Option<(u64, HasCover)> {
        let t = self.track_mut(id).filter(|t| header_reaches(t, 0x164))?;
        let part = |from: usize| [t[from], t[from + 1], t[from + 2], t[from + 3]];
        Some((get_u64(t, 0x70)?, HasCover { count: [t[0x7C], t[0x7D]], size: part(0x80), has: t[0xA4], image_id: part(0x160) }))
    }

    pub(crate) fn put_back_cover(&mut self, id: u32, was: HasCover) {
        if let Some(t) = self.track_mut(id).filter(|t| header_reaches(t, 0x164)) {
            t[0x7C..0x7E].copy_from_slice(&was.count);
            t[0x80..0x84].copy_from_slice(&was.size);
            t[0xA4] = was.has;
            t[0x160..0x164].copy_from_slice(&was.image_id);
        }
    }

    /// Link a song to its picture. False when it isn't there or its header is too short for one.
    pub fn set_cover(&mut self, id: u32, cover: Cover) -> bool {
        match self.track_mut(id) {
            Some(t) if header_reaches(t, 0x164) => {
                put_cover(t, 1, cover);
                true
            }
            _ => false,
        }
    }

    /// Unlink every song from its picture, for making them all anew.
    pub fn clear_covers(&mut self) {
        for t in self.tracks_mut().into_iter().flatten().filter(|t| header_reaches(t, 0x164)) {
            put_cover(t, 0, Cover { image_id: 0, size: 0 });
        }
    }

    /// A song's file got lyrics, which changed its size too (0: leave the size).
    pub fn set_lyrics(&mut self, id: u32, file_size: u32) -> bool {
        match self.track_mut(id) {
            Some(t) if header_reaches(t, 0xB4) => {
                t[0xB0] = 1;
                if file_size > 0 {
                    t[0x24..0x28].copy_from_slice(&file_size.to_le_bytes());
                }
                true
            }
            _ => false,
        }
    }

    fn track_mut(&mut self, id: u32) -> Option<&mut Vec<u8>> {
        if self.places.is_none() {
            self.places = Some(self.track_ids().enumerate().filter_map(|(i, id)| Some((id?, i))).collect());
        }
        let place = *self.places.as_ref()?.get(&id)?;
        self.tracks_mut()?.get_mut(place)
    }

    // ---- playlists: the songs in them stay in the library ----

    /// The playlists of every set that has them. iTunes keeps two copies of all, and both must say the same.
    fn playlist_sets(&mut self) -> impl Iterator<Item = &mut Vec<List>> {
        self.datasets.iter_mut().filter_map(|d| if let Items::Playlists(p) = &mut d.items { Some(p) } else { None })
    }

    /// Every copy of one playlist, never the master. 0 is no identity: many could have it.
    fn copies(&mut self, pid: u64) -> impl Iterator<Item = &mut List> {
        self.playlist_sets().flatten().filter(move |p| pid != 0 && !p.is_master() && p.pid() == pid)
    }

    /// Masters over all sets: a healthy database has one in each.
    pub fn master_count(&self) -> usize {
        let lists = self.datasets.iter().filter_map(|d| if let Items::Playlists(p) = &d.items { Some(p) } else { None });
        lists.flatten().filter(|p| p.is_master()).count()
    }

    /// A new, empty playlist; its identity.
    pub fn create_playlist(&mut self, name: &str) -> Result<u64> {
        let taken: HashSet<u64> = self.playlist_sets().flatten().map(|p| p.pid()).collect();
        let pid = (0u32..).map(|i| RandomState::new().hash_one(i)).find(|p| *p != 0 && !taken.contains(p)).expect("endless");
        self.create_playlist_as(name, pid)?;
        Ok(pid)
    }

    /// As above, with an identity of the caller's.
    pub fn create_playlist_as(&mut self, name: &str, pid: u64) -> Result<()> {
        for lists in self.playlist_sets() {
            // Shaped like one of the iPod's own - not a smart one, whose rules would come along.
            let model = lists.iter().find(|p| !p.is_master() && !p.is_smart());
            let mut prefix = model.map_or_else(|| header(b"mhyp", 0x6C), |p| p.prefix.clone());
            let len = prefix.len();
            if len > 0x14 {
                prefix[0x14] = 0; // not the master
            }
            if len >= 0x2C {
                prefix[0x2A..0x2C].fill(0); // not the podcasts
            }
            if len >= 0x30 {
                put_u32(&mut prefix, 0x2C, 1)?; // sorted by hand, or the order of the songs would not stick
            }
            if len >= 0x24 {
                put(&mut prefix, 0x1C, &pid.to_le_bytes())?;
            }
            let prefix = renamed(&prefix, name).unwrap_or(prefix);
            lists.push(List { prefix, ..Default::default() });
        }
        Ok(())
    }

    pub fn remove_playlist(&mut self, pid: u64) -> bool {
        let mut removed = false;
        for lists in self.playlist_sets() {
            let before = lists.len();
            lists.retain(|p| pid == 0 || p.is_master() || p.pid() != pid);
            removed |= lists.len() < before;
        }
        removed
    }

    pub fn rename_playlist(&mut self, pid: u64, name: &str) -> bool {
        let mut found = false;
        for list in self.copies(pid) {
            if let Some(prefix) = renamed(&list.prefix, name) {
                list.prefix = prefix;
            }
            found = true;
        }
        found
    }

    /// Add songs of the library at the end, those not in it yet. False when that changes nothing.
    pub fn add_to_playlist(&mut self, pid: u64, ids: &[u32]) -> bool {
        let model = self.member_model();
        let mut changed = false;
        for list in self.copies(pid) {
            let mut there: HashSet<u32> = list.ids().flatten().collect();
            for &id in ids {
                if there.insert(id) {
                    list.members.push(member(model.as_ref(), id));
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn remove_from_playlist(&mut self, pid: u64, ids: &HashSet<u32>) -> bool {
        let mut changed = false;
        for list in self.copies(pid) {
            let before = list.members.len();
            list.members.retain(|m| !get_u32(m, 0x18).is_some_and(|id| ids.contains(&id)));
            changed |= list.members.len() < before;
        }
        changed
    }

    /// Put a playlist in this order; songs not named follow, as they were. False when there is no such playlist.
    pub fn reorder_playlist(&mut self, pid: u64, order: &[u32]) -> bool {
        let mut rank = HashMap::new();
        for (i, id) in order.iter().enumerate() {
            rank.entry(*id).or_insert(i);
        }
        let mut found = false;
        for list in self.copies(pid) {
            let place = |m: &Vec<u8>| get_u32(m, 0x18).and_then(|id| rank.get(&id).copied()).unwrap_or(usize::MAX);
            // One that is in this order already stays byte for byte as it is.
            if !list.members.is_sorted_by_key(place) {
                list.members.sort_by_key(place);
                list.keep_order();
            }
            found = true;
        }
        found
    }

    /// Whatever iTunes sorted it by, the order of its songs counts from now on.
    pub fn sort_by_hand(&mut self, pid: u64) {
        for list in self.copies(pid) {
            if get_u32(&list.prefix, 0x04).is_some_and(|header| header >= 0x30) && let Some(order) = list.prefix.get_mut(0x2C..0x30) {
                order.copy_from_slice(&1u32.to_le_bytes());
            }
        }
    }

    /// Make these the playlist's songs, in this order. False when they already are.
    pub fn set_playlist(&mut self, pid: u64, ids: &[u32]) -> bool {
        let model = self.member_model();
        let mut changed = false;
        for list in self.copies(pid) {
            if !list.ids().eq(ids.iter().map(|id| Some(*id))) {
                list.members = ids.iter().map(|id| member(model.as_ref(), *id)).collect();
                list.keep_order();
                changed = true;
            }
        }
        changed
    }

    fn member_model(&mut self) -> Option<Vec<u8>> {
        self.playlist_sets().flatten().find_map(|p| p.members.first().cloned())
    }
}

impl Dataset {
    fn parse(r: &Reader, start: i32, header: i32, total: i32) -> Result<Dataset> {
        let kind = r.u32(start + 0x0C)?;
        if !(1..=3).contains(&kind) {
            let items = Items::Whole(r.slice(start, total)?.to_vec());
            return Ok(Dataset { kind, header: vec![], list: vec![], items, trailing: vec![] });
        }
        let (list, end) = (start + header, start + total);
        let list_header = r.u32(list + 4)?;
        let declared = r.u32(list + 8)?;
        let list_bytes = r.slice(list, list_header as i32)?.to_vec();
        let mut at = add(list, list_header);
        let items = if kind == 1 {
            Items::Tracks(chunks(r, &mut at, end, b"mhit", declared, |at, n| Ok(r.slice(at, n)?.to_vec()))?)
        } else {
            Items::Playlists(chunks(r, &mut at, end, b"mhyp", declared, |at, n| List::parse(r, at, at + n))?)
        };
        let trailing = rest(r, at, end)?;
        Ok(Dataset { kind, header: r.slice(start, header)?.to_vec(), list: list_bytes, items, trailing })
    }

    fn write(&self, out: &mut Vec<u8>) -> Result<()> {
        let start = out.len();
        let count = match &self.items {
            Items::Whole(all) => {
                out.extend(all);
                return Ok(());
            }
            Items::Tracks(t) => t.len(),
            Items::Playlists(p) => p.len(),
        };
        out.extend(&self.header);
        let list = out.len();
        out.extend(&self.list);
        put_u32(&mut out[list..], 0x08, count as u32)?; // in a list this is the count
        match &self.items {
            Items::Tracks(tracks) => tracks.iter().for_each(|t| out.extend(t)),
            Items::Playlists(lists) => {
                for p in lists {
                    let start = out.len();
                    out.extend(&p.prefix);
                    let prefix = out.len();
                    p.members.iter().for_each(|m| out.extend(m));
                    out.extend(&p.trailing);
                    let total = length(out.len() - start)?;
                    put_u32(&mut out[start..prefix], 0x08, total)?;
                    put_u32(&mut out[start..prefix], 0x10, p.members.len() as u32)?;
                }
            }
            Items::Whole(_) => {}
        }
        out.extend(&self.trailing);
        let total = length(out.len() - start)?;
        put_u32(&mut out[start..list], 0x08, total)
    }
}

impl List {
    fn parse(r: &Reader, start: i32, end: i32) -> Result<List> {
        let (mhods, declared) = (r.u32(start + 0x0C)?, r.u32(start + 0x10)?);
        let mut at = add(start, r.u32(start + 4)?);
        chunks(r, &mut at, end, b"mhod", mhods, |_, _| Ok(()))?;
        let prefix = r.slice(start, at - start)?.to_vec();
        let members = chunks(r, &mut at, end, b"mhip", declared, |at, n| Ok(r.slice(at, n)?.to_vec()))?;
        Ok(List { prefix, members, trailing: rest(r, at, end)? })
    }

    fn is_master(&self) -> bool {
        self.prefix.get(0x14).is_some_and(|b| *b != 0)
    }

    fn pid(&self) -> u64 {
        get_u64(&self.prefix, 0x1C).unwrap_or(0)
    }

    fn ids(&self) -> impl Iterator<Item = Option<u32>> {
        self.members.iter().map(|m| get_u32(m, 0x18))
    }

    /// Has the rules of a smart playlist (mhods 50 and 51).
    fn is_smart(&self) -> bool {
        mhods(&self.prefix).0.iter().any(|m| matches!(get_u32(m, 0x0C), Some(50 | 51)))
    }

    /// The iPod keeps the order of the songs only with 1 here ("by hand"). 0, which Mixtape itself once wrote, is
    /// nobody's choice; any other is iTunes's and stays.
    fn keep_order(&mut self) {
        if get_u32(&self.prefix, 0x2C) == Some(0) {
            self.prefix[0x2C] = 1;
        }
    }
}

impl NewTrack<'_> {
    fn to_chunk(&self) -> Vec<u8> {
        let mut h = header(b"mhit", 0x184);
        let mut set = |at: usize, value: u32| h[at..at + 4].copy_from_slice(&value.to_le_bytes());
        set(0x10, self.id);
        set(0x14, 1); // visible
        set(0x20, self.added); // last changed
        set(0x24, self.file_size);
        set(0x28, self.length_ms);
        set(0x2C, self.track_number);
        set(0x30, self.total_tracks);
        set(0x34, self.year);
        set(0x38, self.bitrate);
        set(0x3C, self.sample_rate << 16);
        set(0x68, self.added);
        set(0xD0, self.media_type);
        h[0x70..0x78].copy_from_slice(&self.dbid.to_le_bytes());
        h[0x1D] = self.is_mp3 as u8;
        h[0xB0] = self.has_lyrics as u8;
        if let Some(cover) = self.cover {
            put_cover(&mut h, 1, cover);
        }
        if self.media_type & 0x62 != 0 {
            // A video: left out of shuffle, goes on where it was stopped, listed under Videos.
            for at in [0xA5, 0xA6, 0xB1] {
                h[at] = 1;
            }
        }
        let texts = [(1, self.title), (4, self.artist), (3, self.album), (5, self.genre), (6, self.file_type)];
        let mut mhods: Vec<_> = texts.iter().filter(|t| !t.1.is_empty()).map(|t| text_mhod(t.0, t.1)).collect();
        mhods.push(text_mhod(2, self.location));
        joined(h, &mhods, &[])
    }
}

/// The chunks of a list, up to the first that is damaged.
fn chunks<T>(r: &Reader, at: &mut i32, end: i32, tag: &[u8; 4], declared: u32, mut each: impl FnMut(i32, i32) -> Result<T>) -> Result<Vec<T>> {
    let mut all = Vec::new();
    for _ in 0..declared {
        let Some(found) = r.chunk(*at, tag, end)? else { break };
        all.push(each(*at, found.total as i32)?);
        *at += found.total as i32;
    }
    Ok(all)
}

fn rest(r: &Reader, at: i32, end: i32) -> Result<Vec<u8>> {
    if at < end { Ok(r.slice(at, end - at)?.to_vec()) } else { Ok(vec![]) }
}

fn length(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error::Damaged(words::t("The database would be over 4 GB.").into()))
}

/// The mhods after a chunk's own header, and what is behind them. The last is None when one of them is damaged.
pub(crate) fn mhods(chunk: &[u8]) -> (Vec<&[u8]>, Option<&[u8]>) {
    let mut found = Vec::new();
    let (Some(header), Some(count)) = (get_u32(chunk, 4), get_u32(chunk, 0x0C)) else { return (found, None) };
    let Some(mut rest) = chunk.get(header as usize..).filter(|_| header >= 16) else { return (found, None) };
    for _ in 0..count {
        let total = get_u32(rest, 8).filter(|n| *n >= 12 && rest.len() >= 16);
        let Some((mhod, after)) = total.and_then(|n| rest.split_at_checked(n as usize)) else { return (found, None) };
        found.push(mhod);
        rest = after;
    }
    (found, Some(rest))
}

/// A chunk of this header and these mhods, its count and length worked out.
pub(crate) fn joined(mut header: Vec<u8>, mhods: &[Vec<u8>], trailing: &[u8]) -> Vec<u8> {
    let total = header.len() + mhods.iter().map(Vec::len).sum::<usize>() + trailing.len();
    header[0x08..0x0C].copy_from_slice(&(total as u32).to_le_bytes());
    header[0x0C..0x10].copy_from_slice(&(mhods.len() as u32).to_le_bytes());
    mhods.iter().for_each(|m| header.extend(m));
    header.extend(trailing);
    header
}

/// The song with the edit made; None when it is damaged.
fn edited(track: &[u8], e: &TrackEdit) -> Option<Vec<u8>> {
    let mut h = track.get(..get_u32(track, 4)? as usize).filter(|h| h.len() >= 0x20)?.to_vec();
    let (old, trailing) = mhods(track);
    let trailing = trailing?;
    if let Some(rating) = e.rating {
        h[0x1F] = rating;
    }
    // Only fields this iPod's (maybe shorter) header has.
    let numbers = [(0x34, e.year), (0x2C, e.track_number), (0x50, e.play_count), (0x58, e.last_played), (0x30, e.total_tracks), (0x5C, e.disc_number), (0x60, e.total_discs)];
    for (at, value) in numbers {
        if let Some(value) = value {
            let _ = put_u32(&mut h, at, value);
        }
    }
    let texts = [(1, e.title), (4, e.artist), (3, e.album), (5, e.genre), (22, e.album_artist), (12, e.composer), (8, e.comment)];
    let texts: Vec<(u32, &str)> = texts.into_iter().filter_map(|(kind, text)| Some((kind, text?))).collect();
    let mut new = Vec::with_capacity(old.len() + texts.len());
    let mut done = HashSet::new();
    for mhod in old {
        let kind = get_u32(mhod, 0x0C)?;
        match texts.iter().find(|t| t.0 == kind) {
            None => new.push(mhod.to_vec()),
            Some((_, text)) => {
                done.insert(kind);
                if !text.is_empty() {
                    new.push(text_mhod(kind, text));
                }
            }
        }
    }
    new.extend(texts.iter().filter(|(kind, text)| !done.contains(kind) && !text.is_empty()).map(|(kind, text)| text_mhod(*kind, text)));
    Some(joined(h, &new, trailing))
}

/// A playlist's prefix with another name; None when it is damaged.
fn renamed(prefix: &[u8], name: &str) -> Option<Vec<u8>> {
    let (old, trailing) = mhods(prefix);
    let trailing = trailing?;
    let is_name = |m: &[u8]| get_u32(m, 0x0C) == Some(1);
    let mut new: Vec<_> = old.iter().map(|m| if is_name(m) { text_mhod(1, name) } else { m.to_vec() }).collect();
    if !old.iter().any(|m| is_name(m)) {
        new.insert(0, text_mhod(1, name));
    }
    Some(joined(prefix[..get_u32(prefix, 4)? as usize].to_vec(), &new, trailing))
}

/// A member of the podcasts' playlist that is no song, but the name of a podcast. Its episodes say which one's they are.
fn is_podcast(member: &[u8]) -> bool {
    header_reaches(member, 0x24) && get_u32(member, 0x10).is_some_and(|f| f & 0x100 != 0)
}

/// A member of a playlist, shaped like one that is there already.
fn member(model: Option<&Vec<u8>>, id: u32) -> Vec<u8> {
    let mut m = model.filter(|m| m.len() >= 0x1C).cloned().unwrap_or_else(|| {
        let mut m = header(b"mhip", 0x4C);
        m[0x08] = 0x4C;
        m
    });
    m[0x18..0x1C].copy_from_slice(&id.to_le_bytes());
    m
}

fn header_reaches(chunk: &[u8], len: usize) -> bool {
    chunk.len() >= len && get_u32(chunk, 4).is_some_and(|h| h as usize >= len)
}

/// In a header of at least 0x164 bytes.
fn put_cover(h: &mut [u8], count: u16, cover: Cover) {
    h[0x7C..0x7E].copy_from_slice(&count.to_le_bytes());
    h[0x80..0x84].copy_from_slice(&cover.size.to_le_bytes());
    h[0xA4] = if count > 0 { 1 } else { 2 }; // 2 = none
    h[0x160..0x164].copy_from_slice(&cover.image_id.to_le_bytes());
}
