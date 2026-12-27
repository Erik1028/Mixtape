use super::*;
use crate::change::{Change, Changing, copies as kept};
use crate::ipod;
use crate::tidy;
use mixtape_core::put::{MP3, Song};

/// An iPod with these songs, each in a file of so many bytes; and a playlist with all of them, one with the last two.
pub fn made(name: &str, songs: &[(&str, &str, u32, u32, usize)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mixtape-doctor-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let info = root.join("iPod_Control/Device");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::create_dir_all(root.join("iPod_Control/iTunes")).unwrap();
    std::fs::write(info.join("SysInfo"), "ModelNumStr: M9800").unwrap();
    std::fs::write(root.join("iPod_Control/iTunes/iTunesDB"), mixtape_core::sample::empty(0xBC, &[]).to_bytes().unwrap()).unwrap();
    let mut writer = crate::copy::open(&root).unwrap();
    let mut ids = vec![];
    for (i, (title, album, track, bitrate, size)) in songs.iter().enumerate() {
        let from = root.join(format!("{i}.mp3"));
        std::fs::write(&from, vec![i as u8 + 1; *size]).unwrap();
        let song = Song { title: title.to_string(), artist: "Előadó".into(), album: album.to_string(), track_number: *track, bitrate: *bitrate, length_ms: 60_000 + *bitrate, kind: MP3, ..Song::default() };
        ids.push(writer.add(&from, &song, &|| true, &mut drop).unwrap());
        std::fs::remove_file(from).unwrap();
    }
    for (name, songs) in [("All", &ids[..]), ("Two", &ids[ids.len() - 2..])] {
        let pid = writer.database().create_playlist(name).unwrap();
        writer.database().set_playlist(pid, songs);
    }
    for (i, id) in ids.iter().enumerate() {
        writer.database().edit_track(*id, &TrackEdit { play_count: Some(i as u32 + 1), rating: Some(20 * (i as u8 % 5)), ..TrackEdit::default() });
    }
    writer.save().unwrap();
    root
}

fn look(root: &Path) -> Found {
    let bytes = std::fs::read(kept(root)[0].with_file_name("iTunesDB")).unwrap();
    examine(&Device::find(root, 0).unwrap(), &Library::read(&bytes).unwrap(), false).unwrap()
}

fn apply(root: &Path, change: Change) -> Result<String, String> {
    let (tell, told) = std::sync::mpsc::channel();
    drop(Changing::start(root.into(), change, vec![], root.into(), move |done| tell.send(done).unwrap()));
    told.recv().unwrap()
}

fn titles(songs: &[Named]) -> Vec<&str> {
    songs.iter().map(|t| t.name.as_str()).collect()
}

pub const SONGS: [(&str, &str, u32, u32, usize); 7] = [
    ("One", "Album", 1, 128, 500), ("one ", "ALBUM", 1, 320, 900), ("Two", "Album", 2, 192, 600), ("Five", "Album", 5, 192, 600),
    ("One", "Album", 7, 192, 600), ("One", "Live", 1, 192, 600), ("", "", 0, 0, 100),
];

#[test]
fn what_is_wrong_is_found() {
    let root = made("found", &SONGS);
    let found = look(&root);
    assert_eq!((found.songs, titles(&found.missing).len(), found.strays.len(), found.short.len(), found.is_well()), (7, 0, 0, 0, false));
    // The better one stays. Another number on the album, or another album: another song.
    assert_eq!(found.copies.iter().map(|(t, all)| (t.name.as_str(), t.album.as_str(), titles(all))).collect::<Vec<_>>(), [("Előadó – one", "ALBUM", vec!["Előadó – One"])]);
    assert_eq!((found.extra(), titles(&found.untagged).len(), &found.gaps[..]), (1, 1, &[("Album".to_string(), "3–4, 6".to_string())][..]));

    // Files that nobody names, and others that aren't there or aren't whole.
    let bytes = std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap();
    let library = Library::read(&bytes).unwrap();
    let device = Device::find(&root, 0).unwrap();
    let file = |i: usize| device.file(library.tracks[i].location.as_ref().unwrap()).unwrap();
    std::fs::remove_file(file(2)).unwrap();
    std::fs::write(file(3), "short").unwrap();
    std::fs::create_dir_all(root.join("iPod_Control/Music/F49")).unwrap();
    [("F49/AAAA.mp3", 70), ("F49/cover.jpg", 10), ("loose.M4A", 20)].into_iter().for_each(|(name, size)| std::fs::write(root.join("iPod_Control/Music").join(name), vec![0; size]).unwrap());
    let found = look(&root);
    assert_eq!((titles(&found.missing), titles(&found.short)), (vec!["Előadó – Two"], vec!["Előadó – Five"]));
    assert_eq!(found.strays.iter().map(|s| (s.location.as_str(), s.size)).collect::<Vec<_>>(), [(":iPod_Control:Music:F49:AAAA.mp3", 70), (":iPod_Control:Music:loose.M4A", 20)]);
    // It isn't there any more: nothing is told, rather than that all songs are missing.
    std::fs::rename(root.join("iPod_Control"), root.join("gone")).unwrap();
    assert!(examine(&device, &library, true).is_err());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn only_what_is_wished_and_still_so_is_put_right() {
    let root = made("cure", &SONGS);
    let songs = || ipod::look(&root, &root).unwrap();
    let of = |i: usize| songs().songs[i].path.clone();
    let (good, bad, two) = (of(1), of(0), of(2));
    std::fs::remove_file(&two).unwrap();
    let stray = |name: &str| root.join("iPod_Control/Music/F00").join(name);
    ["a.mp3", "b.mp3"].into_iter().for_each(|n| std::fs::write(stray(n), "xy").unwrap());
    let found = look(&root);
    let all = Cure { missing: found.missing.clone(), copies: found.copies.clone(), strays: found.strays[..1].to_vec() };
    assert_eq!(all.files(&root), std::slice::from_ref(&bad));
    // One of them is another file now.
    std::fs::write(stray("a.mp3"), "xyz").unwrap();
    assert_eq!(apply(&root, Change::Cure(all.clone())).unwrap(), "Gone from the iPod: 1 song without a file and 1 copy");
    let now = songs();
    assert_eq!((now.songs.len(), now.gone, good.exists(), bad.exists(), stray("a.mp3").exists(), stray("b.mp3").exists(), root.join("unfinished.json").exists()), (5, 0, true, false, true, true, false));
    // It has the plays of both, and stands where the other one was; in the list with both of them only once.
    let one = now.songs.iter().find(|t| t.path == good).unwrap();
    assert_eq!((one.plays, one.stars), (3, 1));
    assert_eq!(now.playlists.iter().map(|l| l.songs.iter().map(|t| t.title.as_str()).collect::<Vec<_>>()).collect::<Vec<_>>()[0][..3], ["one", "Five", "One"]);
    assert!(apply(&root, Change::Cure(all)).unwrap_err().contains("nothing left"));
    let strays = look(&root).strays;
    assert_eq!(apply(&root, Change::Cure(Cure { strays, ..Cure::default() })).unwrap(), "Gone from the iPod: 2 stray files");
    assert_eq!((stray("a.mp3").exists(), look(&root).strays.len(), songs().songs.len()), (false, 0, 5));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_kept_list_comes_back() {
    let root = made("back", &SONGS[..3]);
    let look = || ipod::look(&root, &root).unwrap();
    let first = look();
    let [last, original] = kept(&root);
    assert!(last.exists() && original.exists());
    let edit = crate::change::Edit { title: Some("Else".into()), ..Default::default() };
    apply(&root, Change::Edit(first.songs[..1].to_vec(), edit)).unwrap();
    apply(&root, Change::DeleteSongs(first.songs[1..2].to_vec())).unwrap();
    // Meanwhile the first one was heard twice on the iPod: that stays counted.
    let mut counts = b"mhdp".to_vec();
    [0x60u32, 16, 2].into_iter().for_each(|n| counts.extend(n.to_le_bytes()));
    counts.resize(0x60, 0);
    [[2u32, 0, 0, 0], [0; 4]].iter().flatten().for_each(|n| counts.extend(n.to_le_bytes()));
    std::fs::write(root.join("iPod_Control/iTunes/Play Counts"), counts).unwrap();
    assert_eq!((look().songs.len(), look().songs[0].plays), (2, 3));

    assert_eq!(apply(&root, Change::Restore { first: false }).unwrap(), "The earlier song list is back, with 3 songs");
    let now = look();
    assert_eq!((now.songs.len(), now.gone, now.songs[0].title.as_str(), now.songs[0].plays), (3, 1, "Else", 3));
    // And back again: what was there before is kept as well.
    assert_eq!(apply(&root, Change::Restore { first: false }).unwrap(), "The earlier song list is back, with 2 songs");
    assert_eq!(look().songs.len(), 2);
    assert_eq!(apply(&root, Change::Restore { first: true }).unwrap(), "The earlier song list is back, with 0 songs");
    assert!(look().songs.is_empty() && look().refuses.is_none());
    // The list itself is damaged: nothing else can be changed, but there is a way back.
    std::fs::copy(&last, root.join("good")).unwrap();
    std::fs::write(last.with_file_name("iTunesDB"), b"mhbd and nothing else").unwrap();
    assert!(look().refuses.is_some() && look().facts.writable);
    assert!(apply(&root, Change::NewList("x".into(), vec![])).is_err());
    assert_eq!(apply(&root, Change::Restore { first: false }).unwrap(), "The earlier song list is back, with 2 songs");
    assert_eq!((look().songs.len(), std::fs::read(&last).unwrap().len(), last.with_file_name("iTunesDB.kept").exists()), (2, 21, false));
    let list = std::fs::read(last.with_file_name("iTunesDB")).unwrap();
    std::fs::write(&last, b"mhbd and nothing else").unwrap();
    assert!(apply(&root, Change::Restore { first: false }).unwrap_err().contains("damaged"));
    std::fs::remove_file(&last).unwrap();
    assert!(apply(&root, Change::Restore { first: false }).is_err());
    assert_eq!(std::fs::read(last.with_file_name("iTunesDB")).unwrap(), list);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn tags_are_tidied_on_the_ipod() {
    let root = made("tidy", &SONGS[..4]);
    let library = || Library::read(&std::fs::read(root.join("iPod_Control/iTunes/iTunesDB")).unwrap()).unwrap();
    let plan = tidy::plan(&library().tracks);
    assert_eq!(plan.iter().map(|f| (f.from.as_str(), f.to.as_str())).collect::<Vec<_>>(), [("ALBUM", "Album"), ("one ", "one")]);
    assert_eq!(apply(&root, Change::Tidy(plan.clone())).unwrap(), "1 song was tidied");
    let t = &library().tracks[1];
    assert_eq!((t.title.as_deref(), t.album.as_deref(), t.bitrate), (Some("one"), Some("Album"), 320));
    assert!(apply(&root, Change::Tidy(plan)).is_err() && tidy::plan(&library().tracks).is_empty());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn numbers_that_are_missing() {
    assert_eq!((ranges([3, 7, 8, 9, 11, 12].into_iter()).as_str(), ranges(std::iter::empty()).as_str()), ("3, 7–9, 11–12", ""));
}
