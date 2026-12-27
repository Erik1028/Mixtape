//! Tags that differ only by accident: spaces too many, and one artist or album written in several ways. It only says
//! what could be put right; see [`crate::change`] for the rest. The songs' files keep their tags as they are.

use crate::library::fold;
use crate::words::t;
use mixtape_core::edit::TrackEdit;
use mixtape_core::read::Track;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tag {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
}

impl Tag {
    const ALL: [Tag; 5] = [Tag::Title, Tag::Artist, Tag::Album, Tag::AlbumArtist, Tag::Genre];

    pub fn name(self) -> &'static str {
        [t("Title"), t("Artist"), t("Album"), t("Album artist"), t("Genre")][self as usize]
    }

    fn of(self, t: &Track) -> &str {
        let all = [&t.title, &t.artist, &t.album, &t.album_artist, &t.genre];
        all[self as usize].as_deref().unwrap_or_default()
    }
}

/// Where it says this, it is to say that.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    pub tag: Tag,
    pub from: String,
    pub to: String,
    /// So many songs say so.
    pub songs: usize,
    /// It is only about spaces.
    pub spaces: bool,
    /// Whose album it is: that of somebody else may be called nearly the same. Empty for all other names.
    pub by: String,
}

/// No space at either end, and one where there are several.
fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What two ways to write a name have in common.
fn key(s: &str) -> String {
    let all: Vec<char> = fold(s).chars().collect();
    let is_number = |i: Option<usize>| i.and_then(|i| all.get(i)).is_some_and(|c| c.is_numeric());
    let letter = |(i, c): (usize, &char)| match c {
        c if c.is_alphanumeric() || c.is_whitespace() => Some(*c),
        // "20/20" isn't "2020", nor is "Vol. 1.1" "Vol. 11".
        _ if is_number(i.checked_sub(1)) && is_number(Some(i + 1)) => Some(' '),
        _ => None,
    };
    clean(&all.iter().enumerate().filter_map(letter).collect::<String>())
}

/// Whose album a song is on.
fn owner(t: &Track) -> String {
    let of = |tag: Tag| clean(tag.of(t));
    Some(of(Tag::AlbumArtist)).filter(|s| !s.is_empty()).unwrap_or_else(|| of(Tag::Artist))
}

/// Those that concern the most songs come first.
pub fn plan(tracks: &[Track]) -> Vec<Fix> {
    let songs = || tracks.iter().filter(|t| !t.is_video());
    // Most songs decide; else the one that is written out, as "Ákos" is and "akos" isn't.
    let full = |s: &str| s.chars().filter(|c| c.is_uppercase() || !c.is_ascii()).count();
    let best = |ways: &BTreeMap<String, usize>| ways.iter().max_by(|a, b| (a.1, full(a.0)).cmp(&(b.1, full(b.0))).then(b.0.cmp(a.0))).map(|b| b.0.clone()).unwrap_or_default();
    // An artist and the artist of an album are the same people: both are to be written in the same way.
    let mut people: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for t in songs() {
        let names = [Tag::Artist, Tag::AlbumArtist].map(|tag| clean(tag.of(t)));
        for name in names.iter().enumerate().filter(|(i, n)| *i == 0 || **n != names[0]).map(|n| n.1) {
            *people.entry(key(name)).or_default().entry(name.clone()).or_default() += 1;
        }
    }
    let mut all = vec![];
    for tag in Tag::ALL {
        let mut dirty: BTreeMap<&str, usize> = BTreeMap::new();
        songs().map(|t| tag.of(t)).filter(|s| !clean(s).is_empty() && clean(s) != **s).for_each(|s| *dirty.entry(s).or_default() += 1);
        all.extend(dirty.into_iter().map(|(from, songs)| Fix { tag, from: from.into(), to: clean(from), songs, spaces: true, by: String::new() }));
        // Titles and genres that are nearly the same may well be meant so.
        if matches!(tag, Tag::Title | Tag::Genre) {
            continue;
        }
        // Whose it is comes with an album only, by one of the ways to write that.
        let mut ways: BTreeMap<(String, String), (String, BTreeMap<String, usize>)> = BTreeMap::new();
        for t in songs() {
            let (name, by) = (clean(tag.of(t)), if tag == Tag::Album { owner(t) } else { String::new() });
            let key = (key(&by), key(&name));
            if !key.1.is_empty() {
                *ways.entry(key).or_insert_with(|| (by, BTreeMap::new())).1.entry(name).or_default() += 1;
            }
        }
        for ((_, key), (by, ways)) in ways {
            let best = best(if tag == Tag::Album { &ways } else { &people[&key] });
            all.extend(ways.into_iter().filter(|w| w.0 != best).map(|(from, songs)| Fix { tag, from, to: best.clone(), songs, spaces: false, by: by.clone() }));
        }
    }
    all.sort_by_cached_key(|f| (std::cmp::Reverse(f.songs), fold(&f.from)));
    all
}

