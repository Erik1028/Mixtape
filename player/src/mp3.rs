//! How long an MP3 is that doesn't say it itself. Its length is guessed from its first parts otherwise, and nothing is
//! heard after that: a song that begins with a loud part would end in the middle. So it is counted here, and
//! told in the way in which other files say it: by a first part without sound.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const KBITS: [[u32; 15]; 2] = [[0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320], [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]];

/// What the four bytes before each part of the sound say.
#[derive(Clone, Copy)]
struct Part {
    /// The kind of MP3 and the sample rate: the same in the whole file.
    kind: (u8, u32),
    kbits: u32,
    /// In bytes, as a fraction, and as this one is.
    long: f64,
    size: usize,
}

fn part(bytes: &[u8]) -> Option<Part> {
    let [0xff, b, c, _] = *bytes.first_chunk()? else { return None };
    let (version, layer, rate) = (b >> 3 & 3, b >> 1 & 3, (c >> 2 & 3) as usize);
    if b & 0xe0 != 0xe0 || version == 1 || layer != 1 {
        return None;
    }
    let kbits = *KBITS[(version != 3) as usize].get((c >> 4) as usize).filter(|k| **k > 0)?;
    let rate = *[44_100u32, 48_000, 32_000].get(rate)? >> [2, 0, 1, 0][version as usize];
    let long = kbits as f64 * if version == 3 { 144_000.0 } else { 72_000.0 } / rate as f64;
    Some(Part { kind: (version, rate), kbits, long, size: long as usize + (c >> 1 & 1) as usize })
}

/// Where the first part begins that another one of its kind follows.
fn first(bytes: &[u8], kind: Option<(u8, u32)>) -> Option<(usize, Part)> {
    (0..bytes.len()).find_map(|i| {
        let one = part(&bytes[i..]).filter(|p| kind.is_none_or(|k| k == p.kind))?;
        part(bytes.get(i + one.size..)?).filter(|next| next.kind == one.kind).map(|_| (i, one))
    })
}

