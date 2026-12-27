//! The playlists of this computer, in a file of their own. The first time they come from the other Mixtape, whose
//! settings are only read.

use crate::change::{self, Change, ListName};
use crate::ipod::List;
use crate::library::Track;
use crate::settings;
use crate::words::t;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Saved {
    id: u64,
    name: String,
    songs: Vec<PathBuf>,
}

pub struct Lists {
    file: PathBuf,
    all: Vec<Saved>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Other {
    local_playlists: Vec<OtherList>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct OtherList {
    name: String,
    paths: Vec<PathBuf>,
}

impl Lists {
    pub fn load(data: &Path, other: &Path) -> Lists {
        let file = data.join("playlists.json");
        let mut lists = Lists { file, all: vec![] };
        match settings::read(&lists.file) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(all) => lists.all = all,
                // Not ours to throw away: somebody may still save something of it.
                Err(_) => drop(std::fs::rename(&lists.file, lists.file.with_extension("damaged.json"))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let theirs: Other = std::fs::read(other).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or_default();
                for list in theirs.local_playlists.into_iter().filter(|l| !l.name.trim().is_empty()) {
                    lists.all.push(Saved { id: lists.free_id(), name: list.name.trim().into(), songs: list.paths });
                }
                if !lists.all.is_empty() {
                    lists.save();
                }
            }
            // It is there, but can't be read now: it isn't to be written over with less.
            Err(_) => lists.file.clear(),
        }
        lists
    }

    fn save(&self) -> bool {
        let plain = |l: &Saved| Saved { songs: l.songs.iter().filter(|s| settings::is_plain(s)).cloned().collect(), ..l.clone() };
        serde_json::to_vec_pretty(&self.all.iter().map(plain).collect::<Vec<_>>()).is_ok_and(|json| settings::write(&self.file, &json))
    }

    fn free_id(&self) -> u64 {
        self.all.iter().map(|l| l.id).max().unwrap_or(0) + 1
    }

    /// With those of their songs that are in the library; the others are kept, for when they are back.
    pub fn show(&self, library: &[Arc<Track>]) -> Vec<List> {
        let by_path: HashMap<&Path, &Arc<Track>> = if self.all.is_empty() { HashMap::new() } else { library.iter().map(|t| (t.path.as_path(), t)).collect() };
        let list = |l: &Saved| {
            let songs: Vec<_> = l.songs.iter().filter_map(|p| by_path.get(p.as_path()).map(|t| Arc::clone(t))).collect();
            List { pid: l.id, name: l.name.clone(), lost: l.songs.len() - songs.len(), songs, fixed: false }
        };
        self.all.iter().map(list).collect()
    }

    /// What was done, or why it wasn't.
    pub fn apply(&mut self, change: &Change) -> Result<String, String> {
        let before = self.all.clone();
        let done = self.does(change)?;
        if self.all != before && !self.save() {
            self.all = before;
            return Err(t("The playlists can't be saved on this computer").into());
        }
        Ok(done)
    }

    fn does(&mut self, change: &Change) -> Result<String, String> {
        let id = self.free_id();
        let all = &mut self.all;
        let place = |all: &[Saved], (id, name): &ListName| all.iter().position(|l| l.id == *id).ok_or_else(|| change::gone(name));
        let new = |known: &[PathBuf], songs: &[Arc<Track>]| {
            let mut known: HashSet<PathBuf> = known.iter().cloned().collect();
            songs.iter().map(|t| t.path.clone()).filter(|p| known.insert(p.clone())).collect::<Vec<_>>()
        };
        Ok(match change {
            Change::NewList(name, songs) => {
                let songs = new(&[], songs);
                let done = change::made(name, songs.len());
                all.push(Saved { id, name: name.clone(), songs });
                done
            }
            Change::Add(to, songs) => {
                let i = place(all, to)?;
                let new = new(&all[i].songs, songs);
                let done = change::added(songs, new.len(), &to.1);
                all[i].songs.extend(new);
                done
            }
            Change::Remove(from, songs) => {
                let i = place(all, from)?;
                let gone = change::places(&all[i].songs, songs, |t| Some(t.path.clone()));
                if gone.is_empty() {
                    return Err(change::not_in(songs, &from.1));
                }
                all[i].songs = change::without(&all[i].songs, &gone);
                change::removed(songs, gone.len(), &from.1)
            }
            Change::Order(which, songs, before) => {
                let i = place(all, which)?;
                all[i].songs = change::ordered(&all[i].songs, songs, before, |t| Some(t.path.clone())).ok_or_else(|| change::not_there(&all[i].songs, songs, &which.1, |t| Some(t.path.clone())))?;
                change::reordered(&which.1)
            }
            Change::Rename(from, name) => {
                let i = place(all, from)?;
                all[i].name = name.clone();
                change::renamed(&from.1, name)
            }
            Change::Delete(which) => {
                let i = place(all, which)?;
                all.remove(i);
                change::deleted(&which.1)
            }
            Change::Smart(_) | Change::Refresh(_) => return Err(t("Smart playlists are for iPods").into()),
            Change::Cure(_) | Change::Tidy(_) | Change::DeletePhotos(_) | Change::Restore { .. } => return Err(t("This is for iPods").into()),
            Change::Edit(..) | Change::DeleteSongs(_) => return Err(t("Songs on this computer can't be changed here yet").into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_taken_over_changed_and_kept() {
        let folder = std::env::temp_dir().join(format!("mixtape-lists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (file, other) = (folder.join("playlists.json"), folder.join("other.json"));
        let song = |t: &str| Arc::new(Track::named(t, "A", "B"));
        let all: Vec<_> = ["1", "2", "3", "4"].map(song).to_vec();
        let path = |i: usize| all[i].path.to_string_lossy().replace('\\', "/");
        settings::write(&other, format!("\u{feff}{{\"PhoneKey\":\"x\",\"LocalPlaylists\":[{{\"Id\":\"q\",\"Name\":\" Autóba \",\"Paths\":[\"{}\",\"C:/gone.mp3\",\"{}\"]}},{{\"Name\":\"\"}}]}}", path(1), path(0)).as_bytes());
        let mut lists = Lists::load(&folder, &other);
        let titles = |l: &Lists, i: usize| l.show(&all)[i].songs.iter().map(|t| t.title.clone()).collect::<String>();
        let shown = lists.show(&all);
        assert_eq!((shown.len(), shown[0].name.as_str(), titles(&lists, 0).as_str(), shown[0].lost), (1, "Autóba", "21", 1));
        assert!(file.is_file());
        std::fs::remove_file(&other).unwrap(); // taken over once, and for good

        let first = (shown[0].pid, "Autóba".to_string());
        assert_eq!(lists.apply(&Change::Add(first.clone(), all[..3].to_vec())).unwrap(), "1 song was added to “Autóba”");
        assert_eq!(lists.apply(&Change::NewList("Új".into(), vec![all[3].clone(), all[3].clone()])).unwrap(), "“Új” was made, with 1 song");
        assert_eq!((titles(&lists, 0).as_str(), titles(&lists, 1).as_str()), ("213", "4"));
        // Another order; the file that isn't there now stays in the list.
        for (moved, before, now) in [(2, Some(0), "231"), (1, None, "312"), (0, Some(2), "132"), (1, Some(0), "213")] {
            assert_eq!(lists.apply(&Change::Order(first.clone(), vec![(all[moved].clone(), 0)], before.into_iter().map(|i: usize| (all[i].clone(), 0)).collect())).unwrap(), "“Autóba” is in its new order");
            assert_eq!((titles(&lists, 0).as_str(), lists.show(&all)[0].lost), (now, 1));
        }
        assert!(lists.apply(&Change::Order(first.clone(), vec![(all[3].clone(), 0)], vec![])).is_err());
        lists.apply(&Change::Remove(first.clone(), vec![(all[1].clone(), 0)])).unwrap();
        assert!(lists.apply(&Change::Remove(first.clone(), vec![(all[1].clone(), 0)])).is_err() && lists.apply(&Change::Edit(all.clone(), Default::default())).is_err());
        lists.apply(&Change::Rename(first.clone(), "Haza".into())).unwrap();
        // The same after the next start, those that are lost as well.
        let mut again = Lists::load(&folder, &other);
        let shown = again.show(&all);
        assert_eq!((again.all == lists.all, shown[0].name.as_str(), shown[0].lost, titles(&again, 0).as_str()), (true, "Haza", 1, "13"));
        let second = (shown[1].pid, shown[1].name.clone());
        again.apply(&Change::Delete(first.clone())).unwrap();
        assert!(again.apply(&Change::Delete(first)).unwrap_err().contains("any more"));
        // Never the number of another one that is there.
        again.apply(&Change::NewList("X".into(), vec![])).unwrap();
        assert!(again.show(&all)[1].pid != second.0 && again.show(&all).len() == 2);

        // It can't be written: all stays as it was. A damaged file is put aside.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(file.join("x")).unwrap();
        assert!(again.apply(&Change::Delete(second)).is_err() && again.all.len() == 2);
        std::fs::remove_dir_all(&file).unwrap();
        std::fs::write(&file, "[{").unwrap();
        assert!(Lists::load(&folder, &other).all.is_empty() && std::fs::read(folder.join("playlists.damaged.json")).unwrap() == b"[{");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
