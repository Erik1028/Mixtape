//! What is in an MP4 file: whether an iPod can show it as it is, without its pixels ever being looked at.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Film {
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    /// "avc1" is H.264; of that also its profile (66 is the plain one) and its level (30 is 3.0).
    pub codec: [u8; 4],
    pub profile: u8,
    pub level: u8,
    /// To be shown turned or squeezed: an iPod doesn't do that.
    pub turned: bool,
    /// None if it is silent.
    pub sound: Option<Sound>,
    /// It comes in pieces, as from the internet; or it is QuickTime's own kind of file.
    pub odd: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sound {
    /// Plain AAC.
    pub aac: bool,
    pub rate: u32,
    pub channels: u32,
}

/// Nobody's index is as large: this is where a damaged file would take all memory.
const MOST: u64 = 200 << 20;

impl Film {
    /// Can an iPod show it as it is, if it shows them up to this size and with so many bits a second?
    pub fn fits(&self, (width, height): (u32, u32), kbps: u64, bytes: u64) -> bool {
        let picture = &self.codec == b"avc1" && self.profile == 66 && self.level <= 30 && !self.turned && (1..=width).contains(&self.width) && (1..=height).contains(&self.height);
        let sound = self.sound.is_none_or(|s| s.aac && (1..=48_000).contains(&s.rate) && (1..=2).contains(&s.channels));
        picture && sound && !self.odd && self.seconds > 0.0 && bytes as f64 * 8.0 / 1000.0 <= self.seconds * kbps as f64
    }
}

/// None if it is no such file, or there is no picture in it.
pub fn look(path: &Path) -> Option<Film> {
    let file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    look_into(file, len)
}

fn look_into(mut file: impl Read + Seek, len: u64) -> Option<Film> {
    let (mut at, mut film) = (0, Film::default());
    let index = loop {
        let mut head = [0; 16];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut head[..8]).ok()?;
        let (mut size, mut start) = (u32::from_be_bytes(head[..4].try_into().ok()?) as u64, 8);
        if size == 1 {
            file.read_exact(&mut head[8..]).ok()?;
            (size, start) = (u64::from_be_bytes(head[8..].try_into().ok()?), 16);
        } else if size == 0 {
            size = len - at;
        }
        let inside = size.checked_sub(start).filter(|n| at + start + n <= len)?;
        match &head[4..8] {
            b"moov" if inside <= MOST => {
                let mut all = vec![0; inside as usize];
                file.read_exact(&mut all).ok()?;
                break all;
            }
            b"ftyp" if inside >= 4 => {
                let mut brand = [0; 4];
                file.read_exact(&mut brand).ok()?;
                film.odd = &brand == b"qt  ";
            }
            // The first thing in such a file is one of these.
            b"moov" => return None,
            kind if at == 0 && !matches!(kind, b"ftyp" | b"wide" | b"free" | b"skip" | b"mdat" | b"pnot") => return None,
            _ => {}
        }
        at += size;
    };
    film.odd |= find(&index, b"mvex").is_some();
    film.seconds = time(find(&index, b"mvhd")?, 12)?;
    for track in boxes(&index).filter(|b| b.0 == *b"trak").map(|b| b.1) {
        let Some(media) = find(track, b"mdia") else { continue };
        let kind = find(media, b"hdlr").and_then(|h| h.get(8..12));
        let entry = find(media, b"minf").and_then(|m| find(m, b"stbl")).and_then(|t| find(t, b"stsd")).and_then(|d| boxes(d.get(8..)?).next());
        match (kind, entry) {
            (Some(b"vide"), Some((codec, inside))) if film.width == 0 => {
                film.codec = codec;
                (film.width, film.height) = (two(inside, 24)?, two(inside, 26)?);
                // A cover is a picture of its own in some files; it comes after the film.
                if let Some(how) = inside.get(78..).and_then(|rest| find(rest, b"avcC")) {
                    (film.profile, film.level) = (*how.get(1)?, *how.get(3)?);
                }
                film.turned = is_turned(find(track, b"tkhd")?, (film.width, film.height)).unwrap_or(true);
            }
            (Some(b"soun"), Some((codec, inside))) if film.sound.is_none() => film.sound = Some(sound(codec, inside)),
            _ => {}
        }
    }
    (film.width > 0 && film.height > 0).then_some(film)
}

