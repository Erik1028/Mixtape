use super::*;
use crate::change::{Change, Changing};
use crate::ipod;
use crate::tidy;
use mixtape_core::put::{MP3, Song, copies as kept};
use std::fs::{File, FileTimes};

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

/// It was there two hours ago already.
fn aged(file: &Path) {
    let then = SystemTime::now() - Duration::from_secs(7200);
    let times = FileTimes::new().set_modified(then);
    #[cfg(windows)]
    let times = std::os::windows::fs::FileTimesExt::set_created(times, then);
    File::options().write(true).open(file).unwrap().set_times(times).unwrap();
}

/// Go back to the list from before the last change, or before the first.
fn back(root: &Path, first: bool) -> Result<String, String> {
    apply(root, Change::Restore { first, age: ipod::age(&kept(root)[first as usize]).unwrap_or(0) })
}

/// What the iPod has counted: for each song how often, and the stars it was given there.
fn count_plays(root: &Path, songs: &[(u32, u32)]) {
    let mut counts = b"mhdp".to_vec();
    [0x60u32, 16, songs.len() as u32].into_iter().for_each(|n| counts.extend(n.to_le_bytes()));
    counts.resize(0x60, 0);
    songs.iter().flat_map(|(plays, stars)| [*plays, 0, 0, *stars * 20]).for_each(|n| counts.extend(n.to_le_bytes()));
    std::fs::write(root.join("iPod_Control/iTunes/Play Counts"), counts).unwrap();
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
    let music = root.join("iPod_Control/Music");
    [("F49/AAAA.mp3", 70), ("F49/cover.jpg", 10), ("loose.M4A", 20), ("F49/BBBB.mp3", 30), ("F49/CCCC.mp3", 30)].into_iter().for_each(|(name, size)| std::fs::write(music.join(name), vec![0; size]).unwrap());
    // Two of them came just now, one with the time of the file it was made of: somebody may still be copying.
    ["F49/AAAA.mp3", "F49/cover.jpg", "loose.M4A"].into_iter().for_each(|name| aged(&music.join(name)));
    #[cfg(windows)]
    File::options().write(true).open(music.join("F49/CCCC.mp3")).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000)).unwrap();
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
    let put = |name: &str, text: &str| {
        std::fs::write(stray(name), text).unwrap();
        aged(&stray(name));
    };
    ["a.mp3", "b.mp3"].into_iter().for_each(|n| put(n, "xy"));
    // A list that was made on the iPod, with the one that goes in it: the first song and the third.
    let mut made = b"mhpo".to_vec();
    [20u32, 4, 2, 0, 0, 2].into_iter().for_each(|n| made.extend(n.to_le_bytes()));
    std::fs::write(root.join("iPod_Control/iTunes/OTGPlaylistInfo"), made).unwrap();
    let found = look(&root);
    let all = Cure { missing: found.missing.clone(), copies: found.copies.clone(), strays: found.strays[..1].to_vec() };
    assert_eq!(all.files(&root), std::slice::from_ref(&bad));
    // One of them is another file now.
    put("a.mp3", "xyz");
    // Another program has it now: iTunes, so this is only for Windows.
    #[cfg(windows)]
    {
        let lock = root.join("iPod_Control/iTunes/iTunesLock");
        std::fs::write(&lock, "").unwrap();
        let _held = std::os::windows::fs::OpenOptionsExt::share_mode(File::options().read(true), 1).open(&lock).unwrap();
        assert!(apply(&root, Change::Cure(all.clone())).unwrap_err().contains("Another program") && bad.exists());
    }
    assert_eq!(apply(&root, Change::Cure(all.clone())).unwrap(), "Gone from the iPod: 1 song without a file and 1 copy");
    let now = songs();
    assert_eq!((now.songs.len(), now.gone, good.exists(), bad.exists(), stray("a.mp3").exists(), stray("b.mp3").exists(), root.join("unfinished.json").exists()), (5, 0, true, false, true, true, false));
    // It has the plays of both, and stands where the other one was; in the list with both of them only once.
    let one = now.songs.iter().find(|t| t.path == good).unwrap();
    assert_eq!((one.plays, one.stars), (3, 1));
    assert_eq!(now.playlists.iter().map(|l| l.songs.iter().map(|t| t.title.as_str()).collect::<Vec<_>>()).collect::<Vec<_>>()[0][..3], ["one", "Five", "One"]);
    let on_the_go = now.playlists.iter().find(|l| l.name == "On-The-Go 1").expect("it is kept");
    assert_eq!(on_the_go.songs.iter().map(|t| t.path.clone()).collect::<Vec<_>>(), std::slice::from_ref(&good));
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
    count_plays(&root, &[(2, 0), (0, 0)]);
    assert_eq!((look().songs.len(), look().songs[0].plays), (2, 3));

    // The dialog has said another time.
    assert!(apply(&root, Change::Restore { first: false, age: 1_000_000_000 }).unwrap_err().contains("changed meanwhile"));
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    let now = look();
    assert_eq!((now.songs.len(), now.gone, now.songs[0].title.as_str(), now.songs[0].plays), (3, 1, "Else", 3));
    // And back again: what was there before is kept as well.
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 2 songs");
    assert_eq!(look().songs.len(), 2);
    assert_eq!(back(&root, true).unwrap(), "The earlier song list is back, with 0 songs");
    assert!(look().songs.is_empty() && look().refuses.is_none());
    // The list itself is damaged: nothing else can be changed, but there is a way back.
    std::fs::copy(&last, root.join("good")).unwrap();
    std::fs::write(last.with_file_name("iTunesDB"), b"mhbd and nothing else").unwrap();
    assert!(look().refuses.is_some() && look().facts.writable);
    assert!(apply(&root, Change::NewList("x".into(), vec![])).is_err());
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 2 songs");
    // That it was damaged doesn't cost the good copy; from the very first list there is a way back to it as well.
    let good = std::fs::read(&last).unwrap();
    assert_eq!((look().songs.len(), good.len() > 21, std::fs::read(last.with_file_name("iTunesDB.damaged")).unwrap().len(), last.with_file_name("iTunesDB.kept").exists()), (2, true, 21, false));
    std::fs::write(last.with_file_name("iTunesDB"), b"mhbd and nothing else").unwrap();
    assert_eq!(back(&root, true).unwrap(), "The earlier song list is back, with 0 songs");
    assert!(std::fs::read(&last).unwrap() == good && back(&root, false).unwrap().ends_with("2 songs"));
    let list = std::fs::read(last.with_file_name("iTunesDB")).unwrap();
    std::fs::write(&last, b"mhbd and nothing else").unwrap();
    assert!(back(&root, false).unwrap_err().contains("damaged"));
    std::fs::remove_file(&last).unwrap();
    assert!(back(&root, false).is_err());
    assert_eq!(std::fs::read(last.with_file_name("iTunesDB")).unwrap(), list);
    std::fs::remove_dir_all(&root).unwrap();
}

