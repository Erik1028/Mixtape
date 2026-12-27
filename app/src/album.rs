//! The photos on an iPod: which ones there are, more of them from this computer, and away with some.

use crate::copy::{Kind, Outcome, SPARE, Told};
use crate::ipod;
use crate::photo::{self, Photo};
use crate::words::{count, say, t};
use image::RgbaImage;
use mixtape_core::Error;
use mixtape_core::artwork::Picture;
use mixtape_core::device::{Device, Generation};
use mixtape_core::pictures::{Listed, Of, Pictures, Size, Whose};
use std::collections::{BTreeMap, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::sync_channel;

/// The iPod's own list of them, as it was when it was read.
pub struct Album {
    pub root: PathBuf,
    stamp: ipod::Stamp,
    pictures: Pictures,
    pub list: Vec<Listed>,
}

pub fn database(root: &Path) -> PathBuf {
    root.join("Photos").join("Photo Database")
}

impl Album {
    /// An iPod that shows photos may have none yet: that is no error.
    pub fn read(root: &Path, generation: Generation) -> Result<Album, String> {
        let stamp = ipod::stamp_of(&database(root));
        let pictures = Pictures::open(root, Of::Photos, generation).map_err(|e| e.to_string())?;
        Ok(Album { root: root.into(), stamp, list: pictures.list(), pictures })
    }

    /// Whether more can come: it is known in which sizes this iPod wants them.
    pub fn takes_more(&self) -> bool {
        !self.pictures.sizes().is_empty()
    }

    /// One of them, as large as it is there. None if it can't be read, or if the list is another one by now: then its
    /// place may have other pixels.
    pub fn picture(&self, which: u32) -> Option<RgbaImage> {
        let picture = self.pictures.picture(which, 400)?;
        let pixels = picture.rgb.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
        RgbaImage::from_raw(picture.width, picture.height, pixels).filter(|_| ipod::stamp_of(&database(&self.root)) == self.stamp)
    }
}

/// The iPod's photos, to be written to: the only way to them.
fn open(root: &Path) -> Result<Pictures, String> {
    if !ipod::may_write(root) {
        return Err(t("This is a test: a real iPod is only read").into());
    }
    let device = Device::find(root, ipod::space(root).map_or(0, |s| s.1)).ok_or(t("The iPod isn't there"))?;
    Pictures::open(root, Of::Photos, device.generation).map_err(|e| e.to_string())
}

/// The files that `is` wants among these, and in these folders, however deep.
pub fn files(paths: &[PathBuf], is: fn(&Path) -> bool) -> Vec<PathBuf> {
    fn look(folder: &Path, is: fn(&Path) -> bool, all: &mut Vec<PathBuf>) {
        for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            // A link to another folder is no folder here: it could lead round and round.
            let (path, Ok(kind)) = (f.path(), f.file_type()) else { continue };
            // "._" is what a Mac leaves beside its files.
            if f.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                look(&path, is, all);
            } else if is(&path) {
                all.push(path);
            }
        }
    }
    let mut all = vec![];
    for path in paths {
        if path.is_dir() { look(path, is, &mut all) } else if is(path) { all.push(path.clone()) }
    }
    all.sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
    all.dedup();
    all
}

/// What tells a photo from others, whatever its name is: how many bytes its file has, and when it was taken.
type Sign = (u32, Option<i64>);

fn sign(bytes: u64, taken: i64) -> Sign {
    (bytes.min(u32::MAX as u64) as u32, Some(taken))
}

enum Ready {
    /// It is on the iPod already.
    There,
    /// In each of the iPod's sizes; when it was taken, and how many bytes it has here.
    Made(Vec<Picture>, i64, u64),
}

fn prepare(path: &Path, sizes: &[Size], there: &HashSet<Sign>) -> Result<Ready, String> {
    let bytes = std::fs::metadata(path).map_err(|_| t("the file is not there"))?.len();
    // To find out when it was taken it needn't be looked at as a whole.
    if there.iter().any(|s| s.0 == sign(bytes, 0).0) && photo::when(path).is_some_and(|taken| there.contains(&sign(bytes, taken))) {
        return Ok(Ready::There);
    }
    let Photo { image, taken, bytes } = photo::read(path)?;
    if there.contains(&sign(bytes, taken)) {
        return Ok(Ready::There);
    }
    Ok(Ready::Made(sizes.iter().map(|s| photo::fit(&image, s)).collect(), taken, bytes))
}

