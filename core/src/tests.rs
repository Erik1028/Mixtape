//! What `compare/` can't show: writing to a disk, and what is refused. All in folders of their own under %TEMP%.

use crate::chunk::put_u32;
use crate::device::{Device, Generation, System};
use crate::edit::{Database, NewTrack, TrackEdit};
use crate::play_counts::{self, Entry};
use crate::put::{self, Saved, Song, Writer};
use crate::read::Library;
use crate::safe_write::{self, Expected};
use crate::sign::{self, Scheme};
use crate::{Error, hash58, mac_time, order, sample, sysinfo};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Two songs, a master playlist and "Favourites" with the second song, in both copies.
fn database() -> Vec<u8> {
    database_with(0xBC)
}

fn database_with(header_len: usize) -> Vec<u8> {
    let mut db = sample::empty(header_len, &[("Favourites", 0x91)]);
    for (id, title) in [(101, "Bohemian Rhapsody"), (102, "Képzeld el")] {
        db.add_track(&NewTrack { id, title, artist: "Valaki", location: ":iPod_Control:Music:F00:A.mp3", media_type: 1, ..Default::default() }).unwrap();
    }
    assert!(db.add_to_playlist(0x91, &[102]));
    db.to_bytes().unwrap()
}

fn expected(bytes: &[u8]) -> Expected {
    Expected { tracks: Library::read(bytes).unwrap().tracks.len(), masters: Database::parse(bytes).unwrap().master_count(), warnings: 0 }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("mixtape-core-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reads_what_was_put_in() {
    let bytes = database();
    assert_eq!(Database::parse(&bytes).unwrap().to_bytes().unwrap(), bytes);
    let lib = Library::read(&bytes).unwrap();
    assert_eq!(lib.warnings, [""; 0]);
    assert_eq!(lib.tracks[1].title.as_deref(), Some("Képzeld el"));
    let lists: Vec<_> = lib.playlists.iter().map(|p| (p.name.as_str(), p.is_master, p.tracks.clone())).collect();
    assert_eq!(lists, [("iPod", true, vec![101, 102]), ("Favourites", false, vec![102])]);
}

#[test]
fn an_order_by_hand_counts() {
    let mut db = Database::parse(&database()).unwrap();
    let pid = db.create_playlist("Új").unwrap();
    db.add_to_playlist(pid, &[101, 102]);
    let mut bytes = db.to_bytes().unwrap();
    // Sorted by a column in iTunes.
    let lists: Vec<usize> = (0..bytes.len() - 0x30).filter(|i| bytes[*i..].starts_with(b"mhyp") && bytes[i + 0x1C..i + 0x24] == pid.to_le_bytes()).collect();
    lists.iter().for_each(|i| bytes[i + 0x2C] = 5);
    let mut db = Database::parse(&bytes).unwrap();
    db.reorder_playlist(pid, &[102, 101]);
    let sorted = |db: &Database| { let b = db.to_bytes().unwrap(); lists.iter().map(|i| b[i + 0x2C]).collect::<Vec<_>>() };
    assert!(!lists.is_empty() && sorted(&db).iter().all(|n| *n == 5));
    db.sort_by_hand(pid);
    db.sort_by_hand(1);
    assert!(sorted(&db).iter().all(|n| *n == 1));
    assert_eq!(Library::read(&db.to_bytes().unwrap()).unwrap().playlists.last().unwrap().tracks, [102, 101]);
}

#[test]
fn the_master_playlist_is_never_edited() {
    let bytes = database();
    let mut db = Database::parse(&bytes).unwrap();
    assert!(!db.rename_playlist(0x90, "x") && !db.remove_playlist(0x90) && !db.set_playlist(0x90, &[]) && !db.reorder_playlist(0x90, &[102]));
    assert!(!db.remove_from_playlist(0x90, &HashSet::from([101])) && !db.add_to_playlist(0x90, &[7]) && !db.remove_playlist(0));
    assert_eq!(db.to_bytes().unwrap(), bytes);
    let pid = db.create_playlist("Új").unwrap();
    assert!(pid != 0 && db.remove_playlist(pid));
    assert_eq!(db.to_bytes().unwrap(), bytes);
}

#[test]
fn a_save_keeps_the_first_and_the_last_one() {
    let folder = Folder::new("save");
    let (path, first) = (folder.file("iTunesDB"), database());
    fs::write(&path, &first).unwrap();
    let mut db = Database::parse(&first).unwrap();
    let mut versions = vec![first];
    for title in ["Egy", "Kettő"] {
        assert!(db.edit_track(101, &TrackEdit { title: Some(title), ..Default::default() }));
        let bytes = db.to_bytes().unwrap();
        safe_write::write(&path, &bytes, None, expected(&bytes)).unwrap();
        versions.push(bytes);
    }
    let there = |name| fs::read(folder.file(name)).unwrap();
    assert!(there("iTunesDB") == versions[2] && there("iTunesDB.bak") == versions[1] && there("iTunesDB.original") == versions[0]);
    assert!(!folder.file("iTunesDB.tmp").exists());
}

#[test]
fn a_bad_one_never_stays() {
    let folder = Folder::new("bad");
    let (path, good) = (folder.file("iTunesDB"), database());
    let ok = expected(&good);
    let mut cut = good.clone();
    cut.truncate(good.len() - 40);
    let mut no_master = good.clone();
    let last = no_master.windows(4).rposition(|w| w == b"mhyp").unwrap();
    let master = no_master[..last].windows(4).rposition(|w| w == b"mhyp").unwrap();
    no_master[master + 0x14] = 0; // only in the second copy, which the list of playlists doesn't show
    assert_eq!(Library::read(&no_master).unwrap().warnings.len(), 0);
    let bad = [
        ("another number of songs", good.clone(), Expected { tracks: 3, ..ok }),
        ("cut short", cut, ok),
        ("one master lost", no_master, ok),
        ("not a database", b"hello".to_vec(), ok),
    ];
    for (what, bytes, expected) in &bad {
        fs::write(&path, &good).unwrap();
        assert!(matches!(safe_write::write(&path, bytes, None, *expected), Err(Error::NotVerified(_) | Error::Damaged(_))), "{what}");
        assert!(fs::read(&path).unwrap() == good, "{what}: the earlier one is not back");
        fs::remove_file(&path).unwrap();
        assert!(safe_write::write(&path, bytes, None, *expected).is_err() && !path.exists(), "{what}: left where there was none");
    }
}

#[test]
fn a_locked_database_is_left_alone() {
    let folder = Folder::new("locked");
    let (path, good) = (folder.file("iTunesDB"), database());
    fs::write(&path, &good).unwrap();
    let mut readonly = fs::metadata(&path).unwrap().permissions();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly.clone()).unwrap();
    let mut db = Database::parse(&good).unwrap();
    db.edit_track(101, &TrackEdit { title: Some("x"), ..Default::default() });
    let bytes = db.to_bytes().unwrap();
    let result = safe_write::write(&path, &bytes, None, expected(&bytes));
    let there = fs::read(&path).unwrap();
    assert!(if result.is_ok() { there == bytes } else { there == good }, "{result:?}");
    for file in fs::read_dir(&folder.0).unwrap() {
        #[allow(clippy::permissions_set_readonly_false)]
        readonly.set_readonly(false);
        fs::set_permissions(file.unwrap().path(), readonly.clone()).unwrap();
    }
}

