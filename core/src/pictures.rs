//! The pictures an iPod shows, made ready in each size that it needs: covers of songs ("iPod_Control/Artwork/ArtworkDB")
//! and photos ("Photos/Photo Database"). A database says which picture has which sizes, and where in the files
//! "F<kind>_<n>.ithmb" their pixels are. What is there stays as it is, byte for byte; new pixels go to the end of the
//! files. If anything in the database isn't understood, nothing is written at all.

use crate::artwork::Picture;
use crate::chunk::{Reader, get_u32, get_u64, header, put_u32};
use crate::device::Generation::{self, *};
use crate::{Error, Result, mac_time, safe_write, words};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Songs,
    Photos,
}

/// One of the sizes an iPod wants: its number, and how large it is. Two bytes for each pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub kind: u32,
    pub width: u32,
    pub height: u32,
}

const fn size(kind: u32, width: u32, height: u32) -> Size {
    Size { kind, width, height }
}

impl Size {
    fn bytes(self) -> u32 {
        self.width * self.height * 2
    }
}

const PHOTOS_VIDEO: &[Size] = &[size(1036, 50, 41), size(1015, 130, 88), size(1024, 320, 240)];
const PHOTOS_PHOTO: &[Size] = &[size(1009, 42, 30), size(1015, 130, 88)];
const PHOTOS_LATER: &[Size] = &[size(1066, 64, 64), size(1024, 320, 240)];
const COVERS_PHOTO: &[Size] = &[size(1017, 56, 56), size(1016, 140, 140)];
const COVERS_VIDEO: &[Size] = &[size(1028, 100, 100), size(1029, 200, 200)];
const COVERS_NANO: &[Size] = &[size(1031, 42, 42), size(1027, 100, 100)];
const COVERS_CLASSIC: &[Size] = &[size(1061, 56, 56), size(1055, 128, 128), size(1068, 128, 128), size(1060, 320, 320)];
const COVERS_NANO4: &[Size] = &[size(1055, 128, 128), size(1071, 240, 240)];
const COVERS_NANO5: &[Size] = &[size(1078, 80, 80), size(1073, 240, 240)];

/// The sizes this iPod wants; none if it shows no such pictures. The other kinds that iTunes makes are for a television.
pub fn sizes(of: Of, generation: Generation) -> &'static [Size] {
    match (of, generation) {
        (Of::Photos, Video) => PHOTOS_VIDEO,
        (Of::Photos, Photo) => PHOTOS_PHOTO,
        (Of::Photos, Classic1 | Classic2 | Classic3 | Nano1 | Nano2 | Nano3 | Nano4 | Nano5 | Nano6 | Nano7) => PHOTOS_LATER,
        (Of::Songs, Photo) => COVERS_PHOTO,
        (Of::Songs, Video) => COVERS_VIDEO,
        (Of::Songs, Nano1 | Nano2) => COVERS_NANO,
        (Of::Songs, Nano3 | Classic1 | Classic2 | Classic3) => COVERS_CLASSIC,
        (Of::Songs, Nano4) => COVERS_NANO4,
        (Of::Songs, Nano5) => COVERS_NANO5,
        _ => &[],
    }
}

/// Those whose pixels we know how to read.
fn known(of: Of) -> impl Iterator<Item = Size> {
    let all: &[&[Size]] = match of {
        Of::Photos => &[PHOTOS_VIDEO, PHOTOS_PHOTO, PHOTOS_LATER],
        Of::Songs => &[COVERS_PHOTO, COVERS_VIDEO, COVERS_NANO, COVERS_CLASSIC, COVERS_NANO4, COVERS_NANO5],
    };
    all.iter().flat_map(|s| s.iter().copied())
}

/// How large a picture becomes in one of these sizes: whole, and as large as it can be.
pub fn fitted(size: Size, width: u32, height: u32) -> (u32, u32) {
    let by = (size.width as f64 / width.max(1) as f64).min(size.height as f64 / height.max(1) as f64);
    let side = |n: u32, most: u32| ((n as f64 * by).round_ties_even() as u32).clamp(1, most);
    (side(width, size.width), side(height, size.height))
}

/// No file is longer: iTunes begins another one then.
const LONGEST: u64 = 256_000_000;
/// The first number that a picture gets.
const FIRST: u32 = 64;

