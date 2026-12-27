//! The picture of a song: from its file, or beside it in the folder; and if it has none, from the internet.

use crate::draw::{picture, uncut};
use crate::library::Track;
use crate::ui::{Shown, Wish};
use image::RgbaImage;
use lofty::file::TaggedFileExt;
use lofty::picture::PictureType;
use mixtape_player::guard::guarded;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use tiny_skia::Pixmap;

/// No bigger than this is ever shown.
const MOST: u32 = 512;

/// `others` are of the same album: what one of them has is right for all, which can't be said of what is on the internet.
pub fn find(song: &Track, others: &[Arc<Track>]) -> Option<RgbaImage> {
    own(song).or_else(|| others.iter().find_map(|t| own(t))).or_else(|| crate::art::find(song))
}

/// From its file, or beside it, or what was found before; nothing new is looked for. The small one that an iPod has
/// already doesn't count.
pub fn known(song: &Track) -> Option<RgbaImage> {
    let good = |find: &dyn Fn() -> Option<RgbaImage>| guarded(find).flatten();
    let beside = || if song.more.is_none() { beside(&song.path) } else { None };
    good(&|| inside(&song.path)).or_else(|| good(&beside)).or_else(|| crate::art::kept(song))
}

/// What is wished for, ready to be painted.
pub fn made(wish: &Wish) -> Option<Pixmap> {
    match &wish.of {
        Shown::Song(song) => picture(&find(song, &wish.others)?, wish.size(), wish.shape, wish.radius),
        Shown::Photo(album, which, true) => uncut(&album.picture(*which)?),
        Shown::Photo(album, which, false) => picture(&album.picture(*which)?, wish.size(), wish.shape, wish.radius),
    }
}

fn own(song: &Track) -> Option<RgbaImage> {
    let good = |find: &dyn Fn() -> Option<RgbaImage>| guarded(find).flatten();
    good(&|| inside(&song.path)).or_else(|| good(&|| on_ipod(song))).or_else(|| good(&|| beside(&song.path)))
}

/// iTunes leaves the pictures out of the files and gives the iPod small ones of its own.
pub fn on_ipod(song: &Track) -> Option<RgbaImage> {
    let control = song.path.ancestors().find(|a| a.ends_with("iPod_Control"))?;
    let picture = mixtape_core::artwork::find(control.parent()?, song.art.0, song.art.1)?;
    let pixels = picture.rgb.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    RgbaImage::from_raw(picture.width, picture.height, pixels)
}

fn inside(song: &Path) -> Option<RgbaImage> {
    if crate::wma::is_wma(song) {
        return decode(&crate::wma::tags(song)?.picture?);
    }
    let file = lofty::read_from_path(song).ok()?;
    let pictures: Vec<_> = file.tags().iter().flat_map(|t| t.pictures()).collect();
    let front = pictures.iter().find(|p| p.pic_type() == PictureType::CoverFront);
    front.into_iter().chain(&pictures).find_map(|p| decode(p.data()))
}

fn beside(song: &Path) -> Option<RgbaImage> {
    let is_cover = |name: &str| {
        let (stem, ending) = name.rsplit_once('.').unwrap_or_default();
        ["cover", "folder", "front", "album", "albumart"].contains(&stem) && ["jpg", "jpeg", "png", "webp"].contains(&ending)
    };
    let files = std::fs::read_dir(song.parent()?).ok()?.flatten();
    files.filter(|f| is_cover(&f.file_name().to_string_lossy().to_lowercase())).find_map(|f| decode(&std::fs::read(f.path()).ok()?))
}

pub fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width().max(image.height()) > MOST { image.resize(MOST, MOST, image::imageops::FilterType::Triangle) } else { image };
    Some(image.to_rgba8())
}

/// Known by a word and a size in pixels.
type Key = (String, u32);
type Tell = dyn Fn(Key, Option<Pixmap>) + Send + Sync;

/// Finds pictures and makes them small, on two threads of its own.
pub struct Loader(Arc<(Mutex<Work>, Condvar)>);

#[derive(Default)]
struct Work {
    /// The last one first.
    wanted: Vec<Wish>,
    doing: Vec<Key>,
    over: bool,
}

impl Loader {
    pub fn new(tell: impl Fn(Key, Option<Pixmap>) + Send + Sync + 'static) -> Loader {
        let shared: Arc<(Mutex<Work>, Condvar)> = Arc::default();
        let tell: Arc<Tell> = Arc::new(tell);
        for _ in 0..2 {
            let (shared, tell) = (shared.clone(), tell.clone());
            std::thread::spawn(move || {
                let (work, bell) = &*shared;
                loop {
                    let mut now = work.lock().unwrap_or_else(|e| e.into_inner());
                    while now.wanted.is_empty() && !now.over {
                        now = bell.wait(now).unwrap_or_else(|e| e.into_inner());
                    }
                    if now.over {
                        return;
                    }
                    let Some(wish) = now.wanted.pop() else { continue };
                    now.doing.push(wish.key.clone());
                    drop(now);
                    let made = made(&wish);
                    tell(wish.key.clone(), made);
                    work.lock().unwrap_or_else(|e| e.into_inner()).doing.retain(|k| *k != wish.key);
                }
            });
        }
        Loader(shared)
    }

    /// Only these are wanted now, the first one first: what was wanted before may be out of sight.
    pub fn want(&self, mut wishes: Vec<Wish>) {
        let (work, bell) = &*self.0;
        let mut work = work.lock().unwrap_or_else(|e| e.into_inner());
        wishes.retain(|w| !work.doing.contains(&w.key));
        wishes.reverse();
        work.wanted = wishes;
        if !work.wanted.is_empty() {
            bell.notify_all();
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.0.0.lock().unwrap_or_else(|e| e.into_inner()).over = true;
        self.0.1.notify_all();
    }
}