#[test]
fn plays_are_added_once_or_not_at_all() {
    let mut db = Database::parse(&database()).unwrap();
    let entries = [Entry { plays: 3, last: 0, rating: 0 }, Entry { plays: 0, last: 0, rating: 80 }];
    assert!(play_counts::fold(&entries, &mut db).unwrap());
    let lib = Library::read(&db.to_bytes().unwrap()).unwrap();
    assert_eq!([(lib.tracks[0].play_count, lib.tracks[0].rating), (lib.tracks[1].play_count, lib.tracks[1].rating)], [(3, 0), (0, 80)]);
    // When it was heard last stays the latest; a clock that can't be right says nothing.
    let last = |db: &Database| Library::read(&db.to_bytes().unwrap()).unwrap().tracks[0].last_played;
    let day = crate::mac_time::from_unix(1_700_000_000);
    let file = |times: [u32; 2]| {
        let mut f = b"mhdp".to_vec();
        [16, 16, 2].map(u32::to_le_bytes).iter().chain(times.iter().flat_map(|t| [1, *t, 0, 0]).map(u32::to_le_bytes).collect::<Vec<_>>().iter()).for_each(|b| f.extend(b));
        play_counts::parse(&f).unwrap()
    };
    for (time, is) in [(day, day), (day - 5, day), (0, day), (day + 9, day + 9), (u32::MAX, day + 9), (1000, day + 9)] {
        let entries = file([time, 0]);
        let mut library = Library::read(&db.to_bytes().unwrap()).unwrap();
        play_counts::show(&entries, &db, &mut library);
        assert!(play_counts::fold(&entries, &mut db).unwrap());
        assert_eq!((last(&db), library.tracks[0].last_played, library.tracks[1].last_played), (is, is, 0));
    }
    // The iPod was pulled out before the file went: the same plays aren't added again, but one from a second later is.
    let plays = |entries: &[Entry], db: &mut Database| {
        let mut library = Library::read(&db.to_bytes().unwrap()).unwrap();
        play_counts::show(entries, db, &mut library);
        assert!(play_counts::fold(entries, db).unwrap());
        let now = Library::read(&db.to_bytes().unwrap()).unwrap().tracks[0].play_count;
        assert_eq!(library.tracks[0].play_count, now);
        now
    };
    let first = |last: u32| [Entry { plays: 2, last, rating: 0 }, Entry { plays: 0, last: 0, rating: 60 }];
    let was = plays(&first(day + 20), &mut db);
    assert_eq!([day + 20, day + 21, 0, 0, day + 21].map(|t| plays(&first(t), &mut db) - was), [0, 2, 4, 6, 6]);
    let before = db.to_bytes().unwrap();
    assert!(!play_counts::fold(&entries[..1], &mut db).unwrap(), "a file for another number of songs");
    assert!(!play_counts::fold(&[Entry::default(); 2], &mut db).unwrap(), "nothing in it");
    assert_eq!(db.to_bytes().unwrap(), before);
}

/// An old iPod's song header with no room for a play count: nothing may be folded, or the plays would be lost.
#[test]
fn plays_without_room_stay_in_their_file() {
    let bytes = database();
    let at = bytes.windows(4).rposition(|w| w == b"mhit").unwrap();
    let mut short = bytes.clone();
    // The second song's header ends at 0x40; what follows it is no mhod, which is fine: it has none now.
    put_u32(&mut short, at + 4, 0x40).unwrap();
    put_u32(&mut short, at + 0x0C, 0).unwrap();
    let mut db = Database::parse(&short).unwrap();
    assert!(!play_counts::fold(&[Entry { plays: 1, last: 0, rating: 0 }, Entry { plays: 1, last: 0, rating: 0 }], &mut db).unwrap());
    assert_eq!(db.to_bytes().unwrap(), short);
}

#[test]
fn a_chunk_without_length_ends_the_list() {
    let mut bytes = database();
    let at = bytes.windows(4).rposition(|w| w == b"mhit").unwrap();
    bytes[at + 4..at + 12].fill(0);
    bytes[at - 1] = 0;
    let lib = Library::read(&bytes).unwrap();
    assert_eq!((lib.tracks.len(), lib.warnings.len()), (1, 1));
}