/// The boxes that are side by side in this one, with what is in them.
fn boxes(mut all: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let size = four(all, 0)? as usize;
        let kind = all.get(4..8)?.try_into().ok()?;
        let size = if size == 0 { all.len() } else { size };
        let inside = all.get(8..size)?;
        all = &all[size..];
        Some((kind, inside))
    })
}

fn find<'a>(all: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(all).find(|b| b.0 == *kind).map(|b| b.1)
}

fn two(b: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn four(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The length that such a header says; in the newer kind its times are twice as long. `at` is where the older one has it.
fn time(header: &[u8], at: usize) -> Option<f64> {
    let (scale, long) = match header.first()? {
        1 => (four(header, at + 8)?, (four(header, at + 12)? as u64) << 32 | four(header, at + 16)? as u64),
        _ => (four(header, at)?, four(header, at + 4)? as u64),
    };
    (scale > 0).then(|| long as f64 / scale as f64)
}

/// Is it to be shown in any other way than as it is?
fn is_turned(header: &[u8], (width, height): (u32, u32)) -> Option<bool> {
    let at = if *header.first()? == 1 { 52 } else { 40 };
    let matrix = [0, 1, 3, 4].map(|i| four(header, at + i * 4));
    let (wide, high) = ((four(header, at + 36)? >> 16) as f64, (four(header, at + 40)? >> 16) as f64);
    let is_plain = matrix == [Some(0x10000), Some(0), Some(0), Some(0x10000)];
    // As wide as it is high, more or less, as its pixels are.
    let same = wide == 0.0 || high == 0.0 || ((wide / high) / (width as f64 / height as f64) - 1.0).abs() < 0.03;
    Some(!is_plain || !same)
}

fn sound(codec: [u8; 4], inside: &[u8]) -> Sound {
    let mut sound = Sound { aac: false, rate: four(inside, 24).unwrap_or(0) >> 16, channels: two(inside, 16).unwrap_or(0) };
    // QuickTime has more before what is inside of it.
    let more = match two(inside, 8) {
        Some(1) => 16,
        Some(2) => 36,
        _ => 0,
    };
    let how = inside.get(28 + more..).and_then(|rest| find(rest, b"esds").or_else(|| find(rest, b"wave").and_then(|w| find(w, b"esds"))));
    if codec == *b"mp4a" && let Some((kind, setup)) = how.and_then(|e| described(e.get(4..)?)) {
        let bits = setup.iter().take(4).fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (4 - setup.len().min(4)));
        let rates = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350];
        sound.aac = kind == 0x40 && bits >> 27 == 2;
        sound.rate = rates.get((bits >> 23 & 15) as usize).copied().unwrap_or(sound.rate);
        sound.channels = Some(bits >> 19 & 15).filter(|n| *n > 0).unwrap_or(sound.channels);
    }
    sound
}