/// How many songs are changed by these; one that is meant by two of them counts once.
pub fn many(tracks: &[Track], fixes: &[Fix]) -> usize {
    edits(tracks, fixes).len()
}

/// What each song is to say. A name that has spaces too many may be one to be written in another way, too.
pub fn edits(tracks: &[Track], fixes: &[Fix]) -> Vec<(u32, [Option<String>; 5])> {
    let of: HashMap<(Tag, bool, &str, String), &str> = fixes.iter().map(|f| ((f.tag, f.spaces, f.from.as_str(), key(&f.by)), f.to.as_str())).collect();
    let is_any = |tag: Tag| fixes.iter().any(|f| f.tag == tag);
    let is_any = Tag::ALL.map(is_any);
    let song = |t: &Track| {
        let new = Tag::ALL.map(|tag| {
            if !is_any[tag as usize] {
                return None;
            }
            let (was, plain) = (tag.of(t), clean(tag.of(t)));
            let by = if tag == Tag::Album { key(&owner(t)) } else { String::new() };
            let to = of.get(&(tag, false, plain.as_str(), by)).or_else(|| of.get(&(tag, true, was, String::new())));
            to.filter(|to| **to != was).map(|to| to.to_string())
        });
        new.iter().any(Option::is_some).then_some((t.id, new))
    };
    tracks.iter().filter(|t| !t.is_video()).filter_map(song).collect()
}

