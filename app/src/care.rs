//! What an iPod's own page can do besides writing to its list, see [`crate::change`] for that: looking for what is
//! wrong, its notes, and a report of what it is. All of it takes a while, so it isn't done while the window waits.

use crate::doctor::{self, Found};
use crate::ipod;
use crate::notes::{self, Note};
use crate::tidy::{self, Fix};
use crate::words::{say, t};
use mixtape_core::device::{Device, System};
use mixtape_core::put;
use mixtape_core::read::{Library, Track};
use std::fmt::Write;
use std::path::Path;
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub enum Care {
    Check,
    Tidy,
    Notes,
    /// A note, as it was if it isn't new, and its name and text now.
    Note(Option<Note>, String, String),
    NoteOut(Note),
    /// Ask it what it is.
    Ask,
}

pub enum Seen {
    /// It is known now what the iPod is.
    Known,
    Found(Found),
    /// And the songs that it is about.
    Tidy(Vec<Fix>, Vec<Track>),
    Notes(Vec<Note>),
}

fn library(device: &Device) -> Result<Library, String> {
    let bytes = std::fs::read(device.database()).map_err(|e| say!("The iPod's song list can't be read: {}", e))?;
    let library = Library::read(&bytes).map_err(|e| e.to_string())?;
    // Songs that couldn't be read would seem not to be listed.
    if library.warnings.is_empty() { Ok(library) } else { Err(t("Part of this iPod's song list is damaged, so this can't be told").into()) }
}

/// Do it, and say what is there now.
pub fn care(root: &Path, what: Care) -> Result<Seen, String> {
    let device = || Device::find(root, ipod::space(root).map_or(0, |s| s.1)).ok_or(t("The iPod isn't there any more").to_string());
    // Whoever looks at the notes while one is still being written has to see it.
    static NOTES: Mutex<()> = Mutex::new(());
    let _one_by_one = matches!(what, Care::Notes | Care::Note(..) | Care::NoteOut(_)).then(|| NOTES.lock().unwrap_or_else(|e| e.into_inner()));
    match what {
        Care::Check => {
            let device = device()?;
            return doctor::examine(&device, &library(&device)?, true).map(Seen::Found);
        }
        Care::Tidy => {
            let tracks = library(&device()?)?.tracks;
            return Ok(Seen::Tidy(tidy::plan(&tracks), tracks));
        }
        Care::Ask => return ipod::introduce(root).map(|()| Seen::Known),
        Care::Notes => {}
        Care::Note(was, name, text) => notes::write(root, was.as_ref(), &name, &text).map_err(|e| say!("The note can't be written: {}", e))?,
        Care::NoteOut(note) => notes::delete(root, &note).map_err(|e| say!("The note can't be deleted: {}", e))?,
    }
    notes::all(root).map(Seen::Notes).map_err(|e| say!("The iPod's notes can't be read: {}", e))
}

/// All that helps to see why an iPod isn't understood.
pub fn report(root: &Path) -> String {
    let mut all = format!("Mixtape {} in Rust: report of an iPod\r\nIt says the iPod's serial number, but nothing of its songs.\r\n\r\n", env!("CARGO_PKG_VERSION"));
    let mut line = |name: &str, value: String| {
        let _ = write!(all, "{name}: {}\r\n", if value.is_empty() { "–" } else { &value });
    };
    let space = ipod::space(root);
    line("Drive", root.display().to_string());
    line("Bytes free and in all", space.map(|(free, all)| format!("{free} of {all}")).unwrap_or_default());
    let Some(device) = Device::find(root, space.map_or(0, |s| s.1)) else {
        line("iPod", "none is found there".into());
        return all;
    };
    let system = System::find(root);
    line("Model", device.model.unwrap_or_default().into());
    line("Generation", format!("{:?}, by {}", device.generation, device.known_by.unwrap_or("nothing")));
    line("Model number", device.model_number.clone().unwrap_or_default());
    line("Serial number", device.serial.clone().unwrap_or_default());
    line("FireWire GUID", device.guid.clone().unwrap_or_default());
    line("System", system.name().unwrap_or("Apple's".into()));
    line("Signature", format!("{:?}, ours would be the same: {:?}", device.scheme, device.signature_matches));
    line("Why it isn't written to", put::refusal(&device, &system).unwrap_or_default());
    match std::fs::read(device.database()) {
        Err(e) => line("Song list", e.to_string()),
        Ok(bytes) => {
            line("Song list", format!("{} bytes", bytes.len()));
            line("It begins with", bytes[..bytes.len().min(0x100)].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
            match Library::read(&bytes) {
                Err(e) => line("It can't be read", e.to_string()),
                Ok(l) => {
                    line("Version, header", format!("{:#x}, {}", l.version, l.header_len));
                    line("Songs, playlists", format!("{}, {}", l.tracks.len(), l.playlists.len()));
                    line("Trouble with it", l.warnings.join(" "));
                }
            }
        }
    }
    for (name, folder) in [("Files beside it", "iTunes"), ("Files of the device", "Device"), ("Files of the pictures", "Artwork")] {
        let files = std::fs::read_dir(root.join("iPod_Control").join(folder)).into_iter().flatten().flatten();
        let mut files: Vec<_> = files.map(|f| format!("{} ({})", f.file_name().to_string_lossy(), f.metadata().map_or(0, |m| m.len()))).collect();
        files.sort();
        line(name, files.join(", "));
    }
    for name in ["SysInfo", "SysInfoExtended"] {
        let text = std::fs::read(root.join("iPod_Control/Device").join(name)).map(|f| notes::read(&f[..f.len().min(1 << 16)])).unwrap_or_default();
        let _ = write!(all, "\r\n---- {name} ----\r\n{}\r\n", text.trim_matches(['\0', '\n', ' ']).replace('\n', "\r\n"));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_says_what_it_is() {
        let root = crate::doctor::tests::made("report", &crate::doctor::tests::SONGS);
        let all = report(&root);
        assert!(["\r\nModel: iPod", "Songs, playlists: ", "\r\nSerial number: ", "iTunesDB (", "---- SysInfo ----\r\n"].iter().all(|s| all.contains(s)), "{all}");
        assert!(matches!(care(&root, Care::Check), Ok(Seen::Found(f)) if f.songs > 0) && matches!(care(&root, Care::Tidy), Ok(Seen::Tidy(..))));
        let Ok(Seen::Notes(all)) = care(&root, Care::Note(None, "a".into(), "b".into())) else { panic!() };
        assert!(matches!(care(&root, Care::NoteOut(all[0].clone())), Ok(Seen::Notes(n)) if n.is_empty()));
        std::fs::remove_dir_all(&root).unwrap();
        assert!(report(&root).contains("none is found") && care(&root, Care::Notes).is_err() && care(&root, Care::Check).is_err());
    }
}
