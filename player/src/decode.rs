//! A song's file as stereo samples.

use crate::guard::guarded;
use crate::mp3;
use crate::opus::{self, Opus};
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::OnceLock;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

/// What can be played, by the ending of the file.
const ENDINGS: [&str; 13] = ["mp3", "flac", "m4a", "m4b", "mp4", "aac", "alac", "wav", "aif", "aiff", "ogg", "oga", "opus"];

/// Sound that somebody else decodes: Windows knows some kinds that nobody else does.
pub trait Sound: Send {
    fn rate(&self) -> u32;
    fn seconds(&self) -> Option<f64>;
    /// As [`Source::read`].
    fn read(&mut self, out: &mut Vec<[f32; 2]>) -> Result<bool, String>;
}

type Open = fn(&Path, f64) -> Result<Box<dyn Sound>, String>;

static OTHERS: OnceLock<(&'static [&'static str], Open)> = OnceLock::new();

/// Files with these endings are opened by `open`, so many seconds into them.
pub fn others(endings: &'static [&'static str], open: Open) {
    let _ = OTHERS.set((endings, open));
}

fn ends(path: &Path, endings: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// It can be played, by the ending of its name.
pub fn is_music(path: &Path) -> bool {
    ends(path, &ENDINGS) || OTHERS.get().is_some_and(|o| ends(path, o.0))
}

/// Damaged parts in a row before the rest of a file is given up.
const DAMAGED: usize = 200;

enum Decoder {
    Known(Box<dyn AudioDecoder>),
    Opus(Box<Opus>),
}

struct Parts {
    format: Box<dyn FormatReader>,
    decoder: Decoder,
    track: u32,
    time_base: Option<TimeBase>,
    samples: Vec<f32>,
}

enum From {
    File(Box<Parts>),
    /// A video without sound is silent as long as it is: so many frames are left.
    Silence(usize),
    Other(Box<dyn Sound>),
}

pub struct Source {
    from: From,
    pub rate: u32,
    /// As the file says it, if it does.
    pub seconds: Option<f64>,
    /// Decoded while opening.
    first: Vec<[f32; 2]>,
    /// Frames to leave out: a file can only be entered at certain places, maybe a little early.
    skip: usize,
}

impl Source {
    /// Open a song `at` seconds into it. It is certain then that it can be decoded.
    pub fn open(path: &Path, at: f64) -> Result<Source, String> {
        guarded(|| Source::begin(path, at)).unwrap_or_else(damaged)
    }

    fn begin(path: &Path, at: f64) -> Result<Source, String> {
        if let Some((_, open)) = OTHERS.get().filter(|o| ends(path, o.0)) {
            let other = open(path, at)?;
            return Ok(Source { rate: other.rate(), seconds: other.seconds(), from: From::Other(other), first: vec![], skip: 0 });
        }
        let format = reader(path)?;
        let Some(track) = format.default_track(TrackType::Audio) else { return Source::silent(format, at) };
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("this kind of sound isn't known")?;
        let (decoder, ahead) = if params.codec == CODEC_ID_OPUS {
            let opus = Opus::new(params.extra_data.as_deref().unwrap_or_default())?;
            let ahead = opus.ahead;
            (Decoder::Opus(Box::new(opus)), ahead)
        } else {
            (Decoder::Known(symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(plain)?), 0)
        };
        let length = track.time_base.zip(track.duration).and_then(|(base, d)| base.calc_duration(d));
        let by_frames = track.num_frames.zip(params.sample_rate).map(|(n, rate)| n as f64 / rate as f64);
        let mut source = Source {
            seconds: length.map(|t| t.as_secs_f64()).or(by_frames).map(|s| s - ahead as f64 / opus::RATE as f64).filter(|s| *s > 0.0),
            rate: params.sample_rate.unwrap_or(0),
            from: From::File(Box::new(Parts { track: track.id, time_base: track.time_base, format, decoder, samples: vec![] })),
            first: vec![],
            skip: ahead,
        };
        if at > 0.0 {
            source.seek(at)?;
        }
        let mut first = vec![];
        while first.is_empty() && source.go_on(&mut first)? {}
        if first.is_empty() && at <= 0.0 {
            return Err("there is no sound in it".into());
        }
        source.first = first;
        Ok(source)
    }

    fn silent(format: Box<dyn FormatReader>, at: f64) -> Result<Source, String> {
        let track = format.default_track(TrackType::Video).ok_or("there is no sound in it")?;
        let long = track.time_base.zip(track.duration).and_then(|(base, d)| base.calc_duration(d)).map(|t| t.as_secs_f64()).filter(|s| *s > 0.0).ok_or("there is no sound in it")?;
        let left = ((long - at).max(0.0) * 48_000.0) as usize;
        Ok(Source { from: From::Silence(left), rate: 48_000, seconds: Some(long), first: vec![], skip: 0 })
    }

    fn seek(&mut self, at: f64) -> Result<(), String> {
        let From::File(parts) = &mut self.from else { return Ok(()) };
        // Where that is in the file, and how much earlier to begin.
        let (place, before) = match &parts.decoder {
            Decoder::Known(_) => (at, 0.0),
            Decoder::Opus(o) => Some(at + o.ahead as f64 / opus::RATE as f64).map(|p| (p, opus::BEFORE.min(p))).unwrap_or_default(),
        };
        let time = Time::try_from_secs_f64(place - before).ok_or("not a time")?;
        match parts.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(parts.track) }) {
            Ok(there) => {
                match &mut parts.decoder {
                    Decoder::Known(d) => d.reset(),
                    Decoder::Opus(o) => o.reset(),
                }
                let early = there.required_ts.get().saturating_sub(there.actual_ts.get()).max(0) as f64;
                let seconds = parts.time_base.map_or(0.0, |b| early * b.numer.get() as f64 / b.denom.get() as f64);
                self.skip = ((seconds + before) * self.rate as f64).round() as usize;
                Ok(())
            }
            // Past the end: nothing more to play, which is no fault of the file.
            Err(Error::SeekError(_)) if self.seconds.is_some_and(|s| at >= s - 0.5) => {
                self.skip = usize::MAX;
                Ok(())
            }
            // The same, as FLAC says it; or the file was cut short before that place.
            Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => {
                self.skip = usize::MAX;
                Ok(())
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// Append the next part of the song. False once there is none. After an error there is nothing more to come.
    pub fn read(&mut self, out: &mut Vec<[f32; 2]>) -> Result<bool, String> {
        guarded(|| self.go_on(out)).unwrap_or_else(damaged)
    }

    fn go_on(&mut self, out: &mut Vec<[f32; 2]>) -> Result<bool, String> {
        if !self.first.is_empty() {
            out.append(&mut self.first);
            return Ok(true);
        }
        let parts = match &mut self.from {
            From::File(parts) => parts,
            From::Silence(left) => {
                let n = (*left).min(4096);
                *left -= n;
                out.resize(out.len() + n, [0.0; 2]);
                return Ok(n > 0);
            }
            From::Other(other) => return other.read(out),
        };
        let mut damaged = 0;
        loop {
            let packet = match parts.format.next_packet() {
                Ok(Some(packet)) if packet.track_id == parts.track => packet,
                Ok(Some(_)) => continue,
                Ok(None) | Err(Error::ResetRequired) => return Ok(false),
                Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false), // cut short
                Err(Error::DecodeError(_)) if damaged < DAMAGED => {
                    damaged += 1;
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            };
            let samples = &mut parts.samples;
            let channels = match &mut parts.decoder {
                Decoder::Known(decoder) => match decoder.decode(&packet) {
                    Ok(sound) => {
                        self.rate = sound.spec().rate();
                        samples.resize(sound.samples_interleaved(), 0.0);
                        sound.copy_to_slice_interleaved(&mut *samples);
                        Some(sound.spec().channels().count())
                    }
                    Err(Error::DecodeError(_)) => None,
                    Err(e) => return Err(e.to_string()),
                },
                Decoder::Opus(opus) => opus.decode(&packet.data, samples).inspect(|channels| {
                    // What only fills up the last packet.
                    samples.truncate(samples.len().saturating_sub(packet.trim_end.get() as usize * channels));
                }),
            };
            let Some(channels) = channels else {
                if damaged >= DAMAGED {
                    return Err("it is damaged".into());
                }
                damaged += 1;
                continue;
            };
            let frames = samples.len() / channels.max(1);
            let skip = self.skip.min(frames);
            if self.skip != usize::MAX {
                self.skip -= skip;
            }
            if skip < frames {
                stereo(&samples[skip * channels..], channels, out);
                return Ok(true);
            }
        }
    }
}

/// A file from behind the tag that many songs begin with. Letters and pictures may look like the beginning of a sound:
/// "All" in one kind of tag is a fine beginning of an MP1.
struct Behind {
    file: File,
    start: u64,
    /// What is read before that, and how far it is read.
    head: Vec<u8>,
    at: u64,
}

impl Behind {
    fn tag(path: &Path) -> std::io::Result<Behind> {
        let mut file = File::open(path)?;
        let long = file.metadata()?.len();
        let mut start = 0;
        // Now and then there are two of them.
        loop {
            let mut head = [0; 10];
            file.seek(SeekFrom::Start(start))?;
            let is_tag = file.read_exact(&mut head).is_ok() && head.starts_with(b"ID3") && head[6..].iter().all(|b| *b < 0x80);
            let size = head[6..].iter().fold(0, |n, b| n << 7 | *b as u64) + if head[5] & 0x10 != 0 { 20 } else { 10 };
            if !is_tag || start + size >= long {
                break;
            }
            start += size;
        }
        let head = mp3::head(path, &mut file, start);
        file.seek(SeekFrom::Start(start))?;
        Ok(Behind { file, start, head, at: 0 })
    }
}

impl Read for Behind {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let n = match self.head.get(self.at as usize..).filter(|left| !left.is_empty()) {
            Some(mut left) => left.read(to)?,
            None => self.file.read(to)?,
        };
        self.at += n as u64;
        Ok(n)
    }
}

impl Seek for Behind {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
            SeekFrom::End(n) => self.byte_len().and_then(|long| long.checked_add_signed(n)),
        };
        let at = at.ok_or(ErrorKind::InvalidInput)?;
        self.file.seek(SeekFrom::Start(self.start.saturating_add(at.saturating_sub(self.head.len() as u64))))?;
        self.at = at;
        Ok(at)
    }
}