pub fn edit(new: &[Option<String>; 5]) -> TrackEdit<'_> {
    let [title, artist, album, album_artist, genre] = new.each_ref().map(|s| s.as_deref());
    TrackEdit { title, artist, album, album_artist, genre, ..TrackEdit::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: u32, title: &str, artist: &str, album: &str) -> Track {
        Track { id, title: Some(title.into()), artist: Some(artist.into()), album: Some(album.into()), media_type: 1, ..Track::default() }
    }

    #[test]
    fn names_that_differ_by_accident() {
        let film = Track { media_type: 2, ..song(9, " Film ", "akos", "") };
        let all = [
            song(1, "One", "Ákos", "Új törvény"), song(2, " Two  x", "akos", "Új törvény"), song(3, "Three", "Ákos ", "Uj torveny"),
            song(4, "one", "AC/DC", ""), song(5, "One", "ACDC", ""), song(6, "!", "?", "東京"), film,
        ];
        let plan = plan(&all);
        let said: Vec<_> = plan.iter().map(|f| (f.tag, f.from.as_str(), f.to.as_str(), f.songs, f.spaces)).collect();
        assert_eq!(said, [
            (Tag::Title, " Two  x", "Two x", 1, true),
            (Tag::Artist, "ACDC", "AC/DC", 1, false),
            (Tag::Artist, "akos", "Ákos", 1, false),
            (Tag::Artist, "Ákos ", "Ákos", 1, true),
            (Tag::Album, "Uj torveny", "Új törvény", 1, false),
        ]);
        assert_eq!(many(&all, &plan), 3);
        let new = edits(&all, &plan);
        assert_eq!(new[0], (2, [Some("Two x".into()), Some("Ákos".into()), None, None, None]));
        assert_eq!(new[1], (3, [None, Some("Ákos".into()), Some("Új törvény".into()), None, None]));
        // Only the spaces: the other way to write it stays.
        assert_eq!(edits(&all, &plan[..0]).len(), 0);
        let spaces: Vec<Fix> = plan.iter().filter(|f| f.spaces).cloned().collect();
        assert_eq!(edits(&all, &spaces), [(2, [Some("Two x".into()), None, None, None, None]), (3, [None, Some("Ákos".into()), None, None, None])]);
        assert!(super::plan(&all[..1]).is_empty());
    }

    /// Albums of two artists whose names are nearly the same, and numbers that aren't.
    #[test]
    fn names_that_differ_for_a_reason() {
        let on = |id, artist: &str, by: &str, album: &str| Track { album_artist: Some(by.into()), ..song(id, "x", artist, album) };
        assert!(plan(&[on(1, "The Beach Boys", "", "20/20"), on(2, "Bon Jovi", "", "2020"), on(3, "A", "", "Live!"), on(4, "B", "", "Live")]).is_empty());
        assert!(plan(&[on(1, "A", "", "Vol. 1.1"), on(2, "A", "", "Vol. 11"), on(3, "A", "", "Vol. 1-2"), on(4, "A", "", "Vol. 12")]).is_empty());
        // One of these artists wrote it in two ways. The other's is left alone.
        let all = [on(1, "A feat. C", "A", "Live"), on(2, "A", "", "Live"), on(3, "A", "a", "LIVE"), on(4, "B", "", "LIVE")];
        let plan = plan(&all);
        assert_eq!(plan.iter().map(|f| (f.tag, f.from.as_str(), f.to.as_str(), f.by.as_str())).collect::<Vec<_>>(), [(Tag::AlbumArtist, "a", "A", ""), (Tag::Album, "LIVE", "Live", "A")]);
        assert_eq!(edits(&all, &plan), [(3, [None, None, Some("Live".into()), Some("A".into()), None])]);
    }

    /// The artist of a song and that of its album are written in the same way afterwards.
    #[test]
    fn one_name_for_the_same_people() {
        let by = |id, artist: &str, of: &str| Track { album_artist: Some(of.into()), ..song(id, "x", artist, "") };
        let mut all: Vec<_> = (0..10).map(|i| by(i, "AC/DC", "")).chain((10..12).map(|i| by(i, "AC/DC", "AC/DC"))).chain((12..15).map(|i| by(i, "ACDC", "ACDC"))).collect();
        let plan = plan(&all);
        assert_eq!(plan.iter().map(|f| (f.tag, f.from.as_str(), f.to.as_str(), f.songs)).collect::<Vec<_>>(), [(Tag::Artist, "ACDC", "AC/DC", 3), (Tag::AlbumArtist, "ACDC", "AC/DC", 3)]);
        for (id, [_, artist, _, of, _]) in edits(&all, &plan) {
            let t = &mut all[id as usize];
            (t.artist, t.album_artist) = (artist.or(t.artist.clone()), of.or(t.album_artist.clone()));
        }
        assert!(super::plan(&all).is_empty());
    }

    /// A name with spaces that is a way to write another one as well: the other one wins.
    #[test]
    fn both_at_once() {
        let all = [song(1, "a", "Ákos", ""), song(2, "b", "Ákos", ""), song(3, "c", " akos ", "")];
        let plan = plan(&all);
        assert_eq!(plan.len(), 2);
        assert_eq!(edits(&all, &plan), [(3, [None, Some("Ákos".into()), None, None, None])]);
        assert_eq!(many(&all, &plan), 1);
    }
}
