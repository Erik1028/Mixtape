//! WMA: Windows itself decodes it, on a thread of its own, elsewhere ffmpeg; and what such a file says of its song.

use std::fs::File;
use std::io::Read;
use std::path::Path;

pub const ENDINGS: [&str; 1] = ["wma"];

pub fn is_wma(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wma"))
}

/// From now on they can be played.
pub fn begin() {
    mixtape_player::decode::others(&ENDINGS, sound::open);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub composer: String,
    pub lyrics: String,
    pub year: u32,
    /// The number, and of how many.
    pub track: (u32, u32),
    pub disc: (u32, u32),
    pub seconds: f64,
    pub picture: Option<Vec<u8>>,
}

const HEADER: u128 = 0x6CCE6200AA00D9A611CF668E75B22630;
const FILE: u128 = 0x6553200CC000E48E11CFA9478CABDCA1;
const CONTENT: u128 = 0x6CCE6200AA00D9A611CF668E75B22633;
const MORE: u128 = 0x50A85EC9A000F09711D2E307D2D0A440;
const EXTENSION: u128 = 0x6553200CC000E38E11CFA92E5FBF03B5;
const LIBRARY: u128 = 0x5470454E131D41A149D1949844231C94;

/// None if it isn't such a file.
pub fn tags(path: &Path) -> Option<Tags> {
    let mut file = File::open(path).ok()?;
    let mut head = [0; 30];
    file.read_exact(&mut head).ok()?;
    let long = u64::from_le_bytes(*head[16..].first_chunk()?);
    // Large pictures are in it, but not more than that.
    if u128::from_le_bytes(*head.first_chunk()?) != HEADER || !(30..64 << 20).contains(&long) {
        return None;
    }
    let mut all = vec![];
    file.take(long - 30).read_to_end(&mut all).ok()?;
    let mut tags = Tags::default();
    parts(&all, &mut tags);
    Some(tags)
}

fn parts(mut all: &[u8], tags: &mut Tags) {
    while let Some((kind, size)) = number::<16>(all, 0).zip(number::<8>(all, 16)) {
        let Some(part) = all.get(24..size as usize) else { break };
        match kind {
            FILE => {
                let (long, ahead) = (number::<8>(part, 40).unwrap_or(0), number::<8>(part, 56).unwrap_or(0));
                tags.seconds = (long as f64 / 1e7 - ahead as f64 / 1e3).max(0.0);
            }
            CONTENT => {
                let long = |i: usize| number::<2>(part, i * 2).unwrap_or(0) as usize;
                let text = |from: usize, long: usize| part.get(from..from + long).map(text).unwrap_or_default();
                (tags.title, tags.artist) = (text(10, long(0)), text(10 + long(0), long(1)));
            }
            MORE => {
                let mut at = 2;
                while let Some(long) = number::<2>(part, at).map(|n| n as usize) {
                    let head = at + 2 + long;
                    let (Some(name), Some(kind), Some(size)) = (part.get(at + 2..head), number::<2>(part, head), number::<2>(part, head + 2)) else { break };
                    let Some(value) = part.get(head + 4..head + 4 + size as usize) else { break };
                    tags.take(&text(name), kind as u32, value);
                    at = head + 4 + size as usize;
                }
            }
            LIBRARY => {
                let mut at = 2;
                while let (Some(long), Some(kind), Some(size)) = (number::<2>(part, at + 4), number::<2>(part, at + 6), number::<4>(part, at + 8)) {
                    let (name, end) = (at + 12 + long as usize, at + 12 + long as usize + size as usize);
                    let (Some(says), Some(value)) = (part.get(at + 12..name), part.get(name..end)) else { break };
                    tags.take(&text(says), kind as u32, value);
                    at = end;
                }
            }
            EXTENSION => parts(part.get(22..).unwrap_or_default(), tags),
            _ => {}
        }
        all = &all[size as usize..];
    }
}

/// A number of so many bytes, the small end first.
fn number<const N: usize>(all: &[u8], at: usize) -> Option<u128> {
    let mut whole = [0; 16];
    whole[..N].copy_from_slice(all.get(at..at.checked_add(N)?)?);
    Some(u128::from_le_bytes(whole))
}

