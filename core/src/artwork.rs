//! The pictures of songs as an iPod keeps them: "ArtworkDB" says which song has which, and where in the files
//! "F<kind>_<n>.ithmb" its pixels are, in 16 bits each.

use crate::chunk::Reader;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Three bytes for each pixel, row by row.
    pub rgb: Vec<u8>,
}

/// The same picture in one size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    kind: u32,
    file: u32,
    offset: u32,
    size: u32,
    /// Empty columns left, and rows above; the picture's right and lower end.
    pad: (u32, u32),
    end: (u32, u32),
}

/// The largest picture of a song: `dbid` and `image_id` are those of [`crate::read::Track`].
pub fn find(root: &Path, dbid: u64, image_id: u32) -> Option<Picture> {
    let folder = root.join("iPod_Control").join("Artwork");
    let mut thumbs = thumbs(&std::fs::read(folder.join("ArtworkDB")).ok()?, dbid, image_id)?;
    thumbs.sort_by_key(|t| std::cmp::Reverse(t.size));
    thumbs.iter().find_map(|t| {
        // None is over 320 by 320.
        let mut pixels = vec![0; Some(t.size as usize).filter(|s| (2..=1 << 20).contains(s))?];
        let mut file = File::open(folder.join(format!("F{}_{}.ithmb", t.kind, t.file))).ok()?;
        file.seek(SeekFrom::Start(t.offset as u64)).ok()?;
        file.read_exact(&mut pixels).ok()?;
        picture(&pixels, t)
    })
}

fn thumbs(database: &[u8], dbid: u64, image_id: u32) -> Option<Vec<Thumb>> {
    let r = Reader::new(database).ok()?;
    let mut set = r.chunk(0, b"mhfd", r.len()).ok()??.header as i32;
    let list = loop {
        let found = r.chunk(set, b"mhsd", r.len()).ok()??;
        if r.u32(set + 0x0C).ok()? == 1 {
            break set + found.header as i32..set + found.total as i32;
        }
        set += found.total as i32;
    };
    r.is(list.start, b"mhli").ok()?.then_some(())?;
    let mut at = list.start.checked_add(i32::try_from(r.u32(list.start + 4).ok()?).ok()?)?;
    // Songs of one album may share a picture, which then names only one of them.
    let mut shared = None;
    while let Ok(Some(item)) = r.chunk(at, b"mhii", list.end) {
        let by_song = dbid != 0 && r.u64(at + 0x14).ok()? == dbid;
        if by_song || shared.is_none() && image_id != 0 && r.u32(at + 0x10).ok()? == image_id {
            let end = at + item.total as i32;
            let mut child = at + item.header as i32;
            let mut thumbs = vec![];
            while let Ok(Some(mhod)) = r.chunk(child, b"mhod", end) {
                // Kind 2 holds a picture; so did kind 1 in databases of an older Mixtape.
                if matches!(r.u16(child + 0x0C), Ok(1 | 2)) {
                    thumbs.extend(thumb(&r, child + mhod.header as i32, child + mhod.total as i32));
                }
                child += mhod.total as i32;
            }
            if by_song {
                return Some(thumbs);
            }
            shared = Some(thumbs);
        }
        at += item.total as i32;
    }
    shared
}

fn thumb(r: &Reader, at: i32, end: i32) -> Option<Thumb> {
    let mhni = r.chunk(at, b"mhni", end).ok()??;
    let (long, short) = (|by| r.u32(at + by).ok(), |by| r.u16(at + by).ok().map(u32::from));
    // The file's name, ":F1029_1.ithmb", in one or two bytes a letter: all that matters is its number.
    let name = at + mhni.header as i32;
    let number = || {
        let mhod = r.chunk(name, b"mhod", end).ok()??;
        let len = r.u32(name + 0x18).ok()?.min(mhod.total.saturating_sub(0x24)) as i32;
        let text: Vec<u8> = r.slice(name + 0x24, len).ok()?.iter().copied().filter(|b| *b != 0).collect();
        String::from_utf8(text).ok()?.rsplit_once('_')?.1.split_once('.')?.0.parse().ok()
    };
    Some(Thumb {
        kind: long(0x10)?, file: number().unwrap_or(1), offset: long(0x14)?, size: long(0x18)?,
        pad: (short(0x1E)?, short(0x1C)?), end: (short(0x22)?, short(0x20)?),
    })
}