#[test]
fn only_what_can_be_signed_is() {
    let mut bytes = database();
    let before = bytes.clone();
    for (scheme, guid) in [(Scheme::Hash72, None), (Scheme::HashAb, None), (Scheme::Unknown, None), (Scheme::Hash58, None), (Scheme::Hash58, Some("0x1234"))] {
        assert!(matches!(sign::sign(&mut bytes, scheme, guid), Err(Error::CantSign(_))));
    }
    sign::sign(&mut bytes, Scheme::None, None).unwrap();
    assert_eq!(bytes, before);
    assert_eq!(sign::matches(&bytes, "000A270012345678"), None);
    sign::sign(&mut bytes, Scheme::Hash58, Some(" 0x000A270012345678 ")).unwrap();
    assert_eq!(sign::matches(&bytes, "000a270012345678"), Some(true));
    assert_eq!(sign::matches(&bytes, "000A270012345679"), Some(false));
    let short = database_with(0x68);
    let mut signed = short.clone();
    assert!(sign::sign(&mut signed, Scheme::Hash58, Some("000A270012345678")).is_err() && signed == short, "no room in the header");
    assert_ne!(hash58::compute([0; 8], &bytes), hash58::compute([2; 8], &bytes));
}

#[test]
fn times() {
    assert_eq!(mac_time::to_unix(0), None);
    assert_eq!(mac_time::to_unix(mac_time::from_unix(1_800_000_000)), Some(1_800_000_000));
    assert_eq!((mac_time::from_unix(-3_000_000_000), mac_time::from_unix(i64::MAX)), (0, 0));
}