fn text(bytes: &[u8]) -> String {
    let all: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&all).trim().into()
}

impl Tags {
    fn take(&mut self, name: &str, kind: u32, value: &[u8]) {
        let says = || match kind {
            0 => text(value),
            2..=5 => number::<8>(&[value, &[0; 8]].concat(), 0).unwrap_or(0).to_string(),
            _ => String::new(),
        };
        // "3/12"
        let two = || {
            let all = says();
            let mut each = all.split('/').map(|n| n.trim().parse().unwrap_or(0));
            (each.next().unwrap_or(0), each.next().unwrap_or(0))
        };
        match name {
            "WM/AlbumTitle" => self.album = says(),
            "WM/AlbumArtist" => self.album_artist = says(),
            "WM/Genre" => self.genre = says(),
            "WM/Composer" => self.composer = says(),
            "WM/Lyrics" => self.lyrics = says(),
            "WM/Year" | "date" => self.year = says().get(..4).and_then(|y| y.parse().ok()).unwrap_or(0),
            "WM/TrackNumber" => self.track = two(),
            "WM/PartOfSet" => self.disc = two(),
            "WM/Picture" if self.picture.is_none() || value.first() == Some(&3) => {
                // What it shows, how long it is, its kind and a word about it, then the picture itself.
                let zero = |from: usize| value.get(from..)?.as_chunks::<2>().0.iter().position(|c| *c == [0, 0]).map(|i| from + i * 2 + 2);
                if let Some(at) = zero(5).and_then(zero) {
                    self.picture = Some(value[at..].to_vec());
                }
            }
            _ => {}
        }
    }
}

#[cfg(not(windows))]
mod sound {
    use mixtape_player::decode::{Sound, stereo};
    use std::io::Read;
    use std::path::Path;
    use std::process::{Child, ChildStdout, Stdio};

    /// ffmpeg writes a .wav that never ends; it stops by itself while nobody reads.
    struct Wma {
        ffmpeg: Child,
        from: ChildStdout,
        rate: u32,
        channels: usize,
        seconds: Option<f64>,
    }

    impl Sound for Wma {
        fn rate(&self) -> u32 {
            self.rate
        }

        fn seconds(&self) -> Option<f64> {
            self.seconds
        }

        fn read(&mut self, out: &mut Vec<[f32; 2]>) -> Result<bool, String> {
            let mut bytes = vec![];
            let most = (self.channels * 4 * 4096) as u64;
            (&mut self.from).take(most).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let samples: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            stereo(&samples, self.channels, out);
            Ok(bytes.len() as u64 == most)
        }
    }

    impl Drop for Wma {
        fn drop(&mut self) {
            let _ = self.ffmpeg.kill();
            let _ = self.ffmpeg.wait();
        }
    }

