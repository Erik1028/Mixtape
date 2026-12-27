//! How loud songs are, so that all can be played equally loud: measured over the whole song as broadcasters do it
//! (ITU-R BS.1770, as heard, without the quiet parts). What was measured is kept in a file, a line for each song.

use crate::decode::Source;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

/// All songs are played this loud, in LUFS - except those that can't be made louder without going over the top.
const TARGET: f32 = -14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// Loudness in LUFS.
    pub loudness: f32,
    /// The loudest sample.
    pub peak: f32,
}

impl Level {
    /// What to multiply the song by.
    pub fn gain(&self) -> f32 {
        let wanted = 10f32.powf((TARGET - self.loudness) / 20.0).clamp(0.1, 4.0);
        // Turning down is always possible, up only as far as there is room.
        if wanted > 1.0 { wanted.min(0.99 / self.peak.max(1e-6)).max(1.0) } else { wanted }
    }
}

/// Two filters that hear like an ear, in both sides.
struct Meter {
    k: [[f64; 5]; 2],
    z: [[[f64; 2]; 2]; 2],
    /// A tenth of a second.
    tenth: usize,
    n: usize,
    sum: f64,
    tenths: Vec<f64>,
    peak: f32,
}

impl Meter {
    fn new(rate: u32) -> Meter {
        let tan = |f: f64| (std::f64::consts::PI * f / rate as f64).tan();
        let (k, q) = (tan(1681.974450955533), 0.7071752369554196);
        let high = 10f64.powf(3.999843853973347 / 20.0);
        let band = high.powf(0.4996667741545416);
        let a0 = 1.0 + k / q + k * k;
        let shelf = [(high + band * k / q + k * k) / a0, 2.0 * (k * k - high) / a0, (high - band * k / q + k * k) / a0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
        let (k, q) = (tan(38.13547087602444), 0.5003270373238773);
        let a0 = 1.0 + k / q + k * k;
        let low = [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
        Meter { k: [shelf, low], z: Default::default(), tenth: (rate as usize / 10).max(1), n: 0, sum: 0.0, tenths: vec![], peak: 0.0 }
    }

    fn hear(&mut self, frames: &[[f32; 2]]) {
        for frame in frames {
            self.peak = self.peak.max(frame[0].abs()).max(frame[1].abs());
            for (x, z) in frame.iter().zip(&mut self.z) {
                let mut x = *x as f64;
                for (k, z) in self.k.iter().zip(z) {
                    let y = k[0] * x + z[0];
                    z[0] = k[1] * x - k[3] * y + z[1];
                    z[1] = k[2] * x - k[4] * y;
                    x = y;
                }
                self.sum += x * x;
            }
            self.n += 1;
            if self.n == self.tenth {
                self.tenths.push(self.sum / self.n as f64);
                (self.n, self.sum) = (0, 0.0);
            }
        }
    }

    /// The parts heard so far don't belong to what comes: no block over the seam.
    fn blocks(&mut self, blocks: &mut Vec<f64>) {
        blocks.extend(self.tenths.windows(4).map(|w| w.iter().sum::<f64>() / 4.0));
        self.tenths.clear();
        (self.n, self.sum) = (0, 0.0);
    }
}

fn result(blocks: &[f64], peak: f32) -> Option<Level> {
    let lufs = |power: f64| -0.691 + 10.0 * power.log10();
    let mean = |least: f64| {
        let loud: Vec<f64> = blocks.iter().copied().filter(|b| lufs(*b) > least).collect();
        (!loud.is_empty()).then(|| loud.iter().sum::<f64>() / loud.len() as f64)
    };
    // Silence doesn't count, nor what is far quieter than the rest.
    let loudness = lufs(mean(lufs(mean(-70.0)?) - 10.0)?);
    Some(Level { loudness: loudness as f32, peak })
}

/// The whole song.
pub fn measure(path: &Path) -> Option<Level> {
    let mut source = Source::open(path, 0.0).ok()?;
    let mut meter = Meter::new(source.rate);
    let mut frames = vec![];
    while source.read(&mut frames).unwrap_or(false) {
        meter.hear(&frames);
        frames.clear();
    }
    let mut blocks = vec![];
    meter.blocks(&mut blocks);
    result(&blocks, meter.peak)
}

/// A few parts of it: at once, and mostly less than one dB off.
fn glance(path: &Path) -> Option<Level> {
    let seconds = Source::open(path, 0.0).ok()?.seconds?;
    let (mut blocks, mut peak) = (vec![], 0.0f32);
    for part in [0.1, 0.25, 0.4, 0.55, 0.7, 0.85] {
        let Ok(mut source) = Source::open(path, seconds * part) else { continue };
        let mut meter = Meter::new(source.rate);
        let (mut frames, mut heard) = (vec![], 0);
        while heard < source.rate as usize * 3 / 2 && source.read(&mut frames).unwrap_or(false) {
            meter.hear(&frames);
            heard += frames.len();
            frames.clear();
        }
        meter.blocks(&mut blocks);
        peak = peak.max(meter.peak);
    }
    result(&blocks, peak)
}

/// Size and time of change: another file has other ones.
fn mark(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs()))
}

type Known = HashMap<PathBuf, ((u64, u64), Option<Level>)>;