/// A folder like an iPod, with this in its SysInfo.
fn ipod(folder: &Folder, info: &str, db: &[u8]) -> PathBuf {
    let root = folder.file("ipod");
    for name in ["iPod_Control/Device", "iPod_Control/iTunes", "iPod_Control/Artwork", ".rockbox"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    fs::write(root.join("iPod_Control/Device/SysInfo"), info).unwrap();
    fs::write(root.join("iPod_Control/iTunes/iTunesDB"), db).unwrap();
    root
}

#[test]
fn which_ipod_it_is() {
    let folder = Folder::new("device");
    let mut db = database();
    let guid = "000A270013579BDF";
    sign::sign(&mut db, Scheme::Hash58, Some(guid)).unwrap();
    let root = ipod(&folder, &format!("ModelNumStr: xMB562LL/A\nFirewireGuid: 0x{guid}\npszSerialNumber: X1\n"), &db);
    let d = Device::find(&root, 0).unwrap();
    assert_eq!((d.generation, d.model, d.scheme, d.signature_matches), (Generation::Classic2, Some("iPod classic (120 GB)"), Scheme::Hash58, Some(true)));
    assert_eq!((d.guid.as_deref(), d.serial.as_deref()), (Some(guid), Some("X1")));
    assert!(Device::find(&folder.0, 0).is_none() && d.database().is_file());
    // By its number alone.
    for (number, generation) in [("MA446LL/A", Generation::Video), ("M9282", Generation::Fourth), ("xB261", Generation::Nano3), ("MB598", Generation::Nano4), ("MB147", Generation::Classic1), ("MC027", Generation::Nano5), ("M8541", Generation::Unknown)] {
        let root = ipod(&folder, &format!("ModelNumStr: {number}\n"), &database());
        assert_eq!(Device::find(&root, 0).unwrap().generation, generation, "{number}");
    }

    // Without a word about itself: by its pictures, and the nano 3 from the classic by its size.
    let root = ipod(&folder, "", &database());
    fs::write(root.join("iPod_Control/Artwork/F1061_1.ithmb"), "").unwrap();
    let kind = |bytes| Device::find(&root, bytes).map(|d| (d.generation, d.known_by.unwrap(), d.scheme)).unwrap();
    assert_eq!(kind(8_000_000_000), (Generation::Nano3, "photo formats", Scheme::None)); // its database isn't signed
    assert_eq!(kind(120_000_000_000).0, Generation::Classic1);

    // Where files are; and nothing outside the iPod.
    assert_eq!(d.file(":iPod_Control:Music:F00:Á.mp3"), Some(root.join("iPod_Control").join("Music").join("F00").join("Á.mp3")));
    assert!([":iPod_Control:..:..:x", "", ":a:b/../c", "::", ":C\\x"].iter().all(|l| d.file(l).is_none()));

    assert_eq!(System::find(&root).name(), None);
    fs::write(root.join(".rockbox/rockbox.ipod"), b"\0\0\0\0EncoreOS\0about\0Encore OS\x002.x\0Encore OS\x000.10.13\0Encore OS\0").unwrap();
    assert_eq!(System::find(&root).name().as_deref(), Some("Encore OS 0.10.13"));
}

#[test]
fn property_lists_cut_off_anywhere_do_no_harm() {
    let xml = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><!-- <key>no</key> --><key>Formats</key><array><dict><key>FamilyID</key><integer>9</integer></dict></array><key>FamilyID</key><integer>6</integer><key>On</key><true/><key>Empty</key><dict/><key>Name</key><string>a &amp;lt; b</string></dict></plist>";
    let values = sysinfo::plist(xml.as_bytes()).unwrap();
    let mut all: Vec<_> = values.iter().map(|(k, v)| format!("{k}={v}")).collect();
    all.sort();
    assert_eq!(all, ["familyid=6", "name=a &lt; b", "on=1"]);
    assert!((0..xml.find("</dict></plist>").unwrap()).all(|n| sysinfo::plist(&xml.as_bytes()[..n]).is_none()));

    // {"FamilyID": 6, "Ő": "é"}, binary.
    let mut b = b"bplist00\xd2\x01\x02\x03\x04\x58FamilyID\x61\x01\x50\x10\x06\x61\x00\xe9".to_vec();
    b.extend([8, 13, 22, 25, 27]);
    b.extend([0, 0, 0, 0, 0, 0, 1, 1]);
    b.extend([5u64, 0, 30].iter().flat_map(|n| n.to_be_bytes()));
    let values = sysinfo::plist(&b).unwrap();
    assert!(values["familyid"] == "6" && values["Ő"] == "é", "{values:?}");
    for at in 0..b.len() {
        let _ = sysinfo::plist(&b[..at]);
        for value in [0, 1, 0x1F, 0x5F, 0x6F, 0xDF, 0xFF] {
            let mut bad = b.clone();
            bad[at] = value;
            let _ = sysinfo::plist(&bad); // no panic is all
        }
    }
}

#[test]
fn songs_are_put_onto_an_ipod() {
    let folder = Folder::new("put");
    let guid = "000A270013579BDF";
    let mut db = database();
    sign::sign(&mut db, Scheme::Hash58, Some(guid)).unwrap();
    let info = format!("ModelNumStr: xMB562LL/A\nFirewireGuid: 0x{guid}\n");
    let root = ipod(&folder, &info, &db);
    let (list, counts, music) = (root.join("iPod_Control/iTunes/iTunesDB"), root.join("iPod_Control/iTunes/Play Counts"), root.join("iPod_Control/Music"));
    for (name, files) in [("F00", 2), ("F01", 1), ("Fxx", 0)] {
        fs::create_dir_all(music.join(name)).unwrap();
        (0..files).for_each(|i| fs::write(music.join(name).join(format!("{i}.mp3")), "x").unwrap());
    }
    let before = Library::read(&db).unwrap();
    // Every song was played three times on the iPod since.
    let played: Vec<u8> = [0x7064_686Du32, 0x60, 16, before.tracks.len() as u32].into_iter().chain([0; 20]).chain((0..before.tracks.len()).flat_map(|_| [3, 0, 0, 80])).flat_map(u32::to_le_bytes).collect();
    fs::write(&counts, &played).unwrap();
    let (one, two) = (folder.file("One.MP3"), folder.file("two.m4a"));
    fs::write(&one, vec![7; 600_000]).unwrap();
    fs::write(&two, "music").unwrap();
    let files = || walk(&music);
    let old = files();

    let song = Song { title: "Őszi séta".into(), artist: "A".into(), album: "B".into(), album_artist: "Various".into(), genre: "Pop".into(), composer: "C".into(), year: 1999, track_number: 3, total_tracks: 9, disc_number: 2, total_discs: 2,
        length_ms: 1234, bitrate: 256, sample_rate: 44100, kind: put::MP3, has_lyrics: true, film: false };
    let open = || Writer::open(Device::find(&root, 0).unwrap());
    let mut writer = open().unwrap();
    writer.add(&one, &song, &|| true, &mut drop).unwrap();
    writer.add(&two, &Song { title: "two".into(), kind: put::AAC, ..Song::default() }, &|| true, &mut drop).unwrap();
    assert_eq!(fs::read(&list).unwrap(), db, "nothing is listed before it is saved");
    // One that isn't there, an empty one, and one that is stopped halfway: they leave nothing behind.
    let there = files().len();
    fs::write(folder.file("empty.mp3"), "").unwrap();
    let asked = std::cell::Cell::new(0);
    let twice = || asked.replace(asked.get() + 1) < 2;
    assert!(writer.add(&folder.file("none.mp3"), &song, &|| true, &mut drop).is_err() && writer.add(&folder.file("empty.mp3"), &song, &|| true, &mut drop).is_err());
    // Where it was going to be is known before anything is in it.
    let mut begun = vec![];
    assert!(matches!(writer.add(&one, &song, &twice, &mut |p| begun.push(p)), Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::Interrupted));
    assert!(begun.len() == 1 && begun[0].0.starts_with(":iPod_Control:Music:F0") && begun[0].1 == 0);
    assert_eq!((files().len(), there), (old.len() + 2, old.len() + 2));
    assert_eq!(writer.save().unwrap(), Saved { added: 2, ..Saved::default() });

    let bytes = fs::read(&list).unwrap();
    assert_eq!(sign::matches(&bytes, guid), Some(true));
    let after = Library::read(&bytes).unwrap();
    assert!(after.warnings.is_empty() && after.tracks.len() == before.tracks.len() + 2 && !counts.exists());
    for (a, b) in after.tracks.iter().zip(&before.tracks) {
        assert_eq!((a.id, &a.title, a.play_count, a.rating), (b.id, &b.title, b.play_count + 3, 80), "played on the iPod, though songs were added");
    }
    let new = &after.tracks[before.tracks.len()];
    let text = |s: &Option<String>| s.clone().unwrap_or_default();
    assert_eq!([text(&new.title), text(&new.artist), text(&new.album), text(&new.album_artist), text(&new.genre), text(&new.composer)], ["Őszi séta", "A", "B", "Various", "Pop", "C"]);
    assert_eq!((new.year, new.track_number, new.disc_number, new.total_discs, new.length_ms, new.file_size, new.sample_rate, new.has_lyrics), (1999, 3, 2, 2, 1234, 600_000, 44100, true));
    let location = text(&new.location);
    assert!(location.starts_with(":iPod_Control:Music:F01:ipcm") && location.ends_with(".mp3"), "{location}: the emptiest folder, a small ending");
    assert_eq!(fs::read(Device::find(&root, 0).unwrap().file(&location).unwrap()).unwrap(), fs::read(&one).unwrap());
    let master = after.playlists.iter().find(|p| p.is_master).unwrap();
    assert!(after.tracks[before.tracks.len()..].iter().all(|t| master.tracks.contains(&t.id) && t.dbid != 0));
    // The copy is the list as it was, but it says what was noted on the iPod: nothing else does any more.
    let kept = fs::read(list.with_file_name("iTunesDB.bak")).unwrap();
    let copy = Library::read(&kept).unwrap();
    assert!(sign::matches(&kept, guid) == Some(true) && copy.tracks.len() == before.tracks.len());
    assert!(copy.tracks.iter().zip(&before.tracks).all(|(a, b)| (a.id, &a.title, a.play_count, a.rating) == (b.id, &b.title, b.play_count + 3, 80)));

    // Left over from a time when it was pulled out: only what we made, and only if it isn't listed.
    fs::write(music.join("F00/ipcm1.mp3"), "left").unwrap();
    fs::write(music.join("F00/ipcm2.mp3"), "another size").unwrap();
    fs::write(music.join("F00/ipcm3.mp3"), "part of on").unwrap();
    let left = |l: &str, n| (format!(":iPod_Control:Music:{l}"), n);
    // Pulled out again meanwhile: then all of them seem to be gone, but aren't.
    let (writer, away) = (open().unwrap(), root.join("pulled out"));
    fs::rename(root.join("iPod_Control"), &away).unwrap();
    assert_eq!(writer.clean(vec![left("F00:ipcm1.mp3", 4), left("F00:ipcm3.mp3", 0)]).len(), 2);
    fs::rename(&away, root.join("iPod_Control")).unwrap();
    let all = [left("F00:ipcm3.mp3", 0), (location.clone(), 0), left("F00:ipcm1.mp3", 4), left("F00:ipcm2.mp3", 4), left("F00:none.mp3", 4), (location.clone(), 600_000), (":iPod_Control:iTunes:iTunesDB".into(), bytes.len() as u32), left("..:iTunes:iTunesDB", bytes.len() as u32)];
    assert_eq!((open().unwrap().clean(all.to_vec()), files().len()), (vec![], there + 1));
    assert!(list.exists() && music.join("F00/ipcm2.mp3").exists());

    // Given up, or the list was changed by somebody else: all is as it was.
    let old = files();
    let mut writer = open().unwrap();
    writer.add(&one, &song, &|| true, &mut drop).unwrap();
    drop(writer);
    assert_eq!(files(), old);
    let mut writer = open().unwrap();
    writer.add(&one, &song, &|| true, &mut drop).unwrap();
    fs::write(&list, &db).unwrap();
    assert!(matches!(writer.save(), Err(Error::Refused(_))) && files() == old && fs::read(&list).unwrap() == db);

    // Changes alone: the plays that were counted go in with them, and nothing is written when nothing is different.
    let now = || fs::read(&list).unwrap();
    assert_eq!((open().unwrap().save().unwrap(), now() == db), (Saved::default(), true));
    fs::write(&counts, &played).unwrap();
    let mut writer = open().unwrap();
    let first = before.tracks[0].id;
    assert!(writer.database().edit_track(first, &TrackEdit { title: Some("Más"), rating: Some(100), ..TrackEdit::default() }));
    let pid = writer.database().create_playlist("Új").unwrap();
    assert!(writer.database().add_to_playlist(pid, &[first]));
    assert_eq!(writer.save().unwrap(), Saved::default());
    let after = Library::read(&now()).unwrap();
    assert_eq!((after.tracks[0].title.as_deref(), after.tracks[0].rating, after.tracks[0].play_count, counts.exists()), (Some("Más"), 100, before.tracks[0].play_count + 3, false));
    assert!(after.tracks[1..].iter().zip(&before.tracks[1..]).all(|(a, b)| a.play_count == b.play_count + 3 && a.title == b.title) && sign::matches(&now(), guid) == Some(true));
    let new = after.playlists.iter().find(|p| p.pid == pid).unwrap();
    assert_eq!((new.name.as_str(), &new.tracks, new.is_smart, after.playlists.len()), ("Új", &vec![first], false, before.playlists.len() + 1));

    // Those that are never written to.
    let refused = || matches!(open(), Err(Error::Refused(_)));
    assert!(!refused());
    fs::write(root.join(".rockbox/rockbox.ipod"), b"EncoreOS").unwrap();
    assert!(refused());
    fs::remove_file(root.join(".rockbox/rockbox.ipod")).unwrap();
    for (info, db) in [(info.replace("1357", "1358"), db.clone()), (info.replace("B562", "C027"), db.clone()), ("ModelNumStr: xMB562LL/A".into(), database()), (String::new(), database()), ("ModelNumStr: M9807".into(), vec![]), ("ModelNumStr: M9807".into(), db[..db.len() - 40].to_vec())] {
        fs::write(root.join("iPod_Control/Device/SysInfo"), &info).unwrap();
        fs::write(&list, &db).unwrap();
        assert!(open().is_err(), "{info}");
    }
    fs::write(&list, database()).unwrap();
    assert!(!refused(), "a mini, unsigned");
    fs::remove_file(&list).unwrap();
    assert!(refused());
}

#[test]
fn songs_are_deleted_from_an_ipod() {
    let folder = Folder::new("delete");
    let db = sample::database(6);
    let root = ipod(&folder, "ModelNumStr: M9807\n", &db);
    let (list, counts, music) = (root.join("iPod_Control/iTunes/iTunesDB"), root.join("iPod_Control/iTunes/Play Counts"), root.join("iPod_Control/Music"));
    let open = || Writer::open(Device::find(&root, 0).unwrap()).unwrap();
    let read = || Library::read(&fs::read(&list).unwrap()).unwrap();
    let files = || walk(&music).iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
    fs::create_dir_all(music.join("F00")).unwrap();
    (1..=6).filter(|i| *i != 4).for_each(|i| fs::write(music.join(format!("F00/{i}.mp3")), "x".repeat(i)).unwrap());
    // To an iPod's drive big and small letters are the same, but not to every folder a test is run in.
    let otherwise = if cfg!(windows) { [":IPOD_CONTROL:Music:f00:2.MP3", ":IPOD_control:Music:F00:3.mp3"] } else { [":iPod_Control:Music:F00:2.mp3", ":iPod_Control:Music:F00:3.mp3"] };
    // The third has the file of the second, under another spelling; the fifth is outside of where songs are.
    let mut writer = open();
    let pid = writer.database().create_playlist("Lista").unwrap();
    writer.database().add_to_playlist(pid, &[106, 102, 101, 103]);
    writer.save().unwrap();
    let mut bytes = fs::read(&list).unwrap();
    let text = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
    let mut put = |from: &str, to: &str| {
        let (from, to) = (text(from), text(to));
        let at = bytes.windows(from.len()).position(|w| w == from).unwrap();
        bytes[at..at + to.len()].copy_from_slice(&to);
    };
    put(":iPod_Control:Music:F00:3.mp3", otherwise[0]);
    put(":iPod_Control:Music:F00:5.mp3", ":iPod_Control:Other:F00:5.mp3");
    fs::write(&list, &bytes).unwrap();
    fs::create_dir_all(root.join("iPod_Control/Other/F00")).unwrap();
    fs::write(root.join("iPod_Control/Other/F00/5.mp3"), "5").unwrap();
    // The last was played on the iPod: by place, so it must be counted before any goes.
    fs::write(&counts, [0x7064_686Du32, 0x60, 16, 6].into_iter().chain([0; 20]).chain((0..6).flat_map(|i| [4 * (i == 5) as u32, 0, 0, 0])).flat_map(u32::to_le_bytes).collect::<Vec<_>>()).unwrap();

    let of = |ids: &[u32]| ids.iter().copied().collect();
    let placed = |i: u32| (format!(":iPod_Control:Music:F00:{i}.mp3"), i);
    // Two with the same number: the other one would go as well.
    let second = (0..bytes.len()).filter(|i| bytes[*i..].starts_with(b"mhit")).nth(1).unwrap();
    let mut doubled = bytes.clone();
    put_u32(&mut doubled[second..], 0x10, 101).unwrap();
    fs::write(&list, &doubled).unwrap();
    assert!(matches!(open().remove(&of(&[101])), Err(Error::Refused(_))) && files().len() == 5);
    fs::write(&list, &bytes).unwrap();
    // Not saved: nothing has happened.
    assert_eq!(open().remove(&of(&[101])).unwrap(), [placed(1)]);
    assert_eq!((fs::read(&list).unwrap() == bytes, files().len()), (true, 5));
    // A file that another song has too, one that isn't there, one that isn't ours to delete.
    let mut writer = open();
    assert_eq!(writer.remove(&of(&[101, 102, 104, 105])).unwrap(), [placed(1)]);
    assert_eq!(files().len(), 5, "first the list");
    assert_eq!(writer.save().unwrap(), Saved::default());
    let now = read();
    assert_eq!((now.tracks.iter().map(|t| t.id).collect::<Vec<_>>(), files(), counts.exists()), (vec![103, 106], ["2", "3", "5", "6"].map(|n| format!("{n}.mp3")).to_vec(), false));
    assert_eq!((now.tracks[1].play_count, root.join("iPod_Control/Other/F00/5.mp3").exists(), now.warnings.len()), (4, true, 0));
    let lists = |l: &Library| l.playlists.iter().map(|p| (p.is_master, p.tracks.clone())).collect::<Vec<_>>();
    assert_eq!(lists(&now), [(true, vec![103, 106]), (false, vec![106, 103])]);
    // Now it has the file alone; a read-only one goes too, and one that is open does as soon as it is closed.
    let six = music.join("F00/6.mp3");
    let mut may = fs::metadata(&six).unwrap().permissions();
    may.set_readonly(true);
    fs::set_permissions(&six, may).unwrap();
    let playing = fs::File::open(music.join("F00/2.mp3")).unwrap();
    let mut writer = open();
    assert_eq!(writer.remove(&of(&[103, 106])).unwrap().len(), 2);
    assert_eq!(writer.save().unwrap(), Saved::default());
    drop(playing);
    assert_eq!((files(), read().tracks.len(), lists(&read())), (vec!["3.mp3".into(), "5.mp3".into()], 0, vec![(true, vec![]), (false, vec![])]));

    // Pulled out before the files were deleted: the note does it, but not to what is listed, or is another file.
    fs::write(&list, &bytes).unwrap();
    assert_eq!(open().clean(vec![placed(2), (":iPod_Control:Music:F00:5.mp3".into(), 4), (otherwise[1].into(), 3)]), []);
    assert_eq!((files(), open().identity()), (vec!["5.mp3".to_string()], "90".to_string()));
    // One that can't be deleted waits for the next time. Only Windows lets a program hold a file like that.
    #[cfg(windows)]
    {
        fs::write(music.join("F00/1.mp3"), "x").unwrap();
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(fs::File::options().read(true), 1).open(music.join("F00/1.mp3")).unwrap();
        let mut writer = open();
        writer.remove(&of(&[101])).unwrap();
        assert_eq!(writer.save().unwrap(), Saved { left: 1, ..Saved::default() });
        assert_eq!(open().clean(vec![placed(1)]), [placed(1)]);
        drop(held);
        assert_eq!((open().clean(vec![placed(1)]), files().len()), (vec![], 1));
    }
}

#[test]
fn what_goes_by_place_in_the_list() {
    let folder = Folder::new("places");
    let mut db = Database::parse(&sample::database(6)).unwrap();
    // iTunes' own sorting is in every copy of the master playlist.
    let sorted = |p: &[u8]| (p[0x14] != 0).then(|| order::tests::with_lists(p, &[(3, &[5, 4, 3, 2, 1, 0], &[('S', 0, 6)])]));
    db.each_prefix(sorted);
    let bytes = db.to_bytes().unwrap();
    let root = ipod(&folder, "ModelNumStr: M9807\n", &bytes);
    let itunes = root.join("iPod_Control/iTunes");
    let open = || Writer::open(Device::find(&root, 0).unwrap()).unwrap();
    let read = || Library::read(&fs::read(itunes.join("iTunesDB")).unwrap()).unwrap();
    let indexes = || {
        let found = std::cell::RefCell::new(vec![]);
        Database::parse(&fs::read(itunes.join("iTunesDB")).unwrap()).unwrap().each_prefix(|p| {
            found.borrow_mut().extend(order::tests::lists(p));
            None
        });
        found.into_inner()
    };
    let numbers = |all: &[u32]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let on_the_go = |places: &[u32]| [&b"mhpo"[..], &numbers(&[0x14, 4, places.len() as u32, 77]), &numbers(places)].concat();
    // Lists made on the iPod, one of them only of a song that goes.
    fs::write(itunes.join("OTGPlaylistInfo"), on_the_go(&[4, 1, 0])).unwrap();
    fs::write(itunes.join("otgplaylistinfo_1"), on_the_go(&[1])).unwrap();
    fs::write(itunes.join("OTGPlaylistInfo_2"), "not one").unwrap();
    fs::write(itunes.join("OTGPlaylistInfo_10"), on_the_go(&[5])).unwrap();
    let counts = |songs: u32| [&b"mhdp"[..], &numbers(&[0x60, 16, songs]), &[0; 80], &numbers(&vec![3; songs as usize * 4])].concat();
    // Nothing changed: nothing is written, all of it waits.
    assert_eq!((open().save().unwrap(), itunes.join("OTGPlaylistInfo").exists(), read().playlists.len()), (Saved::default(), true, 1));

    let mut writer = open();
    writer.remove(&[102].into()).unwrap();
    writer.save().unwrap();
    let now = read();
    assert_eq!((now.tracks.len(), now.warnings.len()), (5, 0));
    let lists: Vec<_> = now.playlists.iter().filter(|p| !p.is_master).map(|p| (p.name.as_str(), p.tracks.clone())).collect();
    assert_eq!(lists, [("On-The-Go 1", vec![105, 101]), ("On-The-Go 2", vec![106])]);
    let left: Vec<_> = walk(&itunes).into_iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).filter(|n| n.to_lowercase().starts_with("otg")).collect();
    assert_eq!(left, ["OTGPlaylistInfo.bak", "OTGPlaylistInfo_10.bak", "OTGPlaylistInfo_2", "otgplaylistinfo_1.bak"]);
    assert_eq!(indexes(), [(52, 3, vec![4, 3, 2, 1, 0]), (53, 3, vec!['S' as u32, 0, 5]), (52, 3, vec![4, 3, 2, 1, 0]), (53, 3, vec!['S' as u32, 0, 5])]);
    // Another list from the iPod gets another name, but the same one isn't made twice; and stars don't change the order.
    fs::write(itunes.join("OTGPlaylistInfo"), on_the_go(&[0])).unwrap();
    fs::write(itunes.join("OTGPlaylistInfo_1"), on_the_go(&[4])).unwrap();
    let rate = |stars: u8| {
        let mut writer = open();
        writer.database().edit_track(101, &TrackEdit { rating: Some(stars * 20), ..Default::default() });
        writer.save().unwrap();
        (read().playlists.len(), read().playlists.last().unwrap().name.clone())
    };
    assert_eq!((rate(4), indexes().len()), ((4, "On-The-Go 3".into()), 4));
    // Those of another state of the list aren't these songs: by a place that isn't there, by the count of plays, or by the
    // time, unless that count is right. Nor is such a count taken for one of these songs, once there are as many.
    let old = |file: &str| fs::File::options().write(true).open(itunes.join(file)).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    for (i, (places, count, is_old, is_ours)) in [(vec![2, 5], None, false, false), (vec![2], Some(6), false, false), (vec![2], None, true, false), (vec![2], Some(5), true, true)].into_iter().enumerate() {
        fs::write(itunes.join("OTGPlaylistInfo"), on_the_go(&places)).unwrap();
        count.iter().for_each(|n| fs::write(itunes.join("Play Counts"), counts(*n)).unwrap());
        if is_old {
            old("OTGPlaylistInfo");
        }
        assert_eq!((rate(i as u8), itunes.join("OTGPlaylistInfo").exists(), itunes.join("Play Counts").exists()), ((4 + is_ours as usize, format!("On-The-Go {}", 3 + is_ours as usize)), false, false), "{i}");
        assert_eq!(fs::read(itunes.join("OTGPlaylistInfo.bak")).unwrap(), on_the_go(&places));
        assert_eq!(read().tracks.iter().map(|t| t.play_count).sum::<u32>(), 15 * is_ours as u32);
    }
    assert_eq!(fs::read(itunes.join("Play Counts.bak")).unwrap(), counts(6));
    // A name does, and a new song would be missing in it.
    let mut writer = open();
    writer.database().edit_track(101, &TrackEdit { title: Some("Zebra"), ..Default::default() });
    writer.save().unwrap();
    assert_eq!((indexes().len(), read().tracks[0].title.as_deref(), read().warnings.len()), (0, Some("Zebra"), 0));
    fs::write(itunes.join("iTunesDB"), &bytes).unwrap();
    let mut db = Database::parse(&bytes).unwrap();
    db.add_track(&NewTrack { id: 107, title: "Új", location: ":x", ..Default::default() }).unwrap();
    fs::write(itunes.join("iTunesDB"), db.to_bytes().unwrap()).unwrap();
    assert_eq!((indexes().len(), read().tracks.len(), read().playlists[0].tracks.len(), read().warnings.len()), (0, 7, 7, 0));
}