    pub fn open(path: &Path, at: f64) -> Result<Box<dyn Sound>, String> {
        let program = crate::copy::ffmpeg(crate::copy::CHOSEN.get().map(|c| c.as_path())).ok_or("ffmpeg is needed for it")?;
        let mut run = crate::outside::program(program);
        run.args(["-v", "quiet", "-nostdin", "-ss", &format!("{at:.6}"), "-i"]).arg(std::path::absolute(path).map_err(|e| e.to_string())?);
        run.args(["-map", "0:a:0", "-c:a", "pcm_f32le", "-f", "wav", "pipe:1"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut ffmpeg = run.spawn().map_err(|e| e.to_string())?;
        let from = ffmpeg.stdout.take().ok_or("it can't be read")?;
        let mut made = Wma { ffmpeg, from, rate: 0, channels: 0, seconds: super::tags(path).map(|t| t.seconds).filter(|s| *s > 0.0) };
        (made.rate, made.channels) = form(&mut made.from).filter(|(r, c)| *r > 0 && *c > 0).ok_or("it is damaged, or of a kind that isn't known")?;
        Ok(Box::new(made))
    }

    /// How many samples a second, and in how many channels; from then on it is only sound.
    fn form(from: &mut impl Read) -> Option<(u32, usize)> {
        let mut twelve = [0; 12];
        from.read_exact(&mut twelve).ok().filter(|_| twelve.starts_with(b"RIFF"))?;
        let mut found = None;
        loop {
            let mut head = [0; 8];
            from.read_exact(&mut head).ok()?;
            if head.starts_with(b"data") {
                return found;
            }
            let long = u32::from_le_bytes(head[4..].try_into().ok()?).next_multiple_of(2);
            let mut inside = vec![];
            from.take(long.min(1 << 20) as u64).read_to_end(&mut inside).ok()?;
            if head.starts_with(b"fmt ") && inside.len() >= 16 {
                found = Some((u32::from_le_bytes(inside[4..8].try_into().ok()?), u16::from_le_bytes([inside[2], inside[3]]) as usize));
            }
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod sound {
    use crate::reel::film::Begun;
    use mixtape_player::decode::{Sound, stereo};
    use std::path::Path;
    use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::core::{GUID, HSTRING};

    const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

    enum Piece {
        /// The first of all: how many samples a second, and how long it is.
        Form(u32, Option<f64>),
        Part(Vec<[f32; 2]>),
    }

    struct Wma {
        come: Receiver<Result<Piece, String>>,
        rate: u32,
        seconds: Option<f64>,
    }

    impl Sound for Wma {
        fn rate(&self) -> u32 {
            self.rate
        }

        fn seconds(&self) -> Option<f64> {
            self.seconds
        }

        fn read(&mut self, out: &mut Vec<[f32; 2]>) -> Result<bool, String> {
            match self.come.recv() {
                Ok(Ok(Piece::Part(part))) => out.extend(part),
                Ok(Ok(Piece::Form(..))) => {}
                Ok(Err(why)) => return Err(why),
                Err(_) => return Ok(false),
            }
            Ok(true)
        }
    }

    pub fn open(path: &Path, at: f64) -> Result<Box<dyn Sound>, String> {
        let (give, come) = sync_channel(4);
        let path = path.to_path_buf();
        // It ends when nobody takes anything any more.
        let run = move || {
            if let Err(why) = go(&path, at, &give) {
                let _ = give.send(Err(why));
            }
        };
        std::thread::Builder::new().name("wma".into()).spawn(run).map_err(|e| e.to_string())?;
        match come.recv() {
            Ok(Ok(Piece::Form(rate, seconds))) => Ok(Box::new(Wma { come, rate, seconds })),
            Ok(Err(why)) => Err(why),
            _ => Err("it is damaged".into()),
        }
    }

    fn go(path: &Path, at: f64, give: &SyncSender<Result<Piece, String>>) -> Result<(), String> {
        let _begun = Begun::new().ok_or("Windows has no decoder for it")?;
        let damaged = |_| "it is damaged, or of a kind that isn't known".to_string();
        // SAFETY: all of it stays on this thread and goes before `_begun`; what is given is there until it has answered.
        unsafe {
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None).map_err(damaged)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(damaged)?;
            reader.SetStreamSelection(SOUND, true).map_err(damaged)?;
            let kind = MFCreateMediaType().map_err(damaged)?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(damaged)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).map_err(damaged)?;
            reader.SetCurrentMediaType(SOUND, None, &kind).map_err(damaged)?;
            let form = || -> windows::core::Result<(u32, usize)> {
                let kind = reader.GetCurrentMediaType(SOUND)?;
                Ok((kind.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?, kind.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize))
            };
            let (rate, channels) = form().map_err(damaged)?;
            let long = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok());
            if give.send(Ok(Piece::Form(rate, long.map(|n| n as f64 / 1e7).filter(|s| *s > 0.0)))).is_err() {
                return Ok(());
            }
            if at > 0.0 {
                reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((at * 1e7) as i64)).map_err(damaged)?;
            }
            // It begins a little earlier than it was told to: so much is left out.
            let mut skip = None;
            loop {
                let (mut flags, mut time, mut sample) = (0, 0, None);
                reader.ReadSample(SOUND, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).map_err(damaged)?;
                if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0) as u32 != 0 {
                    return Err("it is damaged".into());
                }
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer().map_err(damaged)?;
                    let (mut first, mut long) = (std::ptr::null_mut(), 0);
                    buffer.Lock(&mut first, None, Some(&mut long)).map_err(damaged)?;
                    let bytes = if first.is_null() { &[][..] } else { std::slice::from_raw_parts(first, long as usize) };
                    let samples: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
                    let _ = buffer.Unlock();
                    let mut part = vec![];
                    stereo(&samples, channels, &mut part);
                    let left = skip.get_or_insert_with(|| ((at - time as f64 / 1e7).max(0.0) * rate as f64).round() as usize);
                    let out = part.len().min(*left);
                    *left -= out;
                    part.drain(..out);
                    if !part.is_empty() && give.send(Ok(Piece::Part(part))).is_err() {
                        return Ok(());
                    }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Track;
    use mixtape_player::decode::Source;

    /// How often it goes up through nothing in a second, from here on; and how much there is.
    fn heard(file: &Path, at: f64) -> (f64, f64) {
        let (mut source, mut all) = (Source::open(file, at).unwrap(), vec![]);
        while source.read(&mut all).unwrap() {}
        let rate = source.rate as f64;
        let ups = all.windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count();
        (ups as f64 / (all.len() as f64 / rate), all.len() as f64 / rate)
    }

    #[test]
    fn wma_and_opus_are_heard_and_say_what_they_are() {
        let Some(ffmpeg) = crate::copy::ffmpeg(None) else { return };
        begin();
        let folder = std::env::temp_dir().join(format!("mixtape-wma-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        image::RgbImage::from_pixel(90, 90, image::Rgb([200, 0, 0])).save(folder.join("red.png")).unwrap();
        let run = |args: &[&str]| assert!(crate::copy::tests::quiet(&ffmpeg).current_dir(&folder).args(["-v", "error", "-y"]).args(args).status().unwrap().success());
        // Three seconds of 440 Hz, then three of 880.
        let sound = ["-f", "lavfi", "-i", "aevalsrc='0.4*sin(2*PI*t*if(lt(t,3),440,880))':s=48000:d=6"];
        let says = ["-metadata", "title=Őszi szél", "-metadata", "artist=Zoltán", "-metadata", "album=Tél", "-metadata", "album_artist=Többen", "-metadata", "genre=Rock", "-metadata", "track=3/12", "-metadata", "date=1999"];
        run(&[&sound[..], &says, &["-c:a", "wmav2", "-ar", "44100", "a.wma"]].concat());
        run(&[&sound[..], &says, &["-c:a", "libopus", "b.opus"]].concat());
        for (name, rate) in [("a.wma", 44_100), ("b.opus", 48_000)] {
            let file = folder.join(name);
            let source = Source::open(&file, 0.0).unwrap();
            assert!(source.rate == rate && source.seconds.is_some_and(|s| (s - 6.0).abs() < 0.15), "{name} {:?}", source.seconds);
            drop(source);
            let (whole, long) = heard(&file, 0.0);
            assert!((whole - 660.0).abs() < 12.0 && (long - 6.0).abs() < 0.15, "{name} {whole} {long}");
            let (high, long) = heard(&file, 3.5);
            // ffmpeg begins in the middle of a piece, which crackles.
            assert!((high - 880.0).abs() < if cfg!(windows) { 5.0 } else { 12.0 } && (long - 2.5).abs() < 0.15, "{name} {high} {long}");
            let track = Track::read_one(&file);
            assert_eq!((track.title.as_str(), track.artist.as_str(), track.album.as_str(), track.album_artist.as_str(), track.year(), track.place % 1000), ("Őszi szél", "Zoltán", "Tél", "Többen", 1999, 3), "{name}");
            assert!((track.seconds - 6.0).abs() < 0.15, "{name} {}", track.seconds);
        }
        std::fs::write(folder.join("bad.wma"), "nothing").unwrap();
        assert!(Source::open(&folder.join("bad.wma"), 0.0).is_err() && tags(&folder.join("bad.wma")).is_none());
        // Cut short anywhere, it says less, and nothing breaks.
        let whole = std::fs::read(folder.join("a.wma")).unwrap();
        for n in (0..whole.len().min(6000)).step_by(7) {
            std::fs::write(folder.join("cut.wma"), &whole[..n]).unwrap();
            tags(&folder.join("cut.wma"));
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
