//! The covers of songs while an iPod's list is changed. First their pixels, then the list of pictures, then that of the
//! songs, which names them; the pictures of songs that are gone go last. So whatever happens in between, no song shows
//! the cover of another one. Covers are never a reason not to write the songs: then those stay without.

use crate::artwork::Picture;
use crate::device::Device;
use crate::edit::{Cover, Database, HasCover};
use crate::pictures::{Of, Pictures, Size, Whose, sizes};
use crate::read::Track;
use crate::{Error, Result};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Covers {
    /// None until they are asked for; and once more if this iPod shows none, or something is wrong with them.
    pictures: Option<Pictures>,
    was_opened: bool,
    /// Which songs have a new one, and what they had before.
    given: Vec<(u32, HasCover)>,
    /// The lasting numbers of these songs. What they had before goes.
    anew: HashSet<u64>,
    /// Some of what is there may not be needed any more.
    pub is_untidy: bool,
    /// Why there are none.
    pub trouble: Option<String>,
}

impl Covers {
    pub fn open(&mut self, device: &Device) -> Option<&mut Pictures> {
        if !self.was_opened {
            self.was_opened = true;
            if !sizes(Of::Songs, device.generation).is_empty() {
                match Pictures::open(&device.root, Of::Songs, device.generation) {
                    Ok(pictures) => self.pictures = Some(pictures),
                    Err(why) => self.trouble = Some(why.to_string()),
                }
            }
        }
        self.pictures.as_mut()
    }

    pub fn sizes(&mut self, device: &Device) -> Vec<Size> {
        self.open(device).map_or(vec![], |p| p.sizes().to_vec())
    }

    /// True if the song has it now.
    pub fn give(&mut self, device: &Device, database: &mut Database, id: u32, ready: &[Picture]) -> Result<bool> {
        // Older iPods find it by the song's lasting number.
        let Some((dbid, was)) = database.has_cover(id).filter(|(dbid, _)| *dbid != 0) else { return Ok(false) };
        let Some(pictures) = self.open(device) else { return Ok(false) };
        let all = ready.iter().map(|p| p.rgb.len() as u64).sum();
        let (image_id, size) = pictures.add(ready, Whose::Song(dbid), all)?;
        database.set_cover(id, Cover { image_id, size });
        self.given.push((id, was));
        self.anew.insert(dbid);
        self.is_untidy = true;
        Ok(true)
    }

    /// The new ones are listed, before the songs are. If that can't be, the songs are as they were.
    pub fn save(&mut self, database: &mut Database) {
        if self.given.is_empty() {
            return;
        }
        if let Some(Err(why)) = self.pictures.as_mut().map(Pictures::save) {
            // Nobody knows which list of pictures is there now, if that couldn't be put back: it isn't touched any more.
            if let Some(pictures) = self.pictures.take() && matches!(why, Error::NotRestored(_)) {
                std::mem::forget(pictures);
            }
            for (id, was) in self.given.drain(..).rev() {
                database.put_back_cover(id, was);
            }
            self.trouble = Some(why.to_string());
        }
    }

    /// The songs couldn't be listed.
    pub fn undo(&mut self) {
        if let Some(pictures) = &mut self.pictures {
            pictures.undo();
        }
    }

    /// The songs are listed, and these are all there are: what none of them shows goes.
    pub fn tidy(&mut self, device: &Device, songs: &[Track]) {
        let (all, shown): (HashSet<u64>, HashSet<u32>) = songs.iter().map(|t| (t.dbid, t.image_id)).unzip();
        let anew = std::mem::take(&mut self.anew);
        if let Some(pictures) = self.open(device) {
            pictures.keep(|picture, song| shown.contains(&picture) || all.contains(&song) && !anew.contains(&song));
            // If that can't be done, they only take up room.
            let _ = pictures.tidy();
        }
    }
}

#[cfg(test)]
mod tests;
