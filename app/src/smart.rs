//! Smart playlists: which songs of an iPod belong to a list is said by rules. On the iPod it is a playlist as any other;
//! the rules are kept here, in a file of their own. What the other Mixtape has is taken over; its settings are only read.

use crate::library::Track;
use crate::settings;
use crate::words::{say, t};
use mixtape_core::put::Writer;
use serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A list, and what the songs in it have in common. The names in the file are those of the other Mixtape.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Smart {
    /// That of its playlist on the iPod.
    #[serde(rename = "PersistentId")]
    pub pid: u64,
    pub name: String,
    /// All of the rules, or any of them.
    pub match_all: bool,
    pub rules: Vec<Rule>,
    /// So many songs at most; 0: all.
    pub limit: u32,
    #[serde(rename = "LimitSort")]
    pub sort: Sort,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Rule {
    pub field: Field,
    #[serde(rename = "Op")]
    pub is: How,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Field {
    Title,
    Album,
    AlbumArtist,
    Genre,
    Composer,
    Comment,
    Year,
    Rating,
    PlayCount,
    Bitrate,
    DateAdded,
    LastPlayed,
    #[default]
    #[serde(other)]
    Artist,
}

/// What a field holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    Number,
    Stars,
    /// So many days ago.
    Days,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    #[default]
    Contains,
    NotContains,
    Is,
    IsNot,
    StartsWith,
    AtLeast,
    AtMost,
    More,
    Less,
    Within,
    NotWithin,
    /// Of a later version: no song is meant.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Sort {
    Title,
    Artist,
    Album,
    MostPlayed,
    LeastPlayed,
    HighestRated,
    RecentlyPlayed,
    Random,
    #[default]
    #[serde(other)]
    Added,
}

impl Field {
    pub const ALL: [(Field, &str); 13] = [
        (Field::Artist, "Artist"), (Field::Album, "Album"), (Field::AlbumArtist, "Album artist"), (Field::Title, "Title"), (Field::Genre, "Genre"), (Field::Composer, "Composer"), (Field::Comment, "Comment"),
        (Field::Year, "Year"), (Field::Rating, "Stars"), (Field::PlayCount, "Plays"), (Field::Bitrate, "Bitrate"), (Field::DateAdded, "Added"), (Field::LastPlayed, "Last played"),
    ];

    pub fn kind(self) -> Kind {
        match self {
            Field::Year | Field::PlayCount | Field::Bitrate => Kind::Number,
            Field::Rating => Kind::Stars,
            Field::DateAdded | Field::LastPlayed => Kind::Days,
            _ => Kind::Text,
        }
    }

    pub fn name(self) -> &'static str {
        t(Field::ALL.iter().find(|f| f.0 == self).map_or("", |f| f.1))
    }
}

impl Kind {
    /// What can be asked of it; the first is the usual one.
    pub fn all(self) -> &'static [(How, &'static str)] {
        match self {
            Kind::Text => &[(How::Contains, "contains"), (How::NotContains, "doesn't contain"), (How::Is, "is"), (How::IsNot, "isn't"), (How::StartsWith, "begins with")],
            Kind::Number | Kind::Stars => &[(How::AtLeast, "at least"), (How::AtMost, "at most"), (How::Is, "is"), (How::IsNot, "isn't"), (How::More, "more than"), (How::Less, "less than")],
            Kind::Days => &[(How::Within, "in the last"), (How::NotWithin, "not in the last")],
        }
    }
}

impl Sort {
    pub const ALL: [(Sort, &str); 9] = [
        (Sort::Added, "Newest first"), (Sort::Title, "Title"), (Sort::Artist, "Artist"), (Sort::Album, "Album"), (Sort::MostPlayed, "Most played first"),
        (Sort::LeastPlayed, "Least played first"), (Sort::HighestRated, "Most stars first"), (Sort::RecentlyPlayed, "Last heard first"), (Sort::Random, "At random"),
    ];

    pub fn name(self) -> &'static str {
        t(Sort::ALL.iter().find(|s| s.0 == self).map_or("", |s| s.1))
    }
}

impl Rule {
    /// The number in it, if it wants one.
    fn number(&self) -> Option<f64> {
        self.value.trim().replace(',', ".").parse().ok().filter(|n: &f64| n.is_finite())
    }

    /// It can find something.
    pub fn is_good(&self) -> bool {
        self.field.kind() == Kind::Text || self.number().is_some()
    }