/// What kind of sound it is, and how it is to be decoded: parts within parts, each with a sign and its length.
fn described(mut all: &[u8]) -> Option<(u8, &[u8])> {
    let mut kind = 0;
    loop {
        let sign = *all.first()?;
        let mut len = 0;
        let mut at = 1;
        loop {
            let b = *all.get(at)?;
            len = len << 7 | (b & 0x7F) as usize;
            at += 1;
            if b & 0x80 == 0 || at > 4 {
                break;
            }
        }
        let inside = all.get(at..)?;
        match sign {
            3 => {
                let flags = *inside.get(2)?;
                let more = if flags & 0x80 != 0 { 2 } else { 0 } + if flags & 0x40 != 0 { 1 + *inside.get(3)? as usize } else { 0 } + if flags & 0x20 != 0 { 2 } else { 0 };
                all = inside.get(3 + more..)?;
            }
            4 => {
                kind = *inside.first()?;
                all = inside.get(13..)?;
            }
            5 => return Some((kind, inside.get(..len).unwrap_or(inside))),
            _ => all = inside.get(len..)?,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        [&(inside.len() as u32 + 8).to_be_bytes()[..], kind, inside].concat()
    }

    /// A film without a single picture: only what is said about it.
    fn film(profile: u8, (w, h): (u16, u16), turn: bool, sound: Option<[u8; 2]>) -> Vec<u8> {
        let track = |head: &[u8], hdlr: &[u8; 4], entry: Vec<u8>| {
            let described = boxed(b"stsd", &[&[0, 0, 0, 0, 0, 0, 0, 1], &entry[..]].concat());
            let media = [boxed(b"hdlr", &[&[0; 8], &hdlr[..], &[0; 12]].concat()), boxed(b"minf", &boxed(b"stbl", &described))].concat();
            boxed(b"trak", &[boxed(b"tkhd", head), boxed(b"mdia", &media)].concat())
        };
        let mut head = vec![0; 84];
        let one: [(usize, u32); 5] = [(40, if turn { 0 } else { 0x10000 }), (56, if turn { 0 } else { 0x10000 }), (72, 0x4000_0000), (76, (w as u32) << 16), (80, (h as u32) << 16)];
        one.iter().for_each(|(at, n)| head[*at..at + 4].copy_from_slice(&n.to_be_bytes()));
        let mut picture = vec![0; 78];
        picture[24..26].copy_from_slice(&w.to_be_bytes());
        picture[26..28].copy_from_slice(&h.to_be_bytes());
        picture.extend(boxed(b"avcC", &[1, profile, 0xC0, 30, 0xFF]));
        let mut tracks = track(&head, b"vide", boxed(b"avc1", &picture));
        if let Some(setup) = sound {
            let mut entry = vec![0; 28];
            (entry[17], entry[24], entry[25]) = (2, 0xBB, 0x80);
            let inner = [&[4, 17, 0x40, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0x80, 0x80, 2][..], &setup].concat();
            entry.extend(boxed(b"esds", &[&[0, 0, 0, 0, 3, 25, 0, 1, 0][..], &inner].concat()));
            tracks.extend(track(&head, b"soun", boxed(b"mp4a", &entry)));
        }
        let mut long = vec![0; 100];
        long[12..16].copy_from_slice(&600u32.to_be_bytes());
        long[16..20].copy_from_slice(&6000u32.to_be_bytes());
        [boxed(b"ftyp", b"M4V \0\0\0\0"), boxed(b"free", &[0; 9]), boxed(b"moov", &[boxed(b"mvhd", &long), tracks].concat())].concat()
    }

    fn look_at(bytes: &[u8]) -> Option<Film> {
        look_into(std::io::Cursor::new(bytes), bytes.len() as u64)
    }

    #[test]
    fn says_what_an_ipod_can_show() {
        let aac = Some([0x11, 0x90]); // plain, 48 kHz, two channels
        let good = look_at(&film(66, (640, 480), false, aac)).unwrap();
        assert_eq!(good, Film { seconds: 10.0, width: 640, height: 480, codec: *b"avc1", profile: 66, level: 30, turned: false, sound: Some(Sound { aac: true, rate: 48_000, channels: 2 }), odd: false });
        let (large, small) = ((640, 480), (320, 240));
        assert!(good.fits(large, 2700, 1_000_000) && !good.fits(small, 2700, 1_000_000) && !good.fits(large, 2700, 4_000_000));
        for (what, bad) in [("profile", film(100, (640, 480), false, aac)), ("turned", film(66, (640, 480), true, aac)), ("size", film(66, (480, 640), false, aac)), ("other sound", film(66, (320, 240), false, Some([0x2B, 0x90])))] {
            assert!(!look_at(&bad).unwrap().fits(large, 2700, 1_000), "{what}");
        }
        assert!(look_at(&film(66, (320, 240), false, None)).unwrap().fits(small, 1700, 1_000));
    }

    #[test]
    fn a_damaged_one_does_no_harm() {
        let good = film(66, (320, 240), false, Some([0x11, 0x90]));
        (0..good.len()).for_each(|n| _ = look_at(&good[..n]));
        for at in 0..good.len() {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[at] = value;
                look_at(&bad);
            }
        }
        assert_eq!(look_at(b"RIFF\0\0\0\0WAVEfmt "), None);
    }
}
