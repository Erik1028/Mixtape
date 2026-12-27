use super::*;
use crate::put::{self, Song, Writer};
use crate::{artwork, read::Library, sample};
use std::fs;
use std::path::{Path, PathBuf};

struct Pod(PathBuf);

impl Drop for Pod {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Pod {
    /// An iPod with a color screen, or a mini.
    fn new(name: &str, model: &str) -> Pod {
        let root = std::env::temp_dir().join(format!("mixtape-covers-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["Device", "iTunes", "Music/F00"] {
            fs::create_dir_all(root.join("iPod_Control").join(folder)).unwrap();
        }
        fs::write(root.join("iPod_Control/Device/SysInfo"), format!("ModelNumStr: {model}\n")).unwrap();
        fs::write(root.join("iPod_Control/iTunes/iTunesDB"), sample::database(2)).unwrap();
        fs::write(root.join("song.mp3"), "music").unwrap();
        Pod(root)
    }

    fn open(&self) -> Writer {
        Writer::open(Device::find(&self.0, 0).unwrap()).unwrap()
    }

    fn songs(&self) -> Vec<Track> {
        Library::read(&fs::read(self.0.join("iPod_Control/iTunes/iTunesDB")).unwrap()).unwrap().tracks
    }

    fn add(&self, writer: &mut Writer, title: &str, color: Option<u8>) -> u32 {
        let id = writer.add(&self.0.join("song.mp3"), &Song { title: title.into(), kind: put::MP3, ..Song::default() }, &|| true, &mut drop).unwrap();
        if let Some(color) = color {
            give(writer, id, color);
        }
        id
    }

    /// The first bit of the cover that each song shows, in its large size.
    fn shown(&self) -> Vec<Option<u8>> {
        self.songs().iter().map(|t| artwork::find(&self.0, t.dbid, t.image_id).map(|p| p.rgb[0])).collect()
    }

    fn artwork(&self, name: &str) -> PathBuf {
        self.0.join("iPod_Control/Artwork").join(name)
    }

    /// How many covers there is room for.
    fn room(&self) -> u64 {
        fs::metadata(self.artwork("F1029_1.ithmb")).map_or(0, |m| m.len() / (200 * 200 * 2))
    }
}

fn give(writer: &mut Writer, id: u32, color: u8) {
    let ready: Vec<_> = writer.cover_sizes().iter().map(|s| Picture { width: s.width, height: s.height, rgb: vec![color; (s.width * s.height * 3) as usize] }).collect();
    assert_eq!(ready.len(), 2);
    assert!(writer.set_cover(id, &ready).unwrap());
}

fn has(path: &Path) -> bool {
    path.exists()
}

#[test]
fn covers_come_and_go_with_their_songs() {
    let pod = Pod::new("go", "MA146");
    let old = pod.songs().len();
    let mut writer = pod.open();
    assert_eq!(writer.cover_sizes().iter().map(|s| (s.kind, s.width)).collect::<Vec<_>>(), [(1028, 100), (1029, 200)]);
    let ids: Vec<u32> = [("a", Some(8)), ("b", None), ("c", Some(16)), ("d", Some(24))].into_iter().map(|(t, c)| pod.add(&mut writer, t, c)).collect();
    let saved = writer.save().unwrap();
    assert_eq!((saved.added, &saved.no_covers), (4, &None));
    assert_eq!(pod.shown()[old..], [Some(8), None, Some(16), Some(24)]);
    // What the songs say of it: one, its size with all of it, and its number.
    let bytes = fs::read(pod.0.join("iPod_Control/iTunes/iTunesDB")).unwrap();
    let mut database = Database::parse(&bytes).unwrap();
    let sizes = (100 * 100 + 200 * 200) * 2_u32;
    assert_eq!(format!("{:?}", database.has_cover(ids[0]).unwrap().1), format!("HasCover {{ count: [1, 0], size: {:?}, has: 1, image_id: [64, 0, 0, 0] }}", sizes.to_le_bytes()));
    assert_eq!(pod.room(), 3);

    // One gets another one, and the first song goes: there is room for two then.
    let mut writer = pod.open();
    give(&mut writer, ids[2], 41);
    writer.remove(&HashSet::from([ids[0]])).unwrap();
    writer.save().unwrap();
    assert_eq!(pod.shown()[old..], [None, Some(41), Some(24)]);
    assert_eq!((pod.room(), Pictures::open(&pod.0, Of::Songs, crate::device::Generation::Video).unwrap().len()), (2, 2));
    // Other changes don't touch them.
    let before = fs::read(pod.artwork("ArtworkDB")).unwrap();
    let mut writer = pod.open();
    writer.database().create_playlist("new").unwrap();
    writer.save().unwrap();
    assert_eq!(fs::read(pod.artwork("ArtworkDB")).unwrap(), before);
    // The last ones.
    let mut writer = pod.open();
    writer.remove(&ids[2..].iter().copied().collect()).unwrap();
    writer.save().unwrap();
    assert!(!has(&pod.artwork("F1029_1.ithmb")) && pod.shown()[old..] == [None]);
}

#[test]
fn songs_come_also_without_covers() {
    // Given, but never saved.
    let pod = Pod::new("without", "MA146");
    let mut writer = pod.open();
    pod.add(&mut writer, "a", Some(8));
    drop(writer);
    assert!(!has(&pod.artwork("ArtworkDB")) && pod.room() == 0);
    let mut writer = pod.open();
    let first = pod.add(&mut writer, "a", Some(8));
    writer.save().unwrap();
    let (good, songs) = (fs::read(pod.artwork("ArtworkDB")).unwrap(), pod.songs());

    // Another program changes the pictures meanwhile: the songs are there, and the old cover, too.
    let mut writer = pod.open();
    let second = pod.add(&mut writer, "b", Some(16));
    give(&mut writer, first, 24);
    fs::write(pod.artwork("ArtworkDB"), [&good[..], b"x"].concat()).unwrap();
    let saved = writer.save().unwrap();
    assert!(saved.added == 1 && saved.no_covers.is_some_and(|w| w.contains("Another program")));
    fs::write(pod.artwork("ArtworkDB"), &good).unwrap();
    let old = songs.len() - 1;
    assert_eq!((&pod.shown()[old..], pod.room()), (&[Some(8), None][..], 1));
    assert_eq!(pod.songs()[old].image_id, songs[old].image_id);
    // What was only a cover isn't written at all then.
    let list = fs::read(pod.0.join("iPod_Control/iTunes/iTunesDB")).unwrap();
    let mut writer = pod.open();
    give(&mut writer, second, 16);
    fs::write(pod.artwork("ArtworkDB"), [&good[..], b"x"].concat()).unwrap();
    assert!(writer.save().unwrap().no_covers.is_some());
    assert_eq!(fs::read(pod.0.join("iPod_Control/iTunes/iTunesDB")).unwrap(), list);

    // They aren't understood: nothing is asked for, and nothing is touched.
    let mut writer = pod.open();
    assert!(writer.cover_sizes().is_empty());
    let third = pod.add(&mut writer, "c", None);
    assert!(!writer.set_cover(third, &[]).unwrap());
    assert!(writer.save().unwrap().no_covers.is_some());
    assert_eq!(fs::read(pod.artwork("ArtworkDB")).unwrap(), [&good[..], b"x"].concat());
    fs::write(pod.artwork("ArtworkDB"), &good).unwrap();

    // The songs can't be listed: the covers are as before.
    let mut writer = pod.open();
    pod.add(&mut writer, "d", Some(48));
    fs::write(pod.0.join("iPod_Control/iTunes/iTunesDB"), [&fs::read(pod.0.join("iPod_Control/iTunes/iTunesDB")).unwrap()[..], b"x"].concat()).unwrap();
    assert!(writer.save().is_err());
    assert!(fs::read(pod.artwork("ArtworkDB")).unwrap() == good && pod.room() == 1);
}

#[test]
fn a_mini_shows_none() {
    let pod = Pod::new("mini", "M9800");
    let mut writer = pod.open();
    assert!(writer.cover_sizes().is_empty());
    pod.add(&mut writer, "a", None);
    assert_eq!(writer.save().unwrap().no_covers, None);
    assert!(!has(&pod.artwork("")));
}