    pub fn word(&self) -> &'static str {
        self.field.kind().all().iter().find(|w| w.0 == self.is).map_or("?", |w| t(w.1))
    }

    fn meets(&self, t: &Track, now: i64) -> bool {
        let none = crate::library::More::default();
        let more = t.more.as_deref().unwrap_or(&none);
        let days = |when: i64| (when > 0).then(|| ((now - when) as f64 / 86_400.0).max(0.0));
        let (number, days) = match self.field {
            Field::Year => (more.year as f64, None),
            Field::Rating => (t.stars as f64, None),
            Field::PlayCount => (t.plays as f64, None),
            Field::Bitrate => (more.bitrate as f64, None),
            Field::DateAdded => (0.0, days(t.added)),
            Field::LastPlayed => (0.0, days(t.last)),
            _ => {
                let text = match self.field {
                    Field::Title => &t.title,
                    Field::Album => &t.album,
                    Field::AlbumArtist => &more.album_artist,
                    Field::Genre => &more.genre,
                    Field::Composer => &more.composer,
                    Field::Comment => &more.comment,
                    _ => &t.artist,
                };
                let (text, value) = (text.trim().to_lowercase(), self.value.trim().to_lowercase());
                return match self.is {
                    How::Contains => text.contains(&value),
                    // Nothing asked is nothing to keep out.
                    How::NotContains => value.is_empty() || !text.contains(&value),
                    How::Is => text == value,
                    How::IsNot => text != value,
                    How::StartsWith => text.starts_with(&value),
                    _ => false,
                };
            }
        };
        let Some(value) = self.number() else { return false };
        match (self.field.kind(), self.is) {
            (Kind::Days, How::Within) => days.is_some_and(|d| d <= value),
            (Kind::Days, How::NotWithin) => days.is_none_or(|d| d > value),
            (Kind::Days, _) => false,
            (_, How::AtLeast) => number >= value,
            (_, How::AtMost) => number <= value,
            (_, How::Is) => number == value,
            (_, How::IsNot) => number != value,
            (_, How::More) => number > value,
            (_, How::Less) => number < value,
            _ => false,
        }
    }
}

impl Smart {
    /// A new one, for songs that are all meant until a rule says more.
    pub fn new(name: &str, rule: Rule, sort: Sort, limit: u32) -> Smart {
        Smart { pid: RandomState::new().hash_one(name).max(1), name: name.into(), match_all: true, rules: vec![rule], limit, sort }
    }

    /// Those that are often wanted.
    pub fn usual() -> [Smart; 5] {
        let of = |name: &str, field: Field, is: How, value: &str, sort: Sort, limit: u32| Smart::new(name, Rule { field, is, value: value.into() }, sort, limit);
        [
            of(t("Recently added"), Field::DateAdded, How::Within, "14", Sort::Added, 0),
            of(t("Recently played"), Field::LastPlayed, How::Within, "14", Sort::RecentlyPlayed, 0),
            of(t("Top rated"), Field::Rating, How::AtLeast, "4", Sort::HighestRated, 0),
            of(t("Most played"), Field::PlayCount, How::AtLeast, "1", Sort::MostPlayed, 25),
            of(t("Never played"), Field::PlayCount, How::Is, "0", Sort::Added, 0),
        ]
    }

    pub fn meets(&self, t: &Track, now: i64) -> bool {
        let mut rules = self.rules.iter().map(|r| r.meets(t, now));
        self.rules.is_empty() || if self.match_all { rules.all(|m| m) } else { rules.any(|m| m) }
    }