/// One size of one picture: where it is noted within the picture's own bytes, and where its pixels are.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    noted: usize,
    kind: u32,
    file: u32,
    offset: u32,
    bytes: u32,
    /// Empty columns left and rows above; where the picture ends.
    pad: (u32, u32),
    end: (u32, u32),
}

/// One picture as it is listed, or an album, or a kind of file.
type Item = Vec<u8>;

/// A part of the database: of the three that are known, the items one by one.
struct Set {
    kind: u32,
    /// Its own header, that of the list in it, and what comes after the list.
    head: Vec<u8>,
    list: Vec<u8>,
    items: Vec<Item>,
    after: Vec<u8>,
}

const PICTURES: u32 = 1;
const ALBUMS: u32 = 2;
const FILES: u32 = 3;

pub struct Pictures {
    of: Of,
    database: PathBuf,
    /// Where the files with the pixels are.
    folder: PathBuf,
    was: Option<Vec<u8>>,
    head: Vec<u8>,
    sets: Vec<Set>,
    sizes: Vec<Size>,
    /// The files that got new pixels: which one it is now, for each kind.
    open: HashMap<u32, Growing>,
    /// How long the files were before; None for new ones.
    before: Vec<(PathBuf, Option<u64>)>,
    /// No file gets longer than this.
    longest: u64,
    /// What there was before it was saved, for [`Pictures::undo`].
    undo: Option<Before>,
}

/// The list as it was, and how long its files were.
type Before = (Option<Vec<u8>>, Vec<(PathBuf, Option<u64>)>);

struct Growing {
    file: File,
    number: u32,
    len: u64,
}

/// A photo, as the iPod lists it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listed {
    pub id: u32,
    /// Seconds since 1970, if it is known.
    pub taken: Option<i64>,
    /// So many bytes its file had, wherever it came from; 0 if that isn't known.
    pub original: u32,
}

/// Whose picture is added.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whose {
    /// The song's lasting number in the iPod's own list.
    Song(u64),
    /// When it was taken.
    Taken(i64),
}

fn damaged() -> Error {
    Error::Refused(words::t("Part of the iPod's list of pictures isn't understood, so it was left alone").into())
}

impl Pictures {
    pub fn open(root: &Path, of: Of, generation: Generation) -> Result<Pictures> {
        let (database, folder) = match of {
            Of::Songs => (root.join("iPod_Control").join("Artwork").join("ArtworkDB"), root.join("iPod_Control").join("Artwork")),
            Of::Photos => (root.join("Photos").join("Photo Database"), root.join("Photos").join("Thumbs")),
        };
        let was = match fs::read(&database) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let (head, sets) = match &was {
            Some(bytes) => parse(bytes)?,
            None => (head(), [PICTURES, ALBUMS, FILES].map(|kind| Set::new(kind, of)).into()),
        };
        let mut all = Pictures { of, database, folder, was, head, sets, sizes: vec![], open: HashMap::new(), before: vec![], longest: LONGEST, undo: None };
        for item in all.items(PICTURES) {
            slots(item).ok_or_else(damaged)?;
        }
        all.sizes = all.wanted(sizes(of, generation));
        Ok(all)
    }

    /// In which sizes new pictures have to come: those that are there already are right for this iPod.
    fn wanted(&self, usual: &[Size]) -> Vec<Size> {
        let mut seen = HashSet::new();
        let first = self.items(PICTURES).iter().filter_map(|i| slots(i)).flatten().filter(|s| seen.insert(s.kind));
        let ours: Vec<Size> = first.filter_map(|s| {
            let size = known(self.of).find(|k| k.kind == s.kind)?;
            // Some have a row less than the square.
            let rows = s.bytes / (size.width * 2);
            let is_so = s.bytes.is_multiple_of(size.width * 2) && rows + 1 == size.height;
            Some(if is_so { Size { height: rows, ..size } } else { size })
        }).collect();
        if ours.is_empty() { usual.to_vec() } else { ours }
    }

    pub fn sizes(&self) -> &[Size] {
        &self.sizes
    }

    fn items(&self, kind: u32) -> &[Item] {
        self.sets.iter().find(|s| s.kind == kind).map_or(&[], |s| &s.items)
    }

    fn items_mut(&mut self, kind: u32) -> &mut Vec<Item> {
        let at = self.sets.iter().position(|s| s.kind == kind).unwrap_or_else(|| {
            self.sets.push(Set::new(kind, self.of));
            self.sets.len() - 1
        });
        &mut self.sets[at].items
    }