/// The levels of all songs measured so far. Measuring goes on in a thread of its own, a song at a time.
pub struct Levels {
    known: Arc<Mutex<Known>>,
    ask: Mutex<Sender<PathBuf>>,
}

fn line(path: &Path, mark: (u64, u64), level: Option<Level>) -> String {
    let (loudness, peak) = level.map_or((f32::NAN, 0.0), |l| (l.loudness, l.peak));
    let mut line = String::new();
    let _ = writeln!(line, "{}\t{}\t{loudness:.2}\t{peak:.4}\t{}", mark.0, mark.1, path.display());
    line
}

fn read(file: &Path) -> Known {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let entry = |line: &str| {
        let mut parts = line.splitn(5, '\t');
        let mark = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let (loudness, peak): (f32, f32) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        Some((PathBuf::from(parts.next()?), (mark, loudness.is_finite().then_some(Level { loudness, peak }))))
    };
    text.lines().filter_map(entry).collect()
}

impl Levels {
    pub fn new(file: Option<PathBuf>) -> Levels {
        let known = Arc::new(Mutex::new(file.as_deref().map(read).unwrap_or_default()));
        let (ask, asked) = channel::<PathBuf>();
        let theirs = known.clone();
        std::thread::Builder::new().name("levels".into()).spawn(move || {
            for path in asked {
                let Some(mark) = mark(&path).filter(|m| theirs.lock().unwrap().get(&path).is_none_or(|k| k.0 != *m)) else { continue };
                let level = measure(&path);
                theirs.lock().unwrap().insert(path.clone(), (mark, level));
                if let Some(file) = &file {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::File::options().append(true).create(true).open(file).and_then(|mut f| f.write_all(line(&path, mark, level).as_bytes()));
                }
            }
        }).expect("a thread");
        Levels { known, ask: Mutex::new(ask) }
    }

    /// Measure this one when there is time.
    pub fn ask(&self, path: &Path) {
        let _ = self.ask.lock().unwrap().send(path.into());
    }

    /// What to multiply a song by: from its whole, or else from a few parts of it.
    pub fn gain(&self, path: &Path) -> f32 {
        let known = self.known.lock().unwrap().get(path).copied();
        let level = match known {
            Some((m, level)) if mark(path) == Some(m) => level,
            _ => {
                self.ask(path);
                glance(path)
            }
        };
        level.map_or(1.0, |l| l.gain())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, db: f64, seconds: f64) -> Vec<[f32; 2]> {
        let loud = 10f64.powf(db / 20.0);
        (0..(seconds * rate as f64) as usize).map(|i| ((i as f64 / rate as f64 * hz * std::f64::consts::TAU).sin() * loud) as f32).map(|s| [s, s]).collect()
    }

    fn loudness(rate: u32, parts: &[Vec<[f32; 2]>]) -> f32 {
        let (mut meter, mut blocks) = (Meter::new(rate), vec![]);
        parts.iter().for_each(|p| meter.hear(p));
        meter.blocks(&mut blocks);
        result(&blocks, meter.peak).unwrap().loudness
    }

    #[test]
    fn as_the_standard_says() {
        // EBU Tech 3341, cases 1 to 3: a tone at -23 is -23 LUFS, and quieter parts don't count.
        for rate in [44100, 48000, 96000] {
            let part = |db: f64, seconds: f64| tone(rate, 1000.0, db, seconds);
            assert!((loudness(rate, &[part(-23.0, 20.0)]) + 23.0).abs() < 0.1);
            assert!((loudness(rate, &[part(-33.0, 20.0)]) + 33.0).abs() < 0.1);
            assert!((loudness(rate, &[part(-36.0, 10.0), part(-23.0, 60.0), part(-36.0, 10.0)]) + 23.0).abs() < 0.1);
        }
        let (blocks, mut silent) = (vec![], Meter::new(48000));
        silent.hear(&[[0.0; 2]; 48000]);
        assert_eq!(result(&blocks, 0.0), None);
    }

    #[test]
    fn gains() {
        let gain = |loudness, peak| Level { loudness, peak }.gain();
        assert!((gain(-8.0, 1.0) - 0.501).abs() < 0.001);
        assert!((gain(-20.0, 0.3) - 1.995).abs() < 0.001);
        assert_eq!(gain(-20.0, 0.66), 1.5); // no more room
        assert_eq!(gain(-20.0, 1.2), 1.0);
        assert_eq!(gain(-60.0, 0.001), 4.0);
    }

    #[test]
    fn what_was_measured_is_remembered() {
        let file = std::env::temp_dir().join(format!("mixtape-levels-{}.txt", std::process::id()));
        let level = Level { loudness: -9.31, peak: 0.98 };
        let all = line(Path::new("C:/Zene/Őszi\u{a0}séta.flac"), (5, 6), Some(level)) + "damaged\n" + &line(Path::new("b.mp3"), (1, 2), None) + &line(Path::new("b.mp3"), (3, 2), Some(level));
        std::fs::write(&file, all).unwrap();
        let known = read(&file);
        assert_eq!(known.len(), 2);
        assert_eq!(known[Path::new("C:/Zene/Őszi\u{a0}séta.flac")], ((5, 6), Some(level)));
        assert_eq!(known[Path::new("b.mp3")], ((3, 2), Some(level)));
        std::fs::remove_file(&file).unwrap();
    }
}