    /// Its songs, in its order. `chance` is another number each time.
    pub fn pick(&self, songs: &[Arc<Track>], now: i64, chance: u64) -> Vec<Arc<Track>> {
        let mut all: Vec<&Arc<Track>> = songs.iter().filter(|t| self.meets(t, now)).collect();
        let most = |n: u32| u32::MAX - n;
        match self.sort {
            Sort::Added => all.sort_by_key(|t| std::cmp::Reverse(t.added)),
            Sort::Title => all.sort_by_cached_key(|t| t.title.to_lowercase()),
            Sort::Artist => all.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.album.to_lowercase(), t.place)),
            Sort::Album => all.sort_by_cached_key(|t| (t.album.to_lowercase(), t.place)),
            Sort::MostPlayed => all.sort_by_key(|t| most(t.plays)),
            Sort::LeastPlayed => all.sort_by_key(|t| t.plays),
            Sort::HighestRated => all.sort_by_key(|t| (5 - t.stars.min(5), most(t.plays))),
            Sort::RecentlyPlayed => all.sort_by_key(|t| std::cmp::Reverse(t.last)),
            Sort::Random => all.sort_by_cached_key(|t| {
                // Well mixed also for numbers that follow each other.
                let mut n = chance ^ (t.id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                n = (n ^ n >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                n = (n ^ n >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
                n ^ n >> 31
            }),
        }
        let limit = if self.limit == 0 { usize::MAX } else { self.limit as usize };
        all.into_iter().take(limit).cloned().collect()
    }

    /// In words: "stars at least 4, plays more than 3; most played first, 25 at most".
    pub fn said(&self) -> String {
        let rule = |r: &Rule| {
            let (field, how, value) = (r.field.name().to_lowercase(), r.word(), r.value.trim());
            match r.field.kind() {
                Kind::Days if r.field == Field::DateAdded => say!("added {} {} days", how, value),
                Kind::Days => say!("last played {} {} days", how, value),
                Kind::Text => say!("{} {} “{}”", field, how, value),
                Kind::Stars => say!("stars {} {}", how, value),
                Kind::Number => say!("{} {} {}", field, how, value),
            }
        };
        let rules: Vec<_> = self.rules.iter().filter(|r| r.field.kind() != Kind::Text || !r.value.trim().is_empty() || matches!(r.is, How::Is | How::IsNot)).map(rule).collect();
        let what = if rules.is_empty() { t("all songs").into() } else { rules.join(if self.match_all { t(" and ") } else { t(" or ") }) };
        if self.limit > 0 { say!("{}, {} at most", what, self.limit) } else { what }
    }
}

/// The songs that an iPod's list has now, those with music.
fn songs(writer: &Writer) -> Option<(Vec<Arc<Track>>, mixtape_core::read::Library)> {
    let library = writer.library_now().ok()?;
    let songs = library.tracks.iter().filter(|t| !t.is_video()).map(|t| Arc::new(Track::on_ipod(t, PathBuf::new(), false))).collect();
    Some((songs, library))
}

/// What came of [`put`].
#[derive(Debug, PartialEq)]
pub enum Put {
    /// The iPod has no such list.
    Gone,
    Same(usize),
    New(usize),
}

/// Fill its playlist on the iPod with the songs that it has now by its rules.
pub fn put(writer: &mut Writer, smart: &Smart, now: i64) -> Put {
    let Some((songs, library)) = songs(writer) else { return Put::Gone };
    fill(writer, smart, &songs, &library, now)
}

fn fill(writer: &mut Writer, smart: &Smart, songs: &[Arc<Track>], library: &mixtape_core::read::Library, now: i64) -> Put {
    let Some(list) = library.playlists.iter().find(|p| p.pid == smart.pid && p.pid != 0 && !p.is_master && !p.is_smart && !p.is_podcast) else { return Put::Gone };
    let ids: Vec<u32> = smart.pick(songs, now, RandomState::new().hash_one(now)).iter().map(|t| t.id).collect();
    if ids == list.tracks {
        return Put::Same(ids.len());
    }
    writer.database().set_playlist(smart.pid, &ids);
    Put::New(ids.len())
}

/// Something else is about to be written to this iPod: its smart playlists go along. Those that are drawn by chance stay
/// as they are, until somebody wants others.
pub fn refresh(writer: &mut Writer, smarts: &[Smart], now: i64) {
    if smarts.is_empty() {
        return;
    }
    let Some((songs, library)) = songs(writer) else { return };
    for smart in smarts.iter().filter(|s| s.sort != Sort::Random) {
        fill(writer, smart, &songs, &library, now);
    }
}

pub struct Smarts {
    file: PathBuf,
    pub all: Vec<Smart>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Other {
    smart_playlists: Vec<Smart>,
}

impl Smarts {
    pub fn load(data: &Path, other: &Path) -> Smarts {
        let file = data.join("smart.json");
        let mut smarts = Smarts { file, all: vec![] };
        match settings::read(&smarts.file) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(all) => smarts.all = all,
                // Not ours to throw away: somebody may still save something of it.
                Err(_) => drop(std::fs::rename(&smarts.file, smarts.file.with_extension("damaged.json"))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // It is there, but can't be read now: it isn't to be written over with less.
            Err(_) => {
                smarts.file.clear();
                return smarts;
            }
        }
        let theirs: Other = std::fs::read(other).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or_default();
        let new: Vec<_> = theirs.smart_playlists.into_iter().filter(|s| s.pid != 0 && smarts.of(s.pid).is_none()).collect();
        if !new.is_empty() {
            smarts.all.extend(new);
            smarts.save();
        }
        smarts
    }

    fn save(&self) -> bool {
        serde_json::to_vec_pretty(&self.all).is_ok_and(|json| settings::write(&self.file, &json))
    }

    pub fn of(&self, pid: u64) -> Option<&Smart> {
        self.all.iter().find(|s| s.pid == pid)
    }

    /// It is on the iPod now. False if its rules can't be saved here.
    pub fn keep(&mut self, smart: Smart) -> bool {
        self.all.retain(|s| s.pid != smart.pid);
        self.all.push(smart);
        self.save()
    }

    pub fn rename(&mut self, pid: u64, name: &str) -> bool {
        let Some(smart) = self.all.iter_mut().find(|s| s.pid == pid) else { return true };
        smart.name = name.into();
        self.save()
    }

    /// Its playlist was deleted.
    pub fn forget(&mut self, pid: u64) -> bool {
        let n = self.all.len();
        self.all.retain(|s| s.pid != pid);
        self.all.len() == n || self.save()
    }
}

#[cfg(test)]
mod tests;
