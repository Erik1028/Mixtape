//! Tags that differ only by accident: spaces too many, and one artist or album written in several ways. It only says
//! what could be put right; see [`crate::change`] for the rest. The songs' files keep their tags as they are.

use crate::library::fold;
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
        ["Title", "Artist", "Album", "Album artist", "Genre"][self as usize]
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
}

/// No space at either end, and one where there are several.
fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What two ways to write a name have in common.
fn key(s: &str) -> String {
    clean(&fold(s).chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>())
}

/// Those that concern the most songs come first.
pub fn plan(tracks: &[Track]) -> Vec<Fix> {
    let songs = || tracks.iter().filter(|t| !t.is_video());
    let mut all = vec![];
    for tag in Tag::ALL {
        let mut dirty: BTreeMap<&str, usize> = BTreeMap::new();
        songs().map(|t| tag.of(t)).filter(|s| !clean(s).is_empty() && clean(s) != **s).for_each(|s| *dirty.entry(s).or_default() += 1);
        all.extend(dirty.into_iter().map(|(from, songs)| Fix { tag, from: from.into(), to: clean(from), songs, spaces: true }));
        // Titles and genres that are nearly the same may well be meant so.
        if matches!(tag, Tag::Title | Tag::Genre) {
            continue;
        }
        let mut ways: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        for name in songs().map(|t| clean(tag.of(t))) {
            let key = key(&name);
            if !key.is_empty() {
                *ways.entry(key).or_default().entry(name).or_default() += 1;
            }
        }
        for ways in ways.into_values().filter(|w| w.len() > 1) {
            // Most songs decide; else the one that is written out, as "Ákos" is and "akos" isn't.
            let full = |s: &str| s.chars().filter(|c| c.is_uppercase() || !c.is_ascii()).count();
            let best = ways.iter().max_by(|a, b| (a.1, full(a.0)).cmp(&(b.1, full(b.0))).then(b.0.cmp(a.0))).map(|b| b.0.clone()).unwrap_or_default();
            all.extend(ways.into_iter().filter(|w| w.0 != best).map(|(from, songs)| Fix { tag, from, to: best.clone(), songs, spaces: false }));
        }
    }
    all.sort_by(|a, b| b.songs.cmp(&a.songs).then_with(|| fold(&a.from).cmp(&fold(&b.from))));
    all
}

/// How many songs are changed by these; one that is meant by two of them counts once.
pub fn many(tracks: &[Track], fixes: &[Fix]) -> usize {
    edits(tracks, fixes).len()
}

/// What each song is to say. A name that has spaces too many may be one to be written in another way, too.
pub fn edits(tracks: &[Track], fixes: &[Fix]) -> Vec<(u32, [Option<String>; 5])> {
    let of: HashMap<(Tag, bool, &str), &str> = fixes.iter().map(|f| ((f.tag, f.spaces, f.from.as_str()), f.to.as_str())).collect();
    let song = |t: &Track| {
        let new = Tag::ALL.map(|tag| {
            let (was, plain) = (tag.of(t), clean(tag.of(t)));
            let to = of.get(&(tag, false, plain.as_str())).or_else(|| of.get(&(tag, true, was)));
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