/// What was heard and given stars on the iPod is never lost, whichever list comes back.
#[test]
fn stars_and_plays_of_the_ipod_stay() {
    let root = made("stars", &SONGS[..3]);
    let look = || ipod::look(&root, &root).unwrap().songs.iter().map(|t| (t.plays, t.stars)).collect::<Vec<_>>();
    let first = ipod::look(&root, &root).unwrap().songs;
    assert_eq!(look(), [(1, 0), (2, 1), (3, 2)]);
    // The last song is taken out and put back in, so that the earlier list lacks one that is there now.
    let all = std::fs::read(kept(&root)[0].with_file_name("iTunesDB")).unwrap();
    apply(&root, Change::DeleteSongs(first[2..].to_vec())).unwrap();
    std::fs::copy(kept(&root)[0].with_file_name("iTunesDB"), &kept(&root)[0]).unwrap();
    std::fs::write(kept(&root)[0].with_file_name("iTunesDB"), all).unwrap();
    count_plays(&root, &[(0, 5), (4, 0), (6, 3)]);
    assert_eq!(look(), [(1, 5), (6, 1), (9, 3)]);
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 2 songs");
    assert_eq!(look(), [(1, 5), (6, 1)]);
    assert!(!root.join("iPod_Control/iTunes/Play Counts").exists());
    // The third song comes back with all that was noted for it.
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    assert_eq!(look(), [(1, 5), (6, 1), (9, 3)]);
    // They were noted when something else was changed: going back takes back only that.
    count_plays(&root, &[(1, 2), (0, 0), (0, 4)]);
    apply(&root, Change::NewList("New".into(), vec![])).unwrap();
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    assert_eq!((look(), ipod::look(&root, &root).unwrap().playlists.len()), (vec![(2, 2), (6, 1), (9, 4)], 2));
    std::fs::remove_dir_all(&root).unwrap();
}