    pub fn len(&self) -> usize {
        self.items(PICTURES).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn list(&self) -> Vec<Listed> {
        self.items(PICTURES).iter().map(|i| Listed { id: id(i), taken: get_u32(i, 0x28).and_then(mac_time::to_unix), original: get_u32(i, 0x30).unwrap_or(0) }).collect()
    }

    /// A picture in the largest of its sizes that isn't wider than this.
    pub fn picture(&self, which: u32, widest: u32) -> Option<Picture> {
        let item = self.items(PICTURES).iter().find(|i| id(i) == which)?;
        let mut all: Vec<_> = slots(item)?.into_iter().filter_map(|s| Some((s, known(self.of).find(|k| k.kind == s.kind)?))).collect();
        all.sort_by_key(|(_, size)| (size.width > widest, std::cmp::Reverse(size.width * size.height)));
        all.into_iter().find_map(|(slot, size)| {
            let mut pixels = vec![0; Some(slot.bytes).filter(|n| n.is_multiple_of(size.width * 2) && (1..=size.bytes()).contains(n))? as usize];
            let mut file = File::open(self.file(slot.kind, slot.file)).ok()?;
            file.seek(SeekFrom::Start(slot.offset as u64)).ok()?;
            file.read_exact(&mut pixels).ok()?;
            Some(unpacked(&pixels, size.width, &slot))
        })
    }

    /// Which files its pixels are in, for people: "F1024_1.ithmb@0+153600 0,15-320,225".
    pub fn where_is(&self, which: u32) -> String {
        let all = self.items(PICTURES).iter().find(|i| id(i) == which).and_then(|i| slots(i)).unwrap_or_default();
        let one = |s: &Slot| format!("F{}_{}.ithmb@{}+{} {},{}-{},{}", s.kind, s.file, s.offset, s.bytes, s.pad.0, s.pad.1, s.end.0, s.end.1);
        all.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    fn file(&self, kind: u32, number: u32) -> PathBuf {
        self.folder.join(format!("F{kind}_{number}.ithmb"))
    }

    /// One more picture, which comes in each of the [`Pictures::sizes`], see [`fitted`]. `original` is how many bytes it had.
    /// Its number, and how many bytes it takes up here. Its pixels are written at once; [`Pictures::save`] lists it.
    pub fn add(&mut self, ready: &[Picture], whose: Whose, original: u64) -> Result<(u32, u32)> {
        if self.sizes.is_empty() || ready.len() != self.sizes.len() {
            return Err(Error::Refused(words::t("This iPod shows no pictures").into()));
        }
        let most = self.items(PICTURES).iter().map(id).max().unwrap_or(0);
        let next = get_u32(&self.head, 0x1C).filter(|n| *n < u32::MAX / 2).unwrap_or(0).max(most.saturating_add(1)).max(FIRST);
        let mut slots = vec![];
        for (picture, size) in ready.iter().zip(self.sizes.clone()) {
            let (pixels, pad) = packed(picture, size);
            let (number, offset) = self.append(size.kind, &pixels)?;
            slots.push(Slot { noted: 0, kind: size.kind, file: number, offset, bytes: size.bytes(), pad, end: (pad.0 + picture.width, pad.1 + picture.height) });
        }
        let bytes = slots.iter().map(|s| s.bytes).sum();
        let item = listed(self.of, next, whose, original.min(u32::MAX as u64) as u32, &slots);
        self.items_mut(PICTURES).push(item);
        for size in self.sizes.clone() {
            let kinds = self.items_mut(FILES);
            if !kinds.iter().any(|k| get_u32(k, 0x10) == Some(size.kind)) {
                let at = kinds.iter().position(|k| get_u32(k, 0x10) > Some(size.kind)).unwrap_or(kinds.len());
                kinds.insert(at, kind_of_file(size));
            }
        }
        if self.of == Of::Photos {
            let albums = self.items_mut(ALBUMS);
            if !albums.iter().any(is_library) {
                albums.insert(0, library());
            }
            albums.iter_mut().filter(|a| is_library(a)).for_each(|a| put_in(a, next));
        }
        self.head[0x1C..0x20].copy_from_slice(&(next + 1).to_le_bytes());
        Ok((next, bytes))
    }

    /// Write these at the end of the last file of their kind, or into the next one if that is full: which, and where.
    fn append(&mut self, kind: u32, pixels: &[u8]) -> Result<(u32, u32)> {
        let (slot, folder) = (pixels.len() as u64, self.folder.clone());
        if self.open.get(&kind).is_some_and(|g| g.len + slot > self.longest) {
            let last = self.open.remove(&kind).expect("just seen");
            last.file.sync_all()?;
            let another = self.begin(kind, last.number + 1)?;
            self.open.insert(kind, another);
        }
        if !self.open.contains_key(&kind) {
            fs::create_dir_all(&folder)?;
            let numbers = fs::read_dir(&folder)?.flatten().filter_map(|f| number(&f.file_name().to_string_lossy(), kind));
            let mut growing = self.begin(kind, numbers.max().unwrap_or(1))?;
            if growing.len > 0 && growing.len + slot > self.longest {
                growing = self.begin(kind, growing.number + 1)?;
            }
            // All in one file are of the same size. If something was left half written, the next one still has its place.
            growing.len = growing.len.next_multiple_of(slot);
            self.open.insert(kind, growing);
        }
        let growing = self.open.get_mut(&kind).expect("just made");
        let at = growing.len;
        growing.file.seek(SeekFrom::Start(at))?;
        growing.file.write_all(pixels)?;
        growing.len += slot;
        Ok((growing.number, at as u32))
    }

    fn begin(&mut self, kind: u32, number: u32) -> Result<Growing> {
        let path = self.file(kind, number);
        let len = fs::metadata(&path).ok().map(|m| m.len());
        let file = File::options().write(true).create(true).truncate(false).open(&path)?;
        if !self.before.iter().any(|(p, _)| *p == path) {
            self.before.push((path, len));
        }
        Ok(Growing { file, number, len: len.unwrap_or(0) })
    }

    /// Take these out. Their pixels stay where they are until [`Pictures::tidy`].
    pub fn remove(&mut self, ids: &HashSet<u32>) {
        self.items_mut(PICTURES).retain(|i| !ids.contains(&id(i)));
        if self.of == Of::Photos {
            self.items_mut(ALBUMS).iter_mut().for_each(|a| take_out(a, ids));
        }
    }

    /// Take out the covers of these songs, but none that another song shows as well: those have these numbers.
    pub fn remove_songs(&mut self, gone: &HashSet<u64>, shown: &HashSet<u32>) {
        self.items_mut(PICTURES).retain(|i| shown.contains(&id(i)) || !gone.contains(&get_u64(i, 0x14).unwrap_or(0)));
    }

    /// Without any picture, to make them all anew.
    pub fn clear(&mut self) {
        self.items_mut(PICTURES).clear();
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = self.head.clone();
        for set in &self.sets {
            set.write(&mut out)?;
        }
        let total = u32::try_from(out.len()).map_err(|_| damaged())?;
        put_u32(&mut out, 0x08, total)?;
        put_u32(&mut out, 0x14, self.sets.len() as u32)?;
        Ok(out)
    }

    /// Write the list of all that is there now. If that can't be done, it is as before.
    pub fn save(&mut self) -> Result<()> {
        let now = self.to_bytes()?;
        if self.was.as_ref() == Some(&now) || self.was.is_none() && self.is_empty() {
            return Ok(());
        }
        for growing in self.open.values() {
            growing.file.sync_all()?;
        }
        if fs::read(&self.database).ok() != self.was {
            return Err(Error::Refused(words::t("Another program has changed the iPod's pictures meanwhile, so they were left alone").into()));
        }
        safe_write::write_pictures(&self.database, &now, &|there| self.is_right(there, self.len()))?;
        self.open.clear();
        self.undo = Some((self.was.replace(now), std::mem::take(&mut self.before)));
        Ok(())
    }

    /// As it was before it was saved: what it was saved for didn't come about.
    pub fn undo(&mut self) {
        let Some((was, before)) = self.undo.take() else { return };
        let done = match &was {
            Some(was) => fs::write(&self.database, was),
            None => fs::remove_file(&self.database),
        };
        if done.is_ok() {
            shorten(before);
        }
    }

    /// Can everything it lists be found? So many pictures it has.
    fn is_right(&self, bytes: &[u8], count: usize) -> Result<()> {
        let wrong = |what: String| Error::NotVerified(crate::say!("The written list of pictures is not right: {}. The earlier one is back in place.", what));
        let (_, sets) = parse(bytes)?;
        let items = sets.iter().find(|s| s.kind == PICTURES).map_or(&[][..], |s| &s.items);
        if items.len() != count {
            return Err(wrong(crate::say!("{} pictures instead of {}", items.len(), count)));
        }
        let mut lengths: HashMap<(u32, u32), u64> = HashMap::new();
        // What was wrong before stays as wrong as it was: that is no reason to add nothing.
        let which = |s: Slot| (s.kind, s.file, s.offset, s.bytes);
        let before: HashSet<_> = self.was.as_ref().and_then(|was| parse(was).ok()).into_iter().flat_map(|w| w.1).filter(|s| s.kind == PICTURES).flat_map(|s| s.items).filter_map(|i| slots(&i)).flatten().map(which).collect();
        for slot in items.iter().filter_map(|i| slots(i)).flatten() {
            let len = *lengths.entry((slot.kind, slot.file)).or_insert_with(|| fs::metadata(self.file(slot.kind, slot.file)).map_or(0, |m| m.len()));
            if slot.offset as u64 + slot.bytes as u64 > len && !before.contains(&which(slot)) {
                return Err(wrong(crate::say!("a picture is missing in {}", format!("F{}_{}.ithmb", slot.kind, slot.file))));
            }
        }
        Ok(())
    }

    /// Give back the room of pictures that were taken out: those at the end of a file move into the holes. All that
    /// is listed can be found at any moment, also if the iPod is pulled out in the middle of it.
    pub fn tidy(&mut self) -> Result<()> {
        self.save()?;
        let mut used: BTreeMap<(u32, u32), Vec<Slot>> = BTreeMap::new();
        for slot in self.items(PICTURES).iter().filter_map(|i| slots(i)).flatten() {
            used.entry((slot.kind, slot.file)).or_default().push(slot);
        }
        let mut shorter: Vec<(PathBuf, u64)> = vec![];
        let mut moved: HashMap<(u32, u32, u32), u32> = HashMap::new();
        for kind in self.items(FILES).iter().filter_map(|k| get_u32(k, 0x10)).collect::<HashSet<_>>() {
            for f in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
                let Some(number) = number(&f.file_name().to_string_lossy(), kind) else { continue };
                // Not what the folder says of it: that may be old.
                let (path, len) = (f.path(), fs::metadata(f.path())?.len());
                let there = used.get(&(kind, number)).map_or(&[][..], |s| s);
                let Some(bytes) = there.first().map(|s| s.bytes) else {
                    shorter.push((path, 0));
                    continue;
                };
                // Only if all of them have their places in a row, as iTunes and we make it.
                if bytes == 0 || !there.iter().all(|s| s.bytes == bytes && s.offset.is_multiple_of(bytes) && s.offset as u64 + bytes as u64 <= len) {
                    continue;
                }
                let taken: std::collections::BTreeSet<u32> = there.iter().map(|s| s.offset / bytes).collect();
                let end = taken.len() as u32;
                let holes = (0..end).filter(|i| !taken.contains(i));
                let mut file = None;
                for (from, to) in taken.range(end..).zip(holes) {
                    let file = match &mut file {
                        Some(file) => file,
                        none => none.insert(File::options().read(true).write(true).open(&path)?),
                    };
                    let mut pixels = vec![0; bytes as usize];
                    file.seek(SeekFrom::Start(*from as u64 * bytes as u64))?;
                    file.read_exact(&mut pixels)?;
                    file.seek(SeekFrom::Start(to as u64 * bytes as u64))?;
                    file.write_all(&pixels)?;
                    moved.insert((kind, number, from * bytes), to * bytes);
                }
                if let Some(file) = file {
                    file.sync_all()?;
                }
                if end as u64 * (bytes as u64) < len {
                    shorter.push((path, end as u64 * bytes as u64));
                }
            }
        }
        if !moved.is_empty() {
            for item in self.items_mut(PICTURES) {
                for slot in slots(item).unwrap_or_default() {
                    if let Some(to) = moved.get(&(slot.kind, slot.file, slot.offset)) {
                        put_u32(item, slot.noted + 0x14, *to)?;
                    }
                }
            }
            self.save()?;
        }
        self.undo = None;
        // Nothing names what is cut off now.
        for (path, len) in shorter {
            if len == 0 { fs::remove_file(&path)? } else { File::options().write(true).open(&path)?.set_len(len)? }
        }
        Ok(())
    }
}

impl Drop for Pictures {
    /// What was added but not listed takes up no room.
    fn drop(&mut self) {
        self.open.clear();
        shorten(std::mem::take(&mut self.before));
    }
}

/// These files as long as they were.
fn shorten(before: Vec<(PathBuf, Option<u64>)>) {
    for (path, len) in before {
        let _ = match len {
            Some(len) => File::options().write(true).open(&path).and_then(|f| f.set_len(len)),
            None => fs::remove_file(&path),
        };
    }
}

/// "F1024_3.ithmb" is the third file of kind 1024.
fn number(name: &str, kind: u32) -> Option<u32> {
    let name = name.to_ascii_lowercase();
    name.strip_prefix('f')?.strip_prefix(&kind.to_string())?.strip_prefix('_')?.strip_suffix(".ithmb")?.parse().ok()
}

// ---- how it is written ----

impl Set {
    fn new(kind: u32, of: Of) -> Set {
        let mut head = header(b"mhsd", 0x60);
        head[0x0C] = kind as u8;
        let list = header([b"mhli", b"mhla", b"mhlf"][kind as usize - 1], 0x5C);
        let items = if (kind, of) == (ALBUMS, Of::Photos) { vec![library()] } else { vec![] };
        Set { kind, head, list, items, after: vec![] }
    }