#[test]
fn a_podcast_goes_with_its_last_episode() {
    let mut db = Database::parse(&sample::database(4)).unwrap();
    db.create_playlist_as("Podcasts", 0x77).unwrap();
    db.add_to_playlist(0x77, &[101, 102, 103, 104]);
    // The first and the third are made the names of two podcasts, which the ones after them belong to.
    let mut bytes = db.to_bytes().unwrap();
    let start = bytes.windows(4).rposition(|w| w == b"mhyp").unwrap();
    let members: Vec<usize> = (start..bytes.len() - 4).filter(|i| bytes[*i..].starts_with(b"mhip")).collect();
    for (i, at) in members.iter().enumerate() {
        let group = 900 + i as u32 / 2;
        let mut put = |field: usize, value: u32| put_u32(&mut bytes[*at..], field, value).unwrap();
        if i % 2 == 0 {
            put(0x10, 0x100);
            put(0x14, group);
            put(0x18, 0);
        } else {
            put(0x20, group);
        }
    }
    let mut db = Database::parse(&bytes).unwrap();
    assert_eq!((members.len(), db.free_track_id()), (4, Some(902)), "not the number of a podcast");
    assert_eq!((db.remove_tracks(&[102, 0].into()), db.free_track_id()), (1, Some(902)));
    let count = |db: &Database| {
        let bytes = db.to_bytes().unwrap();
        bytes[bytes.windows(4).rposition(|w| w == b"mhyp").unwrap()..].windows(4).filter(|w| *w == b"mhip").count()
    };
    assert_eq!(count(&db), 2);
    db.remove_tracks(&[104].into());
    assert_eq!((count(&db), db.free_track_id()), (0, Some(104)));
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(folder).unwrap().flatten().flat_map(|f| if f.path().is_dir() { walk(&f.path()) } else { vec![f.path()] }).collect();
    all.sort();
    all
}