impl MediaSource for Behind {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.file.metadata().ok().map(|m| m.len().saturating_sub(self.start) + self.head.len() as u64)
    }
}

fn reader(path: &Path) -> Result<Box<dyn FormatReader>, String> {
    let file = Behind::tag(path).map_err(|e| e.to_string())?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ending) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ending);
    }
    symphonia::default::get_probe().probe(&hint, stream, FormatOptions::default(), MetadataOptions::default()).map_err(plain)
}

/// The sound in two files is the same to the last bit, whatever else they say. It isn't decoded for that. An error if one
/// of them can't be read, or not now.
pub fn same_sound(a: &Path, b: &Path) -> Result<bool, String> {
    guarded(|| is_same_sound(a, b)).unwrap_or_else(damaged)
}

fn damaged<T>() -> Result<T, String> {
    Err("it is damaged".into())
}

fn is_same_sound(a: &Path, b: &Path) -> Result<bool, String> {
    let (mut a, mut b) = (reader(a)?, reader(b)?);
    let kind = |f: &dyn FormatReader| f.default_track(TrackType::Audio).map(|t| (t.id, t.time_base, t.num_frames, t.codec_params.as_ref().and_then(|p| p.audio()).map(|p| (p.codec, p.sample_rate, p.extra_data.clone()))));
    if kind(&*a).is_none() || kind(&*a) != kind(&*b) {
        return Ok(false);
    }
    let cut_short = |e: &Error| matches!(e, Error::IoError(e) if e.kind() == ErrorKind::UnexpectedEof);
    let mut any = false;
    loop {
        match (a.next_packet(), b.next_packet()) {
            (Ok(Some(x)), Ok(Some(y))) if (x.track_id, &x.data, x.dur, x.trim_start, x.trim_end) == (y.track_id, &y.data, y.dur, y.trim_start, y.trim_end) => any = true,
            (Ok(None), Ok(None)) => return Ok(any),
            (Err(x), Err(y)) if cut_short(&x) && cut_short(&y) => return Ok(any),
            (Err(e), Ok(_)) | (Ok(_), Err(e)) => return Err(e.to_string()),
            _ => return Ok(false),
        }
    }
}