    fn write(&self, out: &mut Vec<u8>) -> Result<()> {
        let from = out.len();
        out.extend(&self.head);
        if !self.list.is_empty() {
            let at = out.len();
            out.extend(&self.list);
            put_u32(out, at + 8, self.items.len() as u32)?;
        }
        self.items.iter().for_each(|i| out.extend(i));
        out.extend(&self.after);
        let total = u32::try_from(out.len() - from).map_err(|_| damaged())?;
        put_u32(out, from + 8, total)
    }
}

fn head() -> Vec<u8> {
    let mut b = header(b"mhfd", 0x84);
    (b[0x10], b[0x30]) = (2, 2); // both have to be there
    b
}

fn parse(bytes: &[u8]) -> Result<(Vec<u8>, Vec<Set>)> {
    let r = Reader::new(bytes)?;
    let len = r.len();
    let whole = r.chunk(0, b"mhfd", len)?.filter(|w| w.header >= 0x34 && w.total as i32 == len).ok_or_else(damaged)?;
    let mut at = whole.header as i32;
    let mut sets = vec![];
    for _ in 0..r.u32(0x14)? {
        let set = r.chunk(at, b"mhsd", len)?.filter(|s| s.header >= 0x10).ok_or_else(damaged)?;
        let (inside, end) = (at + set.header as i32, at + set.total as i32);
        let kind = r.u16(at + 0x0C)? as u32;
        let head = r.slice(at, set.header as i32)?.to_vec();
        let tags: Option<(&[u8; 4], &[u8; 4])> = match kind {
            PICTURES => Some((b"mhli", b"mhii")),
            ALBUMS => Some((b"mhla", b"mhba")),
            FILES => Some((b"mhlf", b"mhif")),
            _ => None,
        };
        sets.push(match tags {
            Some((list, tag)) => {
                if inside + 12 > end || !r.is(inside, list)? {
                    return Err(damaged());
                }
                let (size, count) = (r.u32(inside + 4)?, r.u32(inside + 8)?);
                if size < 12 || size > (end - inside) as u32 || sets.iter().any(|s: &Set| s.kind == kind) {
                    return Err(damaged());
                }
                let mut child = inside + size as i32;
                let mut items = vec![];
                for _ in 0..count {
                    let least = if kind == PICTURES { 0x34 } else if kind == ALBUMS { 0x20 } else { 0x18 };
                    let item = r.chunk(child, tag, end)?.filter(|i| i.header >= least).ok_or_else(damaged)?;
                    items.push(r.slice(child, item.total as i32)?.to_vec());
                    child += item.total as i32;
                }
                Set { kind, head, list: r.slice(inside, size as i32)?.to_vec(), items, after: r.slice(child, end - child)?.to_vec() }
            }
            None => Set { kind, head, list: vec![], items: vec![], after: r.slice(inside, end - inside)?.to_vec() },
        });
        at = end;
    }
    if at != len || !sets.iter().any(|s| s.kind == PICTURES) {
        return Err(damaged());
    }
    Ok((r.slice(0, whole.header as i32)?.to_vec(), sets))
}

fn id(item: &Item) -> u32 {
    get_u32(item, 0x10).unwrap_or(0)
}

fn short(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32)
}

