//! What `compare/` can't show: writing to a disk, and what is refused. All in folders of their own under %TEMP%.

use crate::chunk::{header, put_u32, text_mhod};
use crate::device::{Device, Generation, System};
use crate::edit::{Database, NewTrack, TrackEdit};
use crate::play_counts::{self, Entry};
use crate::read::Library;
use crate::safe_write::{self, Expected};
use crate::sign::{self, Scheme};
use crate::{Error, hash58, mac_time, sysinfo};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

/// Two songs, a master playlist and "Favourites" with the second song, in both copies.
fn database() -> Vec<u8> {
    database_with(0xBC)
}

fn database_with(header_len: usize) -> Vec<u8> {
    let mut b = header(b"mhbd", header_len);
    b[0x10] = 0x13;
    b[0x14] = 3;
    for kind in 1..=3u8 {
        let mut set = header(b"mhsd", 0x60);
        set[0x0C] = kind;
        set.extend(header(if kind == 1 { b"mhlt" } else { b"mhlp" }, 0x5C));
        if kind > 1 {
            for (name, master, pid) in [("iPod", 1, 0x90), ("Favourites", 0, 0x91)] {
                let mut list = header(b"mhyp", 0x6C);
                (list[0x0C], list[0x14], list[0x1C], list[0x2C]) = (1, master, pid, 1);
                list.extend(text_mhod(1, name));
                let len = list.len() as u32;
                put_u32(&mut list, 8, len).unwrap();
                set.extend(list);
                set[0x68] += 1;
            }
        }
        let len = set.len() as u32;
        put_u32(&mut set, 8, len).unwrap();
        b.extend(set);
    }
    let mut db = Database::parse(&b).unwrap();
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
        safe_write::write(&path, &bytes, expected(&bytes)).unwrap();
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
        assert!(matches!(safe_write::write(&path, bytes, *expected), Err(Error::NotVerified(_) | Error::Damaged(_))), "{what}");
        assert!(fs::read(&path).unwrap() == good, "{what}: the earlier one is not back");
        fs::remove_file(&path).unwrap();
        assert!(safe_write::write(&path, bytes, *expected).is_err() && !path.exists(), "{what}: left where there was none");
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
    let result = safe_write::write(&path, &bytes, expected(&bytes));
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
    let entries = [Entry { plays: 3, rating: 0 }, Entry { plays: 0, rating: 80 }];
    assert!(play_counts::fold(&entries, &mut db).unwrap());
    let lib = Library::read(&db.to_bytes().unwrap()).unwrap();
    assert_eq!([(lib.tracks[0].play_count, lib.tracks[0].rating), (lib.tracks[1].play_count, lib.tracks[1].rating)], [(3, 0), (0, 80)]);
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
    assert!(!play_counts::fold(&[Entry { plays: 1, rating: 0 }, Entry { plays: 1, rating: 0 }], &mut db).unwrap());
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