#[test]
fn what_an_ipod_says_when_it_is_asked() {
    use put::Said;
    let folder = Folder::new("ask");
    let guid = "000A270013579BDF";
    let mut db = database();
    sign::sign(&mut db, Scheme::Hash58, Some(guid)).unwrap();
    let list = |guid: &str| Said::List(format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>FireWireGUID</key><string>{guid}</string><key>FamilyID</key><integer>11</integer><key>DBVersion</key><integer>3</integer></dict></plist>").into_bytes());
    let apple = System::Apple;
    let known = |root: &std::path::Path| Device::find(root, 0).unwrap();
    let files = |root: &std::path::Path| {
        let mut all: Vec<_> = fs::read_dir(root.join("iPod_Control/Device")).unwrap().flatten().map(|f| (f.file_name().into_string().unwrap(), fs::read(f.path()).unwrap())).collect();
        all.sort();
        all
    };

    // It is known what it is, but not its ID; as a whole list, or only the ID.
    let info = "ModelNumStr: xMB562LL/A\n\0\0";
    for said in [list(guid), Said::Guid(guid.into())] {
        let root = ipod(&folder, info, &db);
        let device = known(&root);
        assert!(put::may_know(&device, &apple) && !put::may_know(&device, &System::Rockbox(None)) && put::refusal(&device, &apple).is_some());
        let before = files(&root);
        // Another one's ID, and what says nothing: nothing is written.
        let nonsense = Said::List(b"<plist><dict><key>Fire".to_vec());
        for other in [list("000A270099999999"), Said::Guid("000A270099999999".into()), nonsense, Said::List(vec![])] {
            assert!(matches!(put::introduce(&device, 0, &other), Err(Error::Refused(_))));
        }
        assert_eq!(files(&root), before);
        let now = put::introduce(&device, 0, &said).unwrap();
        assert_eq!((now.guid.as_deref(), now.signature_matches, put::refusal(&now, &apple)), (Some(guid), Some(true), None));
        // As it is found the next time; and there is nothing more to ask.
        let again = known(&root);
        assert!(again.signature_matches == Some(true) && again.model_number.as_deref() == Some("xMB562LL/A") && !put::may_know(&again, &apple));
        let after = files(&root);
        match &said {
            Said::List(list) => assert!(after.len() == 2 && after[0] == before[0] && after[1] == ("SysInfoExtended".into(), list.clone())),
            Said::Guid(_) => assert_eq!(after, [("SysInfo".to_string(), format!("ModelNumStr: xMB562LL/A\nFirewireGuid: 0x{guid}\n").into_bytes())]),
        }
        fs::remove_dir_all(&root).unwrap();
    }

    // One that nothing is known of: the list says that, too.
    let root = ipod(&folder, "", &db);
    let device = known(&root);
    assert!(device.generation == Generation::Unknown && put::may_know(&device, &apple));
    let now = put::introduce(&device, 0, &list(guid)).unwrap();
    assert!(now.generation != Generation::Unknown && now.known_by == Some("FamilyID") && put::refusal(&now, &apple).is_none(), "{now:?}");

    // One that is written to already, and one that can't be in any case, aren't asked.
    for number in ["MA446LL/A", "MC027"] {
        assert!(!put::may_know(&known(&ipod(&folder, &format!("ModelNumStr: {number}\n"), &database())), &apple), "{number}");
    }
}