/// Why a file can't be opened, for people.
fn plain(e: Error) -> String {
    match e {
        Error::Unsupported(_) => "it is damaged, or of a kind that isn't known".into(),
        Error::IoError(e) if e.kind() == ErrorKind::UnexpectedEof => "it is cut short".into(),
        Error::IoError(e) => e.to_string(),
        _ => "it is damaged".into(),
    }
}

/// Any number of channels as two. In surround sound the centre and the back go into both, all turned down so that
/// nothing can get too loud.
pub fn stereo(samples: &[f32], channels: usize, out: &mut Vec<[f32; 2]>) {
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match channels {
        0 => {}
        1 => out.extend(samples.iter().map(|s| [*s, *s])),
        2 => out.extend(samples.as_chunks::<2>().0),
        n => out.extend(samples.chunks_exact(n).map(|f| {
            let at = |i: usize| f.get(i).copied().unwrap_or(0.0) * HALF;
            // Left, right, centre, bass, then the back; with four or fewer there is no bass, with four no centre.
            let (centre, back) = if n == 4 { (0.0, 2) } else { (at(2), 4) };
            let quiet = 1.0 / (1.0 + if n == 4 { 1.0 } else { 2.0 } * HALF);
            [(f[0] + centre + at(back)) * quiet, (f[1] + centre + at(back + 1)) * quiet]
        })),
    }
}