/// All sizes of a picture; None if something in it isn't understood.
fn slots(item: &[u8]) -> Option<Vec<Slot>> {
    let mut at = get_u32(item, 4)? as usize;
    let mut all = vec![];
    for _ in 0..get_u32(item, 0x0C)? {
        let (head, total) = (get_u32(item, at + 4)? as usize, get_u32(item, at + 8)? as usize);
        let end = at.checked_add(total).filter(|end| *end <= item.len() && total >= 0x10 && head <= total)?;
        if item.get(at..at + 4)? != b"mhod" {
            return None;
        }
        // Kind 2 holds a picture; so did kind 1 in databases of an older Mixtape. Others may say anything.
        if matches!(short(item, at + 0x0C)?, 1 | 2) {
            let noted = at + head;
            if noted + 0x24 > end || item.get(noted..noted + 4)? != b"mhni" {
                return None;
            }
            // ":Thumbs:F1024_1.ithmb", in one or two bytes a letter: all that matters is its number.
            let name = noted + get_u32(item, noted + 4)? as usize;
            let len = get_u32(item, name.checked_add(0x18)?)? as usize;
            let text: Vec<u8> = item.get(name + 0x24..(name + 0x24).checked_add(len)?.min(end))?.iter().copied().filter(|b| *b != 0).collect();
            let file = String::from_utf8(text).ok()?.rsplit_once('_')?.1.split_once('.')?.0.parse().ok()?;
            let long = |by: usize| get_u32(item, noted + by);
            let small = |by: usize| short(item, noted + by);
            all.push(Slot { noted, kind: long(0x10)?, file, offset: long(0x14)?, bytes: long(0x18)?, pad: (small(0x1E)?, small(0x1C)?), end: (small(0x22)?, small(0x20)?) });
        }
        at = end;
    }
    Some(all)
}