/// A list that was made on the iPod is there with all of its songs, however often somebody goes back.
#[test]
fn what_was_made_on_the_ipod_stays() {
    let root = made("made", &SONGS[..3]);
    let look = || ipod::look(&root, &root).unwrap();
    let lists = || look().playlists.iter().filter(|l| l.name.starts_with("On-")).map(|l| (l.name.clone(), l.songs.len())).collect::<Vec<_>>();
    let itunes = root.join("iPod_Control/iTunes");
    apply(&root, Change::DeleteSongs(look().songs[..1].to_vec())).unwrap();
    // The two that are left, and the one that came last is new to the earlier list.
    std::fs::rename(&kept(&root)[0], itunes.join("x")).unwrap();
    std::fs::rename(itunes.join("iTunesDB"), &kept(&root)[0]).unwrap();
    std::fs::rename(itunes.join("x"), itunes.join("iTunesDB")).unwrap();
    std::fs::write(itunes.join("OTGPlaylistInfo"), [&b"mhpo"[..], &[0x14u32, 4, 3, 77, 0, 1, 2].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>()].concat()).unwrap();
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 2 songs");
    assert_eq!(lists(), [("On-The-Go 1".to_string(), 2)]);
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    assert_eq!(lists(), [("On-The-Go 1".to_string(), 3)]);
    std::fs::remove_dir_all(&root).unwrap();
}

