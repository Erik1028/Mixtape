//! Files that may be on an iPod though its list doesn't name them: those that are being copied, until the list is
//! written, and those of deleted songs, once it is. This computer keeps a note of them. If the iPod is pulled out in
//! between, they are deleted the next time something is written to it.

use crate::settings;
use mixtape_core::put::{Placed, Writer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Two iPods may be written to at the same time, and there is one note for all.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub struct Left {
    file: PathBuf,
    whose: String,
    all: Vec<Placed>,
    /// So many of them are from an earlier time.
    old: usize,
}

type Note = BTreeMap<String, Vec<Placed>>;

fn read(file: &Path) -> Note {
    std::fs::read(file).ok().and_then(|f| serde_json::from_slice(&f).ok()).unwrap_or_default()
}

impl Left {
    /// What was left on this iPod is deleted now.
    pub fn clean(data: &Path, writer: &Writer) -> Left {
        let (file, whose) = (data.join("unfinished.json"), writer.identity());
        let before = read(&file).remove(&whose).unwrap_or_default();
        let any = !before.is_empty();
        let all = writer.clean(before);
        let left = Left { file, whose, old: all.len(), all };
        if any {
            left.write();
        }
        left
    }

    /// These may be left from now on.
    pub fn add(&mut self, more: impl IntoIterator<Item = Placed>) {
        self.all.extend(more);
        self.write();
    }

    /// Those that were added since are listed now, or gone.
    pub fn settle(&mut self) {
        if self.all.len() > self.old {
            self.all.truncate(self.old);
            self.write();
        }
    }

    fn write(&self) {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let mut note = read(&self.file);
        note.remove(&self.whose);
        if !self.all.is_empty() {
            note.insert(self.whose.clone(), self.all.clone());
        }
        if note.is_empty() {
            let _ = std::fs::remove_file(&self.file);
        } else {
            settings::write(&self.file, &serde_json::to_vec(&note).unwrap_or_default());
        }
    }
}
