//! How often the songs of this computer were heard, when last, and how many stars they were given: in a file of its
//! own. As long as the other Mixtape is used as well, what it has counted is added; its settings are only read.

use crate::library::Track;
use crate::{days, settings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Heard {
    path: PathBuf,
    #[serde(default)]
    plays: u32,
    /// Seconds since 1970; 0 is never.
    #[serde(default)]
    last: i64,
    #[serde(default)]
    stars: u8,
    /// So many of the plays were counted by the other Mixtape.
    #[serde(default)]
    theirs: u32,
}

pub struct Plays {
    file: PathBuf,
    all: HashMap<String, Heard>,
    is_new: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Other {
    local_plays: HashMap<PathBuf, OtherHeard>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct OtherHeard {
    count: u32,
    last: Option<String>,
}

/// To Windows big and small letters are the same.
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

impl Plays {
    pub fn load(data: &Path, other: &Path) -> Plays {
        let file = data.join("plays.json");
        let mut plays = Plays { file, all: HashMap::new(), is_new: false };
        match settings::read(&plays.file) {
            Ok(bytes) => match serde_json::from_slice::<Vec<Heard>>(&bytes) {
                Ok(all) => plays.all = all.into_iter().map(|h| (key(&h.path), h)).collect(),
                // Not ours to throw away: somebody may still save something of it.
                Err(_) => drop(std::fs::rename(&plays.file, plays.file.with_extension("damaged.json"))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // It is there, but can't be read now: it isn't to be written over with less. And what the other one has
            // counted would be counted twice.
            Err(_) => {
                plays.file.clear();
                return plays;
            }
        }
        let theirs: Other = std::fs::read(other).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or_default();
        for (path, theirs) in theirs.local_plays {
            if theirs.count > plays.all.get(&key(&path)).map_or(0, |h| h.theirs) {
                let h = plays.of(&path);
                h.plays = h.plays.saturating_add(theirs.count - h.theirs);
                h.theirs = theirs.count;
                h.last = h.last.max(theirs.last.as_deref().and_then(days::read).unwrap_or(0));
            }
        }
        plays
    }

    /// If there is something new.
    pub fn save(&mut self) {
        if self.is_new {
            let mut all: Vec<&Heard> = self.all.values().filter(|h| settings::is_plain(&h.path)).collect();
            all.sort_by(|a, b| a.path.cmp(&b.path));
            self.is_new = !serde_json::to_vec(&all).is_ok_and(|json| settings::write(&self.file, &json));
        }
    }

    fn of(&mut self, path: &Path) -> &mut Heard {
        self.is_new = true;
        self.all.entry(key(path)).or_insert_with(|| Heard { path: path.into(), ..Heard::default() })
    }

    pub fn heard(&mut self, path: &Path, when: i64) {
        let h = self.of(path);
        (h.plays, h.last) = (h.plays.saturating_add(1), when);
    }

    pub fn rate(&mut self, path: &Path, stars: u8) {
        self.of(path).stars = stars.min(5);
    }

    /// Write on the songs what is known of them. Those that this has changed.
    pub fn put_on(&self, songs: &mut [Arc<Track>]) -> Vec<Arc<Track>> {
        let mut changed = vec![];
        if self.all.is_empty() {
            return changed;
        }
        for song in songs {
            let Some(h) = self.all.get(&key(&song.path)) else { continue };
            if (song.plays, song.last, song.stars) != (h.plays, h.last, h.stars) {
                let new = Arc::make_mut(song);
                (new.plays, new.last, new.stars) = (h.plays, h.last, h.stars);
                changed.push(song.clone());
            }
        }
        changed
    }
}

/// Whether the present song has been listened to for so long that it counts.
#[derive(Default)]
pub struct Ear {
    song: Option<u64>,
    /// Seconds.
    heard: f64,
    /// Where it was when it was looked at last, if it was playing.
    at: Option<(std::time::Instant, f64)>,
    counted: bool,
}

impl Ear {
    /// `id` is another one for each time that a song begins. True once, when half of it or four minutes were heard;
    /// else in how many seconds that may be, if it goes on playing.
    pub fn listen(&mut self, now: std::time::Instant, id: Option<u64>, playing: bool, at: f64, long: f64) -> (bool, Option<f64>) {
        if self.song != id {
            *self = Ear { song: id, ..Ear::default() };
        } else if let Some((since, from)) = self.at {
            // Not what was jumped over, and not while the computer slept.
            self.heard += now.saturating_duration_since(since).as_secs_f64().min((at - from).max(0.0));
        }
        self.at = playing.then_some((now, at));
        if id.is_none() || self.counted || long <= 1.0 {
            return (false, None);
        }
        let left = (long / 2.0).min(240.0) - self.heard;
        self.counted = left <= 0.0;
        (self.counted, (playing && !self.counted).then_some(left))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn plays_and_stars_are_kept() {
        let data = std::env::temp_dir().join(format!("mixtape-plays-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let other = data.join("other.json");
        settings::write(&other, "\u{feff}{\"LocalPlays\":{\"D:\\\\Zene\\\\Ősz.mp3\":{\"Count\":3,\"Last\":\"2026-12-24T13:00:00+01:00\"},\"D:\\\\b.mp3\":{\"Count\":0}},\"PhoneKey\":\"x\"}".as_bytes());
        let mut plays = Plays::load(&data, &other);
        plays.save();
        let song = |path: &str| Arc::new(Track::at(path.into()));
        let mut songs = [song("d:/zene/ŐSZ.mp3"), song("D:\\b.mp3"), song("D:\\c.mp3")];
        let is = |songs: &[Arc<Track>]| songs.iter().map(|t| (t.plays, t.last, t.stars)).collect::<Vec<_>>();
        assert_eq!((plays.put_on(&mut songs).len(), is(&songs)), (1, vec![(3, 1_798_113_600, 0), (0, 0, 0), (0, 0, 0)]));
        assert!(plays.put_on(&mut songs).is_empty());
        plays.heard(&songs[2].path, 99);
        plays.rate(&songs[0].path, 9);
        assert_eq!((plays.put_on(&mut songs).len(), is(&songs)), (2, vec![(3, 1_798_113_600, 5), (0, 0, 0), (1, 99, 0)]));
        plays.save();
        // Nothing twice; and what the other one has counted since then is added.
        let mut again = [song("D:\\Zene\\Ősz.mp3"), song("D:\\c.mp3")];
        let same = Plays::load(&data, &other);
        same.put_on(&mut again);
        assert_eq!((same.is_new, is(&again)), (false, vec![(3, 1_798_113_600, 5), (1, 99, 0)]));
        settings::write(&other, br#"{"LocalPlays":{"D:\\c.mp3":{"Count":4,"Last":"1970-01-01T00:00:07Z"},"D:\\Zene\\\u0150sz.mp3":{"Count":5}}}"#);
        for _ in 0..2 {
            let mut plays = Plays::load(&data, &other);
            plays.save();
            plays.put_on(&mut again);
            assert_eq!(is(&again), [(5, 1_798_113_600, 5), (5, 99, 0)]);
        }
        std::fs::remove_file(&other).unwrap();
        // Another program holds the file for longer: it isn't written over with the little that is known then.
        let mut plays = Plays::load(&data, &other);
        plays.heard(Path::new("D:/x.mp3"), 5);
        plays.save();
        let before = std::fs::read(data.join("plays.json")).unwrap();
        #[cfg(windows)]
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::File::options().read(true), 0).open(data.join("plays.json")).unwrap();
        // There is no holding elsewhere, but one that may not be read is the same.
        #[cfg(not(windows))]
        let may = |n: u32| std::fs::set_permissions(data.join("plays.json"), std::os::unix::fs::PermissionsExt::from_mode(n)).unwrap();
        #[cfg(not(windows))]
        may(0);
        let mut plays = Plays::load(&data, &other);
        #[cfg(windows)]
        drop(held);
        #[cfg(not(windows))]
        may(0o600);
        assert!(plays.all.is_empty());
        plays.heard(Path::new("D:/y.mp3"), 6);
        plays.save();
        assert!(std::fs::read(data.join("plays.json")).unwrap() == before && std::fs::read_dir(&data).unwrap().count() == 1);
        std::fs::write(data.join("plays.json"), "[{").unwrap();
        assert!(Plays::load(&data, &other).all.is_empty() && data.join("plays.damaged.json").is_file());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn only_what_was_heard_counts() {
        let start = Instant::now();
        let at = |s: f64| start + Duration::from_secs_f64(s);
        let mut ear = Ear::default();
        assert_eq!(ear.listen(at(0.0), Some(1), true, 0.0, 200.0), (false, Some(100.0)));
        assert_eq!(ear.listen(at(60.0), Some(1), true, 60.0, 200.0), (false, Some(40.0)));
        // Far on, and back again; paused for an hour.
        assert_eq!(ear.listen(at(60.0), Some(1), true, 190.0, 200.0), (false, Some(40.0)));
        assert_eq!(ear.listen(at(61.0), Some(1), true, 10.0, 200.0), (false, Some(40.0)));
        assert_eq!(ear.listen(at(71.0), Some(1), false, 20.0, 200.0), (false, None));
        assert_eq!(ear.listen(at(3671.0), Some(1), true, 20.0, 200.0), (false, Some(30.0)));
        assert_eq!(ear.listen(at(3701.5), Some(1), true, 50.5, 200.0), (true, None));
        assert_eq!(ear.listen(at(3751.0), Some(1), true, 100.0, 200.0), (false, None));
        // The same song once more is another time. A long one counts after four minutes; what has no length never does.
        assert_eq!(ear.listen(at(3801.0), Some(2), true, 0.0, 4000.0), (false, Some(240.0)));
        assert_eq!(ear.listen(at(9000.0), Some(2), true, 5.0, 4000.0), (false, Some(235.0)));
        assert_eq!(ear.listen(at(9300.0), Some(2), true, 305.0, 4000.0), (true, None));
        assert_eq!(ear.listen(at(9301.0), Some(3), true, 0.0, 0.0), (false, None));
        assert_eq!(ear.listen(at(9302.0), None, false, 0.0, 100.0), (false, None));
    }
}