fn read_at(file: &mut File, at: u64, n: usize) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = vec![];
    file.take(n as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// What to put before the sound, which begins at `start`. None if it says how long it is, or if this can't be told.
fn told(file: &mut File, start: u64) -> Option<Vec<u8>> {
    let begins = read_at(file, start, 32 << 10).ok()?;
    let (at, one) = first(&begins, None)?;
    let head = &begins[at..(at + one.size).min(begins.len())];
    if head.windows(4).take(64).any(|w| [b"Xing", b"Info", b"VBRI"].contains(&w.try_into().unwrap_or(b"----"))) {
        return None;
    }
    let (start, mut end) = (start + at as u64, file.metadata().ok()?.len());
    // The old kind of tag, behind the sound.
    if read_at(file, end.saturating_sub(128), 3).is_ok_and(|b| b == b"TAG") {
        end -= 128;
    }
    // Most of these files need the same for each part: then it needn't be read as a whole.
    let steady = (0..8).all(|k| {
        let Ok(bytes) = read_at(file, start + (end - start) / 8 * k, 6 << 10) else { return true };
        let Some((mut i, _)) = first(&bytes, Some(one.kind)) else { return true };
        while let Some(p) = bytes.get(i..).and_then(part) {
            if p.kbits != one.kbits {
                return false;
            }
            i += p.size;
        }
        true
    });
    let n = if steady { ((end - start) as f64 / one.long).ceil() as u32 } else { count(file, start, one.kind).ok()? };
    let (b, c, d) = (head[1], head[2], head[3]);
    let (is_old, is_mono) = (one.kind.0 == 3, d >> 6 == 3);
    // Big enough for what it says.
    let mut said = vec![0xff, b | 1, if is_old { 0x90 } else { 0x80 } | c & 0x0c, d];
    let size = part(&said)?.size;
    said.resize(4 + match (is_old, is_mono) { (true, false) => 32, (false, true) => 9, _ => 17 }, 0);
    said.extend([&b"Xing"[..], &1u32.to_be_bytes(), &n.to_be_bytes()].concat());
    said.resize(size, 0);
    Some(said)
}

/// All parts, from the first one on.
fn count(file: &mut File, start: u64, kind: (u8, u32)) -> std::io::Result<u32> {
    const MUCH: usize = 1 << 18;
    let (mut n, mut at, mut is_sure) = (0, start, true);
    loop {
        let bytes = read_at(file, at, MUCH)?;
        let (mut i, is_last) = (0, bytes.len() < MUCH);
        // So much is left for the next time that a part and the beginning of another are never cut.
        while i + if is_last { 4 } else { 4096 } <= bytes.len() {
            let here = part(&bytes[i..]).filter(|p| p.kind == kind);
            match here.filter(|p| is_sure || bytes.get(i + p.size..).and_then(part).is_some_and(|next| next.kind == kind)) {
                Some(p) => {
                    (n, i, is_sure) = (n + 1, i + p.size, true);
                }
                None => (i, is_sure) = (i + 1, false),
            }
        }
        if is_last {
            return Ok(n);
        }
        at += i as u64;
    }
}

type Known = ((PathBuf, u64, Option<SystemTime>), Option<Vec<u8>>);
/// The last ones: a song is opened several times.
static KNOWN: Mutex<Vec<Known>> = Mutex::new(vec![]);

pub fn head(path: &Path, file: &mut File, start: u64) -> Vec<u8> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        return vec![];
    }
    let Ok(about) = file.metadata() else { return vec![] };
    let key = (path.to_path_buf(), about.len(), about.modified().ok());
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = known().iter().find(|k| k.0 == key) {
        return k.1.clone().unwrap_or_default();
    }
    let head = told(file, start);
    let mut known = known();
    if known.len() >= 16 {
        known.remove(0);
    }
    known.push((key, head.clone()));
    head.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::Source;

    /// Parts without any sound in them, each with so many kbit/s.
    fn silence(kbits: &[u32], kind: [u8; 2]) -> Vec<u8> {
        let of = KBITS[(kind[0] & 0x18 != 0x18) as usize];
        let one = |k: &u32| {
            let mut bytes = vec![0xff, kind[0], (of.iter().position(|x| x == k).unwrap() as u8) << 4 | kind[1], 0x44];
            bytes.resize(part(&bytes).unwrap().size, 0);
            bytes
        };
        kbits.iter().flat_map(one).collect()
    }

    fn heard(source: &mut Source) -> usize {
        let mut all = vec![];
        while source.read(&mut all).unwrap() {}
        all.len()
    }

    #[test]
    fn a_song_is_heard_to_its_end() {
        let folder = std::env::temp_dir().join(format!("mixtape-mp3-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let varied: Vec<u32> = [vec![320; 60], (0..900).map(|i| [64, 96, 128, 64][i % 4]).collect()].concat();
        let tag = [&b"ID3\x04\0\0\0\0\x02\0"[..], &[0; 256]].concat();
        // The kind, its samples in each part, and its rate. The first has a tag before it, the third one behind it.
        for (i, (kbits, kind, samples, rate)) in [(varied.clone(), [0xfb, 0], 1152, 44_100), (varied, [0xf3, 4], 576, 24_000), (vec![128; 700], [0xfb, 4], 1152, 48_000)].into_iter().enumerate() {
            let kbits: Vec<u32> = if samples == 576 { kbits.into_iter().map(|k| k.min(160)).collect() } else { kbits };
            let file = folder.join(format!("{i}.mp3"));
            let (before, behind) = (if i == 0 { &tag[..] } else { &[] }, if i == 2 { [&b"TAG"[..], &[b' '; 125]].concat() } else { vec![] });
            std::fs::write(&file, [before, &silence(&kbits, kind), &behind].concat()).unwrap();
            let all = kbits.len() * samples;
            for _ in 0..2 {
                let mut source = Source::open(&file, 0.0).unwrap();
                assert_eq!((source.seconds.map(|s| (s * rate as f64).round() as usize), source.rate), (Some(all), rate), "{i}");
                assert_eq!(heard(&mut source), all, "{i}");
            }
            // And from near its end.
            let at = all as f64 / rate as f64 - 2.0;
            let left = heard(&mut Source::open(&file, at).unwrap());
            assert!(left.abs_diff(2 * rate as usize) < 10, "{i}: {left}");
            assert!(crate::decode::same_sound(&file, &file).unwrap());
        }
        // What says it itself is left alone, and so is what is none.
        let mut said = told(&mut File::open(folder.join("1.mp3")).unwrap(), 0).unwrap();
        said.extend(silence(&[64; 30], [0xf3, 4]));
        std::fs::write(folder.join("3.mp3"), said).unwrap();
        std::fs::write(folder.join("4.mp3"), [7; 9000]).unwrap();
        std::fs::write(folder.join("5.mp3"), [0xff, 0xfb]).unwrap();
        for name in ["3.mp3", "4.mp3", "5.mp3"] {
            assert!(told(&mut File::open(folder.join(name)).unwrap(), 0).is_none(), "{name}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
