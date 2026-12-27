//! What is remembered from one start to the next, in a folder of its own. The first time, the music folder and the
//! volume come from the other Mixtape's settings, which are only ever read.

use crate::phone::Link;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The file is there but couldn't be read, so it isn't written this time.
    #[serde(skip)]
    pub is_held: bool,
    pub folders: Vec<PathBuf>,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    /// 0 off, 1 all, 2 this song.
    pub repeat: u8,
    /// Column, and whether it runs backwards.
    pub sort: (u8, bool),
    /// Place of the window in pixels, and its size without the screen's scale.
    pub window: Option<(i32, i32, u32, u32)>,
    pub maximized: bool,
    /// The song it was at, and the second.
    pub last: Option<(PathBuf, f64)>,
    /// None until it is taken over from the other Mixtape.
    pub sound: Option<Sound>,
    /// The queue stands at the right.
    pub side: bool,
    /// Low rows without covers. None until it is taken over from the other Mixtape.
    pub compact: Option<bool>,
    /// Albums and artists are cards with covers.
    pub cards: bool,
    /// Cover Flow shows songs, albums or artists: 0 to 2.
    pub flow: u8,
    /// How much is left of the playing song, not how long it is.
    pub left: bool,
    /// The program that converts songs, if it had to be chosen.
    pub ffmpeg: Option<PathBuf>,
    /// Videos are made 640 by 480 for the iPod, not 320 by 240. None until it is taken over from the other Mixtape.
    pub sharp: Option<bool>,
    /// Songs that go to an iPod bring their words along.
    pub words: Option<bool>,
    /// The same of the small window, but only its width.
    pub mini: Option<(i32, i32, u32)>,
    /// Lyrics may be looked for on the internet.
    pub online: Option<bool>,
    /// Covers that are missing may be, too. None until it is taken over from the other Mixtape.
    pub covers: Option<bool>,
    pub discord: Option<OnDiscord>,
    /// Which drawn picture a playlist has, by [`crate::ui::picture_key`].
    pub pictures: Option<BTreeMap<String, u32>>,
    /// None until it is taken over from the other Mixtape.
    pub phone: Option<OnPhone>,
    /// "hu" or "en"; as Windows if nobody chose one.
    pub language: Option<String>,
    /// "modern", "classic" or "cyber". None until it is taken over from the other Mixtape.
    pub look: Option<String>,
    /// Pictures in 256 colors, in the look of Windows 95.
    pub coarse: bool,
    /// The colors by their names, an accent of one's own as "#2A82F6". None until they are taken over, too.
    pub background: Option<String>,
    pub accent: Option<String>,
    /// Songs whose words come later than they say, by so many milliseconds.
    pub shifts: BTreeMap<String, i32>,
}

/// Whether Discord shows what plays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnDiscord {
    pub on: bool,
    /// The number of the application there whose name is shown.
    pub id: String,
    /// The song's cover, too: that is looked for on the internet.
    pub cover: bool,
}

/// Whether Mixtape for iPhone may copy songs from here, and what it proves itself with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnPhone {
    pub on: bool,
    pub link: Link,
}

/// What is done to the sound.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub eq: bool,
    pub bands: [f32; 10],
    /// Songs fade into each other, and for how many seconds.
    pub fade: bool,
    pub fade_seconds: f32,
    /// All songs equally loud.
    pub even: bool,
    /// Both channels the same.
    pub mono: bool,
}

impl Default for Sound {
    fn default() -> Sound {
        Sound { eq: false, bands: [0.0; 10], fade: false, fade_seconds: 6.0, even: false, mono: false }
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { is_held: false, folders: vec![], volume: 0.5, muted: false, shuffle: false, repeat: 0, sort: (1, false), window: None, maximized: false, last: None, sound: None, side: false, compact: None, cards: true, flow: 1, left: false, ffmpeg: None, sharp: None, words: None, mini: None, online: None, covers: None, discord: None, phone: None, pictures: None, language: None, look: None, coarse: true, background: None, accent: None, shifts: BTreeMap::new() }
    }
}

