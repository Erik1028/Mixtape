//! What is remembered from one start to the next, in a folder of its own. The first time, the music folder and the
//! volume come from the other Mixtape's settings, which are only ever read.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    /// 0 off, 1 all, 2 this song.
    pub repeat: u8,
    /// Column, and whether it runs backwards.
    pub sort: (u8, bool),
    /// Place and size of the window.
    pub window: Option<(i32, i32, u32, u32)>,
    pub maximized: bool,
    /// The song it was at, and the second.
    pub last: Option<(PathBuf, f64)>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { folders: vec![], volume: 0.5, muted: false, shuffle: false, repeat: 0, sort: (1, false), window: None, maximized: false, last: None }
    }
}

/// The few things that are taken from the other Mixtape.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Other {
    local_music_folders: Vec<PathBuf>,
    volume: Option<f32>,
    shuffle: bool,
}

/// Where Windows keeps programs' settings; on Linux what is usual there.
pub fn base() -> PathBuf {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    var("APPDATA").or_else(|| var("XDG_CONFIG_HOME")).or_else(|| var("HOME").map(|h| h.join(".config"))).unwrap_or_default()
}

impl Settings {
    pub fn load(folder: &Path, other: &Path) -> Settings {
        if let Ok(bytes) = std::fs::read(folder.join("settings.json")) {
            return serde_json::from_slice(&bytes).unwrap_or_default();
        }
        let other: Other = std::fs::read(other).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or_default();
        Settings { folders: other.local_music_folders, volume: other.volume.unwrap_or(0.5).clamp(0.0, 1.0), shuffle: other.shuffle, ..Settings::default() }
    }

    pub fn save(&self, folder: &Path) {
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            write(&folder.join("settings.json"), &json);
        }
    }
}

/// Replace a file in one step, so that there is always a whole one.
pub fn write(file: &Path, bytes: &[u8]) {
    let new = file.with_extension("new");
    let _ = file.parent().map(std::fs::create_dir_all);
    if std::fs::write(&new, bytes).is_ok() {
        let _ = std::fs::rename(&new, file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_start_takes_over_and_later_ones_remember() {
        let folder = std::env::temp_dir().join(format!("mixtape-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let other = folder.join("other.json");
        assert_eq!(Settings::load(&folder, &other), Settings::default());
        write(&other, br#"{"LocalMusicFolders":["E:\\Music"],"Volume":0.31,"Shuffle":true,"PhoneKey":"x","Sort":{"a":[1]}}"#);
        let mut s = Settings::load(&folder, &other);
        assert_eq!((s.folders.len(), s.volume, s.shuffle, s.repeat), (1, 0.31, true, 0));
        s.last = Some(("a.flac".into(), 12.5));
        s.volume = 0.7;
        s.save(&folder);
        assert_eq!(Settings::load(&folder, &other), s);
        std::fs::write(folder.join("settings.json"), "{ damaged").unwrap();
        assert_eq!(Settings::load(&folder, &other), Settings::default());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