/// These files, and all pictures in these folders, onto the iPod there.
pub fn add(root: &Path, paths: &[PathBuf], stop: &AtomicBool, tell: &dyn Fn(Told)) -> Outcome {
    let mut outcome = Outcome { kind: Kind::Photos, ..Outcome::default() };
    let files = files(paths, photo::is_photo);
    if files.is_empty() {
        outcome.trouble = Some(t("There are no pictures in it").into());
        return outcome;
    }
    tell(Told::Of(files.len()));
    let mut pictures = match open(root) {
        Ok(pictures) => pictures,
        Err(why) => return Outcome { trouble: Some(why), ..outcome },
    };
    let mut there: HashSet<Sign> = pictures.list().iter().map(|l| (l.original, l.taken)).collect();
    let (sizes, known) = (pictures.sizes().to_vec(), there.clone());
    let need = sizes.iter().map(|s| s.width as u64 * s.height as u64 * 2).sum::<u64>() + SPARE;
    let go_on = || !stop.load(Relaxed);
    let next = AtomicUsize::new(0);
    let (ready, come) = sync_channel(2);
    std::thread::scope(|s| {
        for _ in 0..3.min(files.len()) {
            let (ready, next, files, sizes, known) = (ready.clone(), &next, &files, &sizes, &known);
            s.spawn(move || {
                while go_on() {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(path) = files.get(i) else { break };
                    if ready.send((i, prepare(path, sizes, known))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(ready);
        let come = come; // gone at the end of this block, or a thread would wait for ever to hand over its picture
        // They come as they are ready, but go there in their order.
        let mut early = BTreeMap::new();
        let mut turn = 0;
        'all: while let Ok((i, made)) = come.recv() {
            early.insert(i, made);
            while let Some(made) = early.remove(&turn) {
                if !go_on() {
                    break 'all;
                }
                let name = files[turn].file_name().unwrap_or_default().to_string_lossy().into_owned();
                turn += 1;
                let done = made.and_then(|made| match made {
                    // Two of the chosen ones may be the same.
                    Ready::Made(all, taken, bytes) if there.insert(sign(bytes, taken)) => {
                        if ipod::space(root).is_some_and(|(free, _)| free < need) {
                            outcome.trouble = Some(t("The iPod is full").into());
                            return Err(String::new());
                        }
                        pictures.add(&all, Whose::Taken(taken), bytes).map(|_| true).map_err(|e| {
                            if !root.join("iPod_Control").is_dir() {
                                outcome.trouble = Some(t("The iPod was disconnected").into());
                            } else if matches!(&e, Error::Io(e) if e.kind() == ErrorKind::StorageFull) {
                                outcome.trouble = Some(t("The iPod is full").into());
                            }
                            e.to_string()
                        })
                    }
                    _ => Ok(false),
                });
                match done {
                    Ok(true) => outcome.copied += 1,
                    Ok(false) => outcome.there += 1,
                    Err(_) if outcome.trouble.is_some() => break 'all,
                    Err(why) => outcome.failed.push((name.clone(), why)),
                }
                tell(Told::At(turn, name));
            }
        }
        outcome.stopped = !go_on();
        stop.store(true, Relaxed);
    });
    if outcome.copied > 0 {
        tell(Told::At(files.len(), String::new()));
        if let Err(why) = pictures.save() {
            outcome.copied = 0;
            let is_said = root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_));
            outcome.trouble = Some(if is_said { why.to_string() } else { t("The iPod was disconnected before its list of photos was written").into() });
        }
    }
    outcome
}

/// Away with these. Their room is free afterwards.
pub fn delete(root: &Path, photos: &[Listed]) -> Result<String, String> {
    let mut pictures = open(root)?;
    // Another one may have their number by now.
    let there: HashSet<u32> = pictures.list().iter().filter(|l| photos.contains(l)).map(|l| l.id).collect();
    if there.is_empty() {
        return Err(t("They aren't on the iPod any more").into());
    }
    let plain = |why: Error| if root.join("iPod_Control").is_dir() || matches!(why, Error::NotRestored(_)) { why.to_string() } else { t("The iPod was disconnected").into() };
    pictures.remove(&there);
    pictures.save().map_err(plain)?;
    let done = if there.len() == 1 { t("The photo was deleted from the iPod").into() } else { say!("{} were deleted from the iPod", count(there.len(), "photo")) };
    Ok(match pictures.tidy() {
        Ok(()) => done,
        Err(why) => {
            let why = plain(why);
            say!("{}, but their room isn't free yet: {}", done, why)
        }
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder that is taken for an iPod with a color screen.
    pub fn ipod(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mixtape-album-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("iPod_Control/Device")).unwrap();
        std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: MA146\n").unwrap();
        root
    }

    fn picture(path: &Path, color: [u8; 3], wide: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(wide, 60, image::Rgb(color)).save(path).unwrap();
    }

    #[test]
    fn photos_come_once_and_go() {
        let root = ipod("come");
        let here = root.join("here");
        picture(&here.join("b.png"), [200, 0, 0], 80);
        picture(&here.join("sub/A.png"), [0, 200, 0], 120);
        picture(&here.join("sub/.hidden.png"), [0, 200, 0], 90);
        std::fs::write(here.join("bad.jpg"), "no picture").unwrap();
        std::fs::write(here.join("song.mp3"), "no picture at all").unwrap();
        let said = std::cell::RefCell::new(vec![]);
        let tell = |told| if let Told::Of(n) = told { said.borrow_mut().push(format!("of {n}")) } else if let Told::At(n, name) = told { said.borrow_mut().push(format!("{n} {name}")) };
        let go = |paths: &[PathBuf]| add(&root, paths, &AtomicBool::new(false), &tell);
        let first = go(&[here.clone(), here.join("b.png")]);
        assert_eq!((first.copied, first.there, first.failed.len(), &first.trouble), (2, 0, 1, &None));
        assert_eq!(first.failed[0].0, "bad.jpg");
        assert_eq!(*said.borrow(), ["of 3", "1 b.png", "2 bad.jpg", "3 A.png", "3 "]);

        let album = Album::read(&root, Generation::Video).unwrap();
        assert!(album.list.len() == 2 && album.takes_more() && album.list.iter().all(|l| l.taken.is_some() && l.original > 0));
        let middle = |album: &Album, i: usize| album.picture(album.list[i].id).map(|p| p.get_pixel(p.width() / 2, p.height() / 2).0);
        let near = |a: Option<[u8; 4]>, b: [u8; 3]| a.is_some_and(|a| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 12));
        assert!(near(middle(&album, 0), [200, 0, 0]) && near(middle(&album, 1), [0, 200, 0]));

        // The same ones again, and one more.
        picture(&here.join("c.png"), [0, 0, 200], 70);
        let again = go(std::slice::from_ref(&here));
        assert_eq!((again.copied, again.there), (1, 2));
        // What was read before isn't right any more: rather nothing than something else.
        assert_eq!(middle(&album, 0), None);
        let album = Album::read(&root, Generation::Video).unwrap();
        assert!(near(middle(&album, 2), [0, 0, 200]));

        assert_eq!(delete(&root, &album.list[..1]), Ok("The photo was deleted from the iPod".into()));
        assert!(delete(&root, &album.list[..1]).is_err());
        let now = Album::read(&root, Generation::Video).unwrap();
        assert_eq!(now.list, album.list[1..]);
        assert!(near(middle(&now, 0), [0, 200, 0]) && near(middle(&now, 1), [0, 0, 200]));
        assert_eq!(std::fs::metadata(root.join("Photos/Thumbs/F1024_1.ithmb")).unwrap().len(), 2 * 320 * 240 * 2);

        assert!(go(&[here.join("song.mp3")]).trouble.is_some());
        let stopped = add(&root, &[here], &AtomicBool::new(true), &tell);
        assert!(stopped.stopped && stopped.copied == 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
