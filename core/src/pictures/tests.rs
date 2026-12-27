use super::*;

/// A folder like an iPod, gone at the end.
struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Root {
        let root = std::env::temp_dir().join(format!("mixtape-pictures-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("iPod_Control")).unwrap();
        Root(root)
    }

    fn open(&self) -> Pictures {
        Pictures::open(&self.0, Of::Photos, Video).unwrap()
    }

    fn database(&self) -> PathBuf {
        self.0.join("Photos").join("Photo Database")
    }

    /// The files with pixels, and how long they are.
    fn files(&self) -> Vec<(String, u64)> {
        let mut all: Vec<_> = fs::read_dir(self.0.join("Photos").join("Thumbs")).into_iter().flatten().flatten().map(|f| (f.file_name().into_string().unwrap(), fs::metadata(f.path()).unwrap().len())).collect();
        all.sort();
        all
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A color that 16 bits can say, another one for each number.
fn color(n: u32) -> [u8; 3] {
    crate::artwork::color((n as u16).wrapping_mul(7919).to_le_bytes())
}

fn ready(all: &Pictures, n: u32, width: u32, height: u32) -> Vec<Picture> {
    let one = |s: &Size| {
        let (width, height) = fitted(*s, width, height);
        Picture { width, height, rgb: color(n).repeat((width * height) as usize) }
    };
    all.sizes().iter().map(one).collect()
}

/// These many, the first one with the color of its number.
fn add(all: &mut Pictures, numbers: std::ops::Range<u32>) -> Vec<u32> {
    numbers.map(|n| all.add(&ready(all, n, 400, 300 + n), Whose::Taken(1_700_000_000 + n as i64), 5).unwrap().0).collect()
}

/// Each has its own color yet, in all of its sizes.
fn are_right(all: &Pictures, of: &[(u32, u32)]) {
    assert_eq!(all.list().iter().map(|p| p.id).collect::<Vec<_>>(), of.iter().map(|p| p.0).collect::<Vec<_>>());
    for (id, n) in of {
        for widest in [50, 130, 400] {
            let p = all.picture(*id, widest).unwrap();
            assert!(p.width <= widest && p.rgb.len() == (p.width * p.height * 3) as usize && p.rgb.as_chunks::<3>().0.iter().all(|c| *c == color(*n)), "{id} {widest}");
            let (width, height) = fitted(Size { kind: 0, width: [50, 130, 320][(widest > 50) as usize + (widest > 130) as usize], height: [41, 88, 240][(widest > 50) as usize + (widest > 130) as usize] }, 400, 300 + n);
            assert_eq!((p.width, p.height), (width, height), "{id} {widest}");
        }
    }
}

#[test]
fn photos_come_and_go() {
    let root = Root::new("come");
    let mut all = root.open();
    assert!(all.is_empty() && all.sizes().len() == 3);
    all.save().unwrap();
    assert!(!root.database().exists()); // nothing to say
    let ids = add(&mut all, 0..5);
    assert_eq!(ids, [64, 65, 66, 67, 68]);
    all.save().unwrap();
    let mut all = root.open();
    are_right(&all, &[(64, 0), (65, 1), (66, 2), (67, 3), (68, 4)]);
    assert_eq!(all.list()[2].taken, Some(1_700_000_002));
    let there = fs::read(root.database()).unwrap();
    all.save().unwrap();
    assert!(fs::read(root.database()).unwrap() == there && !root.database().with_extension("bak").exists());

    // The first and the third: what is at the end moves into their places, and nothing more than needed is kept.
    all.remove(&HashSet::from([64, 66]));
    all.save().unwrap();
    are_right(&root.open(), &[(65, 1), (67, 3), (68, 4)]);
    assert_eq!(root.files()[0], ("F1015_1.ithmb".into(), 5 * 130 * 88 * 2));
    all.tidy().unwrap();
    let all = root.open();
    are_right(&all, &[(65, 1), (67, 3), (68, 4)]);
    assert_eq!(root.files(), [("F1015_1.ithmb".into(), 3 * 130 * 88 * 2), ("F1024_1.ithmb".into(), 3 * 320 * 240 * 2), ("F1036_1.ithmb".into(), 3 * 50 * 41 * 2)]);
    // The album of all photos has them, and no number is given twice.
    let album = &all.items(ALBUMS)[0];
    assert_eq!((get_u32(album, 0x10), album.len()), (Some(3), get_u32(album, 8).unwrap() as usize));
    let mut all = all;
    assert_eq!(add(&mut all, 9..10), [69]);
    all.save().unwrap();
    are_right(&root.open(), &[(65, 1), (67, 3), (68, 4), (69, 9)]);
    all.remove(&HashSet::from([65, 67, 68, 69]));
    all.tidy().unwrap();
    assert!(root.files().is_empty() && root.open().is_empty());
}

#[test]
fn what_is_not_saved_was_never_there() {
    let root = Root::new("never");
    add(&mut root.open(), 0..3);
    assert!(root.files().is_empty() && !root.database().exists());
    let mut all = root.open();
    add(&mut all, 0..2);
    all.save().unwrap();
    let (files, database) = (root.files(), fs::read(root.database()).unwrap());
    add(&mut all, 2..6);
    assert_ne!(root.files(), files);
    drop(all);
    assert!(root.files() == files && fs::read(root.database()).unwrap() == database);
    // Saved, but taken back afterwards; the first time nothing at all is left.
    let mut all = root.open();
    add(&mut all, 2..6);
    all.save().unwrap();
    are_right(&root.open(), &[(64, 0), (65, 1), (66, 2), (67, 3), (68, 4), (69, 5)]);
    all.undo();
    assert!(root.files() == files && fs::read(root.database()).unwrap() == database);
    let first = Root::new("first");
    let mut all = first.open();
    add(&mut all, 0..1);
    all.save().unwrap();
    all.undo();
    assert!(first.files().is_empty() && !first.database().exists());
    // Another program was faster.
    let mut all = root.open();
    add(&mut all, 7..8);
    let mut other = root.open();
    other.remove(&HashSet::from([64]));
    other.save().unwrap();
    assert!(matches!(all.save(), Err(Error::Refused(_))));
}

#[test]
fn a_full_file_is_followed_by_another() {
    let root = Root::new("full");
    let mut all = root.open();
    all.longest = 3 * 320 * 240 * 2;
    add(&mut all, 0..4);
    all.save().unwrap();
    all.longest = 3 * 320 * 240 * 2;
    add(&mut all, 4..7);
    all.save().unwrap();
    let large: Vec<_> = root.files().into_iter().filter(|f| f.0.starts_with("F1024")).map(|f| f.1 / (320 * 240 * 2)).collect();
    assert_eq!(large, [3, 3, 1]);
    let mut all = root.open();
    are_right(&all, &(0..7).map(|n| (64 + n, n)).collect::<Vec<_>>());
    // The second file has none left; the others stay where they are.
    all.remove(&HashSet::from([67, 68, 69]));
    all.tidy().unwrap();
    are_right(&root.open(), &[(64, 0), (65, 1), (66, 2), (70, 6)]);
    assert_eq!(root.files().iter().filter(|f| f.0.starts_with("F1024")).map(|f| f.0.as_str()).collect::<Vec<_>>(), ["F1024_1.ithmb", "F1024_3.ithmb"]);
}

#[test]
fn what_others_wrote_stays() {
    let root = Root::new("others");
    let mut all = root.open();
    add(&mut all, 0..3);
    all.save().unwrap();
    // Longer headers, a part that nobody knows, something after a list, and an album of its own.
    let (head, mut sets) = parse(&fs::read(root.database()).unwrap()).unwrap();
    let mut album = header(b"mhba", 0x94);
    set(&mut album, 0x0C, 1);
    (album[0x14], album[0x1E]) = (7, 2);
    let mut album = whole(album, &[text(1, "Nyár")]);
    [65, 66].iter().for_each(|id| put_in(&mut album, *id));
    sets[1].items.push(album.clone());
    sets[1].after = b"after the albums!".to_vec();
    let mut strange = header(b"mhsd", 0x70);
    (strange[0x0C], strange[0x6F]) = (9, 0xAB);
    sets.push(Set { kind: 9, head: strange.clone(), list: vec![], items: vec![], after: b"what is this?".to_vec() });
    let mut long = head.clone();
    long.resize(0xA0, 0x5A);
    set(&mut long, 4, 0xA0);
    let mut all = root.open();
    (all.head, all.sets) = (long, sets);
    let theirs = all.to_bytes().unwrap();
    fs::write(root.database(), &theirs).unwrap();
    let mut all = root.open();
    assert!(all.to_bytes().unwrap() == theirs);
    let new = add(&mut all, 5..6)[0];
    all.remove(&HashSet::from([65]));
    all.save().unwrap();
    let now = fs::read(root.database()).unwrap();
    let has = |part: &[u8]| now.windows(part.len()).any(|w| w == part);
    assert!(now[0x84..0xA0] == [0x5A; 0x1C] && has(b"after the albums!") && has(b"what is this?") && has("Nyár".as_bytes()));
    let all = root.open();
    are_right(&all, &[(64, 0), (66, 2), (new, 5)]);
    // Out of the album as well, and the new one isn't in it.
    let theirs = &all.items(ALBUMS)[1];
    assert_eq!((get_u32(theirs, 0x10), theirs.len()), (Some(1), album.len() - 0x28));
}

#[test]
fn covers_belong_to_songs() {
    let root = Root::new("covers");
    let open = || Pictures::open(&root.0, Of::Songs, Classic1).unwrap();
    let mut all = open();
    for n in 0..4 {
        let ready = ready(&all, n, 500, 500);
        let (id, bytes) = all.add(&ready, Whose::Song(1000 + n as u64), 77).unwrap();
        assert_eq!((id, bytes), (64 + n, 2 * (56 * 56 + 2 * 128 * 128 + 320 * 320)));
    }
    all.save().unwrap();
    let find = |song: u64| crate::artwork::find(&root.0, song, 0).map(|p| (p.width, p.height, [p.rgb[0], p.rgb[1], p.rgb[2]]));
    assert_eq!(find(1002), Some((320, 320, color(2))));
    // Two songs go; one of their covers is shown by another song too.
    let mut all = open();
    all.remove_songs(&HashSet::from([1000, 1002]), &HashSet::from([66]));
    all.tidy().unwrap();
    assert_eq!([1000, 1001, 1002, 1003].map(|s| find(s).map(|p| p.2)), [None, Some(color(1)), Some(color(2)), Some(color(3))]);
    assert_eq!(fs::metadata(root.0.join("iPod_Control/Artwork/F1060_1.ithmb")).unwrap().len(), 3 * 320 * 320 * 2);
    // This one has a row less in the smallest size, as iTunes makes it for some: then new ones have it too.
    let mut all = open();
    all.clear();
    all.sizes[0].height = 55;
    let ready = ready(&all, 3, 500, 500);
    all.add(&ready, Whose::Song(5), 1).unwrap();
    all.save().unwrap();
    assert_eq!(open().sizes()[0], Size { kind: 1061, width: 56, height: 55 });
}

#[test]
fn a_damaged_list_is_left_alone() {
    let root = Root::new("damaged");
    let mut all = root.open();
    add(&mut all, 0..3);
    all.save().unwrap();
    let good = fs::read(root.database()).unwrap();
    let mut all = root.open();
    let mut look = |bytes: &[u8]| {
        // Whatever is taken for right comes back as it was.
        let Ok(parts) = parse(bytes) else { return false };
        (all.head, all.sets) = parts;
        let same = all.to_bytes().unwrap() == bytes;
        let is_known = all.items(PICTURES).iter().all(|i| slots(i).is_some());
        if is_known {
            all.wanted(PHOTOS_VIDEO);
            drop(all.picture(64, 50));
            all.remove(&HashSet::from([64, 65]));
            let _ = all.to_bytes();
        }
        same && is_known
    };
    assert!(look(&good));
    for at in 0..good.len() {
        assert!(!look(&good[..at]));
        for value in [0, 1, 0x7F, 0xFF] {
            let mut bad = good.clone();
            bad[at] = value;
            look(&bad); // no panic, and an end, is all
        }
    }
    let mut bad = good.clone();
    bad[0x84 + 0x60 + 8] = 9; // so many pictures aren't there
    fs::write(root.database(), &bad).unwrap();
    assert!(matches!(Pictures::open(&root.0, Of::Photos, Video), Err(Error::Refused(_))));
    assert!(fs::read(root.database()).unwrap() == bad);
}