/// The copy that is to come back is never lost, whatever comes in between.
#[test]
fn going_back_is_broken_off() {
    let root = made("broken", &SONGS[..3]);
    let songs = || ipod::look(&root, &root).unwrap().songs;
    apply(&root, Change::DeleteSongs(songs()[..1].to_vec())).unwrap();
    let last = kept(&root)[0].clone();
    let (now, held) = (last.with_file_name("iTunesDB"), last.with_file_name("iTunesDB.kept"));
    let good = std::fs::read(&last).unwrap();
    let is_there = || kept(&root)[0].clone();
    // It can't be written: all is as it was before.
    std::fs::create_dir(last.with_file_name("iTunesDB.tmp")).unwrap();
    assert!(back(&root, false).is_err());
    assert!(songs().len() == 2 && is_there() == last && std::fs::read(&last).unwrap() == good && !held.exists());
    std::fs::remove_dir(last.with_file_name("iTunesDB.tmp")).unwrap();
    // The iPod was pulled out: before the present list was copied, in the middle of that, and after it.
    std::fs::rename(&last, &held).unwrap();
    assert_eq!(is_there(), held);
    std::fs::write(&last, &std::fs::read(&now).unwrap()[..500]).unwrap();
    assert_eq!(is_there(), held);
    std::fs::copy(&now, &last).unwrap();
    assert_eq!(is_there(), held);
    // The copy says more than the list, for the iPod has noted something. Once the list is newer, all was done.
    apply(&root, Change::NewList("New".into(), vec![])).unwrap();
    std::fs::write(&held, &good).unwrap();
    assert_eq!(is_there(), last);
    let time = std::fs::metadata(&now).unwrap().modified().unwrap();
    std::fs::File::options().write(true).open(&last).unwrap().set_modified(time).unwrap();
    assert!(std::fs::read(&now).unwrap() != std::fs::read(&last).unwrap() && is_there() == held);
    // The list isn't whole, but the copy is.
    let whole = std::fs::read(&now).unwrap();
    std::fs::write(&now, &whole[..500]).unwrap();
    assert_eq!(is_there(), held);
    std::fs::write(&now, whole).unwrap();
    // A list that nobody can read is there, and that is what was copied.
    let present = std::fs::read(&now).unwrap();
    [&now, &last].into_iter().for_each(|f| std::fs::write(f, "mhbd").unwrap());
    assert_eq!(is_there(), held);
    // From the very first one there is a way back to it, too.
    assert_eq!(back(&root, true).unwrap(), "The earlier song list is back, with 0 songs");
    assert_eq!((is_there(), songs().len()), (held.clone(), 0));
    [&now, &last].into_iter().for_each(|f| std::fs::write(f, &present).unwrap());
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    assert!(songs().len() == 3 && !held.exists() && is_there() == last && std::fs::read(&last).unwrap() == present);
    // The list that is there is the same: its copy stays as well.
    std::fs::copy(&now, &last).unwrap();
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    assert!(last.exists() && !held.exists());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_list_that_is_gone_or_signed_comes_back() {
    let root = made("signed", &SONGS[..3]);
    let look = || ipod::look(&root, &root).unwrap();
    apply(&root, Change::DeleteSongs(look().songs[..1].to_vec())).unwrap();
    let last = kept(&root)[0].clone();
    let now = last.with_file_name("iTunesDB");
    std::fs::remove_file(&now).unwrap();
    assert!(look().facts.writable && look().refuses.is_some_and(|w| w.contains("is gone")));
    assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
    assert!(look().songs.len() == 3 && look().refuses.is_none() && last.exists());

    // An iPod classic: its lists are signed, and one that is damaged isn't signed any more.
    let guid = "000A27001234ABCD";
    std::fs::write(root.join("iPod_Control/Device/SysInfo"), format!("ModelNumStr: MB029\nFirewireGuid: 0x{guid}\n")).unwrap();
    assert!(!look().facts.writable && look().refuses.is_some_and(|w| w.contains("signed")));
    let sign = |file: &Path| {
        let mut bytes = std::fs::read(file).unwrap();
        mixtape_core::sign::sign(&mut bytes, mixtape_core::sign::Scheme::Hash58, Some(guid)).unwrap();
        std::fs::write(file, bytes).unwrap();
    };
    kept(&root).iter().chain([&now]).for_each(|f| sign(f));
    assert!(look().facts.writable && look().refuses.is_none());
    let good = std::fs::read(&now).unwrap();
    for damaged in [good[..good.len() / 2].to_vec(), [&good[..good.len() - 1], b"x"].concat()] {
        std::fs::write(&now, damaged).unwrap();
        let ipod = look();
        assert!(ipod.facts.writable && ipod.refuses.is_some_and(|w| w.contains("damaged")));
        assert!(apply(&root, Change::NewList("x".into(), vec![])).is_err());
        assert_eq!(back(&root, false).unwrap(), "The earlier song list is back, with 3 songs");
        assert!(look().refuses.is_none() && mixtape_core::sign::matches(&std::fs::read(&now).unwrap(), guid) == Some(true));
        std::fs::write(&last, &good).unwrap();
    }
    // One that was signed for another iPod is no way back.
    std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: MB029\nFirewireGuid: 0x000A270099999999\n").unwrap();
    assert!(!look().facts.writable && back(&root, false).is_err() && std::fs::read(&now).unwrap() != b"");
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