/// A chunk of this header and what is in it, its length worked out.
fn whole(mut head: Vec<u8>, inside: &[Vec<u8>]) -> Vec<u8> {
    inside.iter().for_each(|i| head.extend(i));
    let total = head.len() as u32;
    head[0x08..0x0C].copy_from_slice(&total.to_le_bytes());
    head
}

fn set(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// A text in here: kind 1 is an album's name, 3 a file's, which has two bytes a letter.
fn text(kind: u8, text: &str) -> Vec<u8> {
    let wide = kind == 3;
    let letters: Vec<u8> = if wide { text.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { text.as_bytes().to_vec() };
    let mut b = header(b"mhod", 0x18);
    let full = (0x24 + letters.len()).next_multiple_of(4);
    (b[0x0C], b[0x0F]) = (kind, (full - 0x24 - letters.len()) as u8);
    b.resize(0x24, 0);
    set(&mut b, 0x18, letters.len() as u32);
    b[0x1C] = if wide { 2 } else { 1 };
    b.extend(letters);
    b.resize(full, 0);
    whole(b, &[])
}

fn listed(of: Of, id: u32, whose: Whose, original: u32, slots: &[Slot]) -> Item {
    let mut b = header(b"mhii", 0x98);
    set(&mut b, 0x0C, slots.len() as u32);
    set(&mut b, 0x10, id);
    let song = match whose {
        Whose::Song(dbid) => dbid,
        Whose::Taken(time) => {
            for at in [0x28, 0x2C] {
                set(&mut b, at, mac_time::from_unix(time));
            }
            id as u64 + 2
        }
    };
    b[0x14..0x1C].copy_from_slice(&song.to_le_bytes());
    set(&mut b, 0x30, original);
    let each = |s: &Slot| {
        let mut n = header(b"mhni", 0x4C);
        for (at, value) in [(0x0C, 1), (0x10, s.kind), (0x14, s.offset), (0x18, s.bytes), (0x1C, s.pad.1 | s.pad.0 << 16), (0x20, s.end.1 | s.end.0 << 16)] {
            set(&mut n, at, value);
        }
        let folder = if of == Of::Photos { ":Thumbs" } else { "" };
        let mut m = header(b"mhod", 0x18);
        m[0x0C] = 2;
        whole(m, &[whole(n, &[text(3, &format!("{folder}:F{}_{}.ithmb", s.kind, s.file))])])
    };
    whole(b, &slots.iter().map(each).collect::<Vec<_>>())
}

fn kind_of_file(size: Size) -> Item {
    let mut b = header(b"mhif", 0x7C);
    set(&mut b, 0x10, size.kind);
    set(&mut b, 0x14, size.bytes());
    whole(b, &[])
}

/// The album that has all photos.
fn library() -> Item {
    let mut b = header(b"mhba", 0x94);
    set(&mut b, 0x0C, 1);
    b[0x1E] = 1;
    whole(b, &[text(1, "Photo Library")])
}

fn is_library(album: &Item) -> bool {
    album.get(0x1E) == Some(&1)
}

fn put_in(album: &mut Item, id: u32) {
    let mut one = header(b"mhia", 0x28);
    set(&mut one, 0x10, id);
    album.extend(whole(one, &[]));
    let (count, total) = (get_u32(album, 0x10).unwrap_or(0) + 1, album.len() as u32);
    set(album, 0x10, count);
    set(album, 0x08, total);
}

/// Photos that are gone. If the album isn't understood, it stays as it is: the iPod looks past those that aren't there.
fn take_out(album: &mut Item, ids: &HashSet<u32>) {
    let parts = || {
        let mut at = get_u32(album, 4)? as usize;
        let mut kept = album.get(..at)?.to_vec();
        let mut count = 0;
        for i in 0..get_u32(album, 0x0C)?.checked_add(get_u32(album, 0x10)?)? {
            let part = album.get(at..at.checked_add(get_u32(album, at + 8)? as usize)?).filter(|p| p.len() >= 0x14)?;
            let is_photo = i >= get_u32(album, 0x0C)?;
            if part[..4] != *if is_photo { b"mhia" } else { b"mhod" } {
                return None;
            }
            if !is_photo || !ids.contains(&get_u32(part, 0x10)?) {
                kept.extend(part);
                count += is_photo as u32;
            }
            at += part.len();
        }
        kept.extend(&album[at..]);
        let total = kept.len() as u32;
        set(&mut kept, 0x10, count);
        set(&mut kept, 0x08, total);
        Some(kept)
    };
    if let Some(new) = parts() {
        *album = new;
    }
}

// ---- pixels ----

/// In the middle of its place, with black around it: 5, 6 and 5 bits. And how much black there is left and above.
fn packed(picture: &Picture, size: Size) -> (Vec<u8>, (u32, u32)) {
    let pad = ((size.width - picture.width.min(size.width)) / 2, (size.height - picture.height.min(size.height)) / 2);
    let mut out = vec![0; size.bytes() as usize];
    let rows = picture.rgb.as_chunks::<3>().0.chunks_exact(picture.width.max(1) as usize);
    for (row, y) in rows.zip(pad.1..size.height) {
        for ([r, g, b], x) in row.iter().zip(pad.0..size.width) {
            let p = (*r as u16 >> 3) << 11 | (*g as u16 >> 2) << 5 | *b as u16 >> 3;
            let at = (y * size.width + x) as usize * 2;
            out[at..at + 2].copy_from_slice(&p.to_le_bytes());
        }
    }
    (out, pad)
}

/// Without the black around it.
fn unpacked(pixels: &[u8], wide: u32, slot: &Slot) -> Picture {
    let high = pixels.len() as u32 / 2 / wide;
    let is_inside = slot.pad.0 < slot.end.0 && slot.end.0 <= wide && slot.pad.1 < slot.end.1 && slot.end.1 <= high;
    let ((left, top), (right, bottom)) = if is_inside { (slot.pad, slot.end) } else { ((0, 0), (wide, high)) };
    let color = |i: u32| crate::artwork::color([pixels[2 * i as usize], pixels[2 * i as usize + 1]]);
    let rgb = (top..bottom).flat_map(|y| (left..right).flat_map(move |x| color(y * wide + x))).collect();
    Picture { width: right - left, height: bottom - top, rgb }
}

#[cfg(test)]
mod tests;