fn picture(pixels: &[u8], t: &Thumb) -> Option<Picture> {
    let count = pixels.len() as u32 / 2;
    // All are squares, some with a row less.
    let wide = (count as f64).sqrt().ceil() as u32;
    let high = count.checked_div(wide).filter(|h| h * wide == count)?;
    // It lies in the middle. Its end is more exact than that, unless it is the square's.
    let part = |pad: u32, end: u32, all: u32| {
        let end = if (all.saturating_sub(1)..=all).contains(&(end + pad)) { end } else { all.saturating_sub(pad) };
        (pad < end).then_some((pad, end))
    };
    let ((left, right), (top, bottom)) = part(t.pad.0, t.end.0, wide).zip(part(t.pad.1, t.end.1, high))?;
    let color = |i: u32| color([pixels[2 * i as usize], pixels[2 * i as usize + 1]]);
    let rgb = (top..bottom).flat_map(|y| (left..right).flat_map(move |x| color(y * wide + x))).collect();
    Some(Picture { width: right - left, height: bottom - top, rgb })
}

/// 5 bits of red, 6 of green and 5 of blue.
pub(crate) fn color(pixel: [u8; 2]) -> [u8; 3] {
    let p = u16::from_le_bytes(pixel);
    let (r, g, b) = ((p >> 11) as u8, (p >> 5 & 0x3F) as u8, (p & 0x1F) as u8);
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(tag: &[u8; 4], header: usize, fields: &[(usize, u32)], children: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0; header];
        b[..4].copy_from_slice(tag);
        b[4..8].copy_from_slice(&(header as u32).to_le_bytes());
        fields.iter().for_each(|(at, value)| b[*at..at + 4].copy_from_slice(&value.to_le_bytes()));
        children.iter().for_each(|c| b.extend(c));
        if tag != b"mhli" {
            let len = b.len() as u32;
            b[8..12].copy_from_slice(&len.to_le_bytes());
        }
        b
    }

    /// Pictures of 4 by 4 (kind 1) and 10 by 10 (kind 2, in its second file) for song 7, the second of two.
    fn database() -> Vec<u8> {
        let name = |n: &str| {
            let text: Vec<u8> = n.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let mut b = chunk(b"mhod", 0x18, &[(0x0C, 3)], &[vec![0; 12], text.clone()]);
            b[0x18] = text.len() as u8;
            b[0x1C] = 2;
            b
        };
        let one = |kind: u32, file: &str, offset, size, pad: u32, end: u32| {
            chunk(b"mhod", 0x18, &[(0x0C, 2)], &[chunk(b"mhni", 0x4C, &[(0x10, kind), (0x14, offset), (0x18, size), (0x1C, pad << 16), (0x20, end << 16 | 10)], &[name(file)])])
        };
        let item = |id, song, all: &[Vec<u8>]| chunk(b"mhii", 0x98, &[(0x0C, all.len() as u32), (0x10, id), (0x14, song)], all);
        let list = chunk(b"mhli", 0x5C, &[(8, 2)], &[item(64, 5, &[]), item(65, 7, &[one(1, ":F1_1.ithmb", 0, 32, 0, 4), one(2, ":F2_2.ithmb", 6, 200, 2, 7)])]);
        let sets = [chunk(b"mhsd", 0x60, &[(0x0C, 3)], &[]), chunk(b"mhsd", 0x60, &[(0x0C, 1)], &[list])];
        chunk(b"mhfd", 0x84, &[(0x14, 2)], &sets)
    }

    #[test]
    fn the_largest_picture_of_a_song() {
        let root = std::env::temp_dir().join(format!("mixtape-artwork-{}", std::process::id()));
        let folder = root.join("iPod_Control/Artwork");
        std::fs::create_dir_all(&folder).unwrap();
        let db = database();
        std::fs::write(folder.join("ArtworkDB"), &db).unwrap();
        let mut pixels = vec![9; 6];
        pixels.extend((0..100u16).flat_map(|i| if i % 10 == 2 { 0xF800 } else { i }.to_le_bytes()));
        std::fs::write(folder.join("F2_2.ithmb"), &pixels).unwrap();
        std::fs::write(folder.join("F1_1.ithmb"), [0xFF; 32]).unwrap();
        let p = find(&root, 7, 0).unwrap();
        // Two empty columns left, and it ends before the 7th; the first pixel is red, the second is number 3.
        assert_eq!((p.width, p.height, p.rgb.len()), (5, 10, 150));
        assert_eq!(p.rgb[..6], [255, 0, 0, 0, 0, 24]);
        assert_eq!(find(&root, 99, 65), Some(p)); // shared, by its own number
        assert!(find(&root, 5, 0).is_none() && find(&root, 99, 0).is_none() && find(&root, 0, 0).is_none());
        // Without the large one's file, the small one.
        std::fs::remove_file(folder.join("F2_2.ithmb")).unwrap();
        assert_eq!(find(&root, 7, 0).map(|p| (p.width, p.rgb[0])), Some((4, 255)));

        for at in 0..db.len() {
            let _ = thumbs(&db[..at], 7, 65);
            for value in [0, 1, 0x7F, 0xFF] {
                let mut bad = db.clone();
                bad[at] = value;
                let _ = thumbs(&bad, 7, 65); // no panic, and an end, is all
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
