//! The picture of a song: from its file, or beside it in the folder.

use crate::library::Track;
use image::RgbaImage;
use lofty::file::TaggedFileExt;
use lofty::picture::PictureType;
use std::path::Path;

/// No bigger than this is ever shown.
const MOST: u32 = 512;

pub fn find(song: &Track) -> Option<RgbaImage> {
    inside(&song.path).or_else(|| on_ipod(song)).or_else(|| beside(&song.path))
}

/// iTunes leaves the pictures out of the files and gives the iPod small ones of its own.
fn on_ipod(song: &Track) -> Option<RgbaImage> {
    let control = song.path.ancestors().find(|a| a.ends_with("iPod_Control"))?;
    let picture = mixtape_core::artwork::find(control.parent()?, song.art.0, song.art.1)?;
    let pixels = picture.rgb.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect();
    RgbaImage::from_raw(picture.width, picture.height, pixels)
}

fn inside(song: &Path) -> Option<RgbaImage> {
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

fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width().max(image.height()) > MOST { image.resize(MOST, MOST, image::imageops::FilterType::Triangle) } else { image };
    Some(image.to_rgba8())
}