/// The few things that are taken from the other Mixtape.
/// A playlist of this computer that is known by its name for now.
pub const BY_NAME: &str = "here:=";

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Other {
    local_music_folders: Vec<PathBuf>,
    volume: Option<f32>,
    shuffle: bool,
    eq_enabled: bool,
    eq_gains: Vec<f32>,
    crossfade_enabled: bool,
    crossfade_seconds: Option<f32>,
    normalize_volume: bool,
    mono_output: bool,
    online_lyrics: Option<bool>,
    lyric_sync: BTreeMap<String, i32>,
    compact: bool,
    ffmpeg_path: Option<PathBuf>,
    video_quality: String,
    lyrics_to_ipod: Option<bool>,
    theme_variant: Option<String>,
    language: String,
    accent: Option<String>,
    online_covers: Option<bool>,
    discord_rich_presence: bool,
    discord_app_id: String,
    discord_cover_art: bool,
    phone_access: bool,
    phone_key: String,
    phone_code: String,
    classic_skin: bool,
    cyber_skin: bool,
    covers: BTreeMap<String, i64>,
    local_playlists: Vec<OtherList>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct OtherList {
    id: Option<String>,
    name: String,
}

impl Other {
    fn load(file: &Path) -> Other {
        std::fs::read(file).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or_default()
    }

    /// Those of this computer's lists by their names: what numbers they have here isn't known yet. Several can have the
    /// same name, so it is said as well how many with that name are before it.
    fn pictures(&self) -> BTreeMap<String, u32> {
        let named = |id: &str| {
            let i = self.local_playlists.iter().position(|l| l.id.as_deref() == Some(id))?;
            let name = self.local_playlists[i].name.trim();
            Some(format!("{BY_NAME}{}:{name}", self.local_playlists[..i].iter().filter(|l| l.name.trim() == name).count()))
        };
        let key = |k: &str| if k.starts_with("pl:") { Some(k.into()) } else { named(k.strip_prefix("lpl:")?) };
        self.covers.iter().filter_map(|(k, id)| Some((key(k)?, u32::try_from(*id).ok()?))).collect()
    }

    /// Without another Mixtape there is a blue one, as this one was at first.
    fn colors(&mut self) -> [Option<String>; 2] {
        [self.theme_variant.take().or(Some("Midnight".into())), self.accent.take().or(Some("Blue".into()))]
    }

    fn sharp(&self) -> Option<bool> {
        Some(self.video_quality.eq_ignore_ascii_case("High"))
    }

    fn language(&self) -> Option<String> {
        ["hu", "en"].contains(&self.language.as_str()).then(|| self.language.clone())
    }

    fn look(&self) -> Option<String> {
        Some(if self.cyber_skin { "cyber" } else if self.classic_skin { "classic" } else { "modern" }.into())
    }

    fn discord(&self) -> OnDiscord {
        OnDiscord { on: self.discord_rich_presence, id: self.discord_app_id.trim().into(), cover: self.discord_cover_art }
    }

    /// The same key: a phone that was paired with the other Mixtape needn't be again.
    fn phone(&self) -> OnPhone {
        OnPhone { on: self.phone_access, link: Link { key: self.phone_key.clone(), code: self.phone_code.clone() } }
    }

    fn sound(&self) -> Sound {
        let mut bands = [0.0; 10];
        bands.iter_mut().zip(&self.eq_gains).for_each(|(to, db)| *to = db.clamp(-12.0, 12.0));
        let fade_seconds = self.crossfade_seconds.unwrap_or(6.0).clamp(1.0, 12.0);
        Sound { eq: self.eq_enabled, bands, fade: self.crossfade_enabled, fade_seconds, even: self.normalize_volume, mono: self.mono_output }
    }
}

/// Where Windows keeps programs' settings; on Linux what is usual there.
pub fn base() -> PathBuf {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    var("APPDATA").or_else(|| var("XDG_CONFIG_HOME")).or_else(|| var("HOME").map(|h| h.join(".config"))).unwrap_or_default()
}

impl Settings {
    pub fn load(folder: &Path, other: &Path) -> Settings {
        let file = folder.join("settings.json");
        let found = read(&file);
        // It is there, but can't be read now: it isn't to be written over with less.
        let is_held = found.as_ref().is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
        let known = found.ok().and_then(|bytes| {
            let known = serde_json::from_slice::<Settings>(&bytes);
            if known.is_err() {
                // Not ours to throw away: somebody may still save something of it.
                let _ = std::fs::rename(&file, file.with_extension("damaged.json"));
            }
            known.ok()
        });
        if let Some(mut settings) = known {
            // Settings from before there was any of this.
            settings.sound.get_or_insert_with(|| Other::load(other).sound());
            if settings.online.is_none() {
                let other = Other::load(other);
                (settings.online, settings.shifts) = (Some(other.online_lyrics.unwrap_or(true)), other.lyric_sync);
            }
            if settings.compact.is_none() {
                let other = Other::load(other);
                (settings.compact, settings.ffmpeg) = (Some(other.compact), other.ffmpeg_path.filter(|f| f.is_file()));
            }
            if settings.sharp.is_none() {
                settings.sharp = Other::load(other).sharp();
            }
            if settings.words.is_none() {
                settings.words = Some(Other::load(other).lyrics_to_ipod.unwrap_or(true));
            }
            if settings.background.is_none() {
                [settings.background, settings.accent] = Other::load(other).colors();
            }
            if settings.language.is_none() {
                settings.language = Other::load(other).language();
            }
            if settings.look.is_none() {
                settings.look = Other::load(other).look();
            }
            if settings.discord.is_none() {
                let other = Other::load(other);
                (settings.covers, settings.discord) = (Some(other.online_covers.unwrap_or(true)), Some(other.discord()));
            }
            if settings.phone.is_none() {
                settings.phone = Some(Other::load(other).phone());
            }
            if settings.pictures.is_none() {
                settings.pictures = Some(Other::load(other).pictures());
            }
            return settings;
        }
        let mut other = Other::load(other);
        let (sound, covers, discord) = (Some(other.sound()), Some(other.online_covers.unwrap_or(true)), Some(other.discord()));
        let ([background, accent], language, look) = (other.colors(), other.language(), other.look());
        Settings { phone: Some(other.phone()), pictures: Some(other.pictures()), sound, language, look, covers, discord, background, accent, is_held, sharp: other.sharp(), words: Some(other.lyrics_to_ipod.unwrap_or(true)), compact: Some(other.compact), ffmpeg: other.ffmpeg_path.filter(|f| f.is_file()), online: Some(other.online_lyrics.unwrap_or(true)), shifts: other.lyric_sync, folders: other.local_music_folders, volume: other.volume.unwrap_or(0.5).clamp(0.0, 1.0), shuffle: other.shuffle, ..Settings::default() }
    }

    pub fn save(&self, folder: &Path) {
        if self.is_held {
            return;
        }
        let mut plain = self.clone();
        plain.folders.retain(|f| is_plain(f));
        plain.last = plain.last.filter(|(song, _)| is_plain(song));
        if let Ok(json) = serde_json::to_vec_pretty(&plain) {
            write(&folder.join("settings.json"), &json);
        }
    }
}

/// Can it be written in a file of ours? On Linux a name may be of bytes that are no letters. One such song must not keep
/// all the others from being remembered.
pub fn is_plain(path: &Path) -> bool {
    path.to_str().is_some()
}

/// A file of ours, which another program may hold for a moment.
pub fn read(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut wait = 20;
    loop {
        match std::fs::read(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && wait < 400 => std::thread::sleep(std::time::Duration::from_millis(wait)),
            done => return done,
        }
        wait *= 2;
    }
}

/// Replace a file in one step, so that there is always a whole one. False if it couldn't be.
pub fn write(file: &Path, bytes: &[u8]) -> bool {
    let new = file.with_extension("new");
    let _ = file.parent().map(std::fs::create_dir_all);
    // On the disk before it takes the old one's place: else a power cut could leave an empty file.
    let put = || {
        let mut out = std::fs::File::create(&new)?;
        out.write_all(bytes)?;
        out.sync_all()
    };
    put().and_then(|_| std::fs::rename(&new, file)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_start_takes_over_and_later_ones_remember() {
        let folder = std::env::temp_dir().join(format!("mixtape-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let other = folder.join("other.json");
        let fresh = Settings { phone: Some(OnPhone::default()), pictures: Some(BTreeMap::new()), look: Some("modern".into()), covers: Some(true), discord: Some(OnDiscord::default()), sound: Some(Sound::default()), online: Some(true), compact: Some(false), sharp: Some(false), words: Some(true), background: Some("Midnight".into()), accent: Some("Blue".into()), ..Settings::default() };
        assert_eq!(Settings::load(&folder, &other), fresh);
        write(&other, br##"{"LocalMusicFolders":["E:\\Music"],"Volume":0.31,"Language":"hu","CyberSkin":true,"Shuffle":true,"PhoneAccess":true,"PhoneKey":"x","PhoneCode":"012345","EqEnabled":true,"EqGains":[6,5.5,-40],"CrossfadeEnabled":true,"CrossfadeSeconds":4,"NormalizeVolume":true,"MonoOutput":true,"Compact":true,"FfmpegPath":"","VideoQuality":"High","OnlineLyrics":false,"OnlineCovers":false,"DiscordRichPresence":true,"DiscordAppId":" 123 ","DiscordCoverArt":true,"ThemeVariant":"Mocha","Accent":"#FF8000","LyricSync":{"ab12":-400},"Covers":{"pl:AB01":3,"pl:2":-1,"lib:F0":4,"lpl:77":100,"lpl:78":5},"LocalPlaylists":[{"Id":"77","Name":"Mix "},{"Id":"78","Name":"Mix"}],"Sort":{"a":[1]}}"##);
        let mut s = Settings::load(&folder, &other);
        assert_eq!((s.folders.len(), s.volume, s.shuffle, s.repeat), (1, 0.31, true, 0));
        let sound = Sound { eq: true, bands: [6.0, 5.5, -12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], fade: true, fade_seconds: 4.0, even: true, mono: true };
        assert_eq!(s.sound, Some(sound.clone()));
        let shifts = BTreeMap::from([("ab12".to_string(), -400)]);
        assert_eq!((s.online, &s.shifts, s.compact, &s.ffmpeg), (Some(false), &shifts, Some(true), &None));
        assert_eq!((s.background.as_deref(), s.accent.as_deref()), (Some("Mocha"), Some("#FF8000")));
        let discord = OnDiscord { on: true, id: "123".into(), cover: true };
        assert_eq!((s.covers, &s.discord, s.language.as_deref(), s.look.as_deref()), (Some(false), &Some(discord.clone()), Some("hu"), Some("cyber")));
        assert_eq!(s.phone, Some(OnPhone { on: true, link: Link { key: "x".into(), code: "012345".into() } }));
        assert_eq!(s.pictures, Some([("pl:AB01".to_string(), 3), (format!("{BY_NAME}0:Mix"), 100), (format!("{BY_NAME}1:Mix"), 5)].into()));
        s.last = Some(("a.flac".into(), 12.5));
        s.volume = 0.7;
        s.save(&folder);
        assert_eq!(Settings::load(&folder, &other), s);
        // One from the first version: the sound is taken over now, all else stays.
        std::fs::write(folder.join("settings.json"), r#"{"volume":0.2}"#).unwrap();
        assert_eq!(Settings::load(&folder, &other), Settings { volume: 0.2, phone: s.phone.clone(), pictures: s.pictures.clone(), language: Some("hu".into()), look: Some("cyber".into()), covers: Some(false), discord: Some(discord), sound: Some(sound), online: Some(false), compact: Some(true), sharp: Some(true), words: Some(true), background: Some("Mocha".into()), accent: Some("#FF8000".into()), shifts, ..Settings::default() });
        std::fs::remove_file(&other).unwrap();
        std::fs::write(folder.join("settings.json"), "{ damaged").unwrap();
        assert_eq!(Settings::load(&folder, &other), fresh);
        assert_eq!(std::fs::read(folder.join("settings.damaged.json")).unwrap(), b"{ damaged");
        // It is there and can't be read (here: a folder of that name): nothing is written in its place.
        std::fs::create_dir(folder.join("settings.json")).unwrap();
        let held = Settings::load(&folder, &other);
        held.save(&folder);
        assert!(held.is_held && held.volume == fresh.volume && folder.join("settings.json").is_dir() && !folder.join("settings.new").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
