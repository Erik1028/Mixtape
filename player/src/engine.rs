//! The player's own thread: decodes ahead into the ring the sound card empties, joins one song to the next, and keeps
//! the output alive.

use crate::decode::Source;
use crate::feed::{Controls, Feed, Ring};
use crate::level::Levels;
use crate::output::{Output, Running};
use crate::resample::Resampler;
use crate::{Event, Now, Song};
use rtrb::{Producer, RingBuffer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Command {
    /// Play (or only show, paused) a song from a second on.
    Start { song: Song, at: f64, playing: bool },
    /// What follows it.
    Next(Option<Song>),
    Seek(f64),
    Playing(bool),
    /// Seconds one song fades into the next; 0 for none.
    Fade(f64),
    /// All songs equally loud.
    Even(bool),
    Stop,
    /// From the output: it is over, and which one it was.
    Lost(u64, String),
    Quit,
}

/// Decoded ahead, in seconds.
const AHEAD: f64 = 2.0;
/// Seconds between tries to get the output back; after the last the music is paused.
const RETRY: [f64; 9] = [0.0, 0.3, 0.6, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
/// An output that asks for nothing this long hangs.
const HANGS: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 3000 });
/// Paused this long, the output is given back to Windows.
const LET_GO: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 3000 });
/// The tests don't wait as long.
const PACE: f64 = if cfg!(test) { 0.01 } else { 1.0 };

/// A song (or its rest) in the ring.
pub(crate) struct Part {
    pub song: Song,
    /// Its first sample in the ring, counted from the ring's beginning.
    pub start: u64,
    /// From here on it is the one that is shown: in a fade that is the middle.
    pub shown: u64,
    /// Where in the song `start` is, in seconds.
    pub at: f64,
    pub seconds: Option<f64>,
}

/// The end of a song while the next one is already heard.
struct Over {
    frames: VecDeque<[f32; 2]>,
    /// How long the fade is, in samples.
    long: usize,
}

/// One ring and what is in it. Another one is made after every jump.
pub(crate) struct Line {
    rate: u32,
    samples: Producer<[f32; 2]>,
    pub played: Arc<AtomicU64>,
    written: u64,
    /// Decoded but not in the ring yet: because that is full, or because it may be the song's end, which the next one
    /// is to fade over.
    ready: VecDeque<[f32; 2]>,
    over: Option<Over>,
    /// How loud the song is made.
    gain: f32,
    resampler: Option<Resampler>,
    parts: Vec<Part>,
    /// The first of `parts` the listener was not told about yet.
    told: usize,
    /// The song being decoded; None when the last one is through.
    source: Option<Source>,
    /// Everything is written and nothing follows.
    ended: bool,
}

pub(crate) struct Engine {
    pub commands: Receiver<Command>,
    pub to_self: Sender<Command>,
    pub controls: Arc<Controls>,
    pub feed: Arc<Mutex<Feed>>,
    pub output: Box<dyn Output>,
    pub now: Arc<Mutex<Now>>,
    pub tell: Box<dyn Fn(Event) + Send>,
    pub rate: u32,
    pub line: Option<Line>,
    pub next: Option<(Song, Source)>,
    pub open: Option<Box<dyn Running>>,
    /// Goes up with every output opened: what an earlier one still reports doesn't count.
    pub opened: u64,
    pub tries: usize,
    pub retry_at: Instant,
    pub calls: (u64, Instant),
    pub paused_at: Instant,
    pub fade: f64,
    /// All songs equally loud.
    pub even: bool,
    pub levels: Levels,
}

impl Engine {
    pub fn run(mut self) {
        loop {
            // Awake only as often as there is something to do: the ring holds two seconds.
            let wait = if !self.playing() && self.open.is_none() { Duration::from_secs(3600) } else { Duration::from_millis(50) };
            match self.commands.recv_timeout(wait) {
                Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(command) => self.obey(command),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.keep_output();
            self.fill();
            self.report();
        }
    }

    fn playing(&self) -> bool {
        self.controls.playing.load(Relaxed)
    }

    fn set_playing(&mut self, playing: bool) {
        if playing != self.playing() {
            self.controls.playing.store(playing, Relaxed);
            self.paused_at = Instant::now();
            self.calls.1 = Instant::now();
        }
        self.now.lock().unwrap().playing = playing;
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Start { song, at, playing } => {
                self.next = None;
                self.tries = 0;
                self.set_playing(playing);
                self.start(song, at);
            }
            Command::Next(song) => self.set_next(song),
            Command::Seek(at) => {
                if let Some((song, _, _)) = self.heard() {
                    self.start_again(song, at);
                }
                let mut now = self.now.lock().unwrap();
                now.seeks = now.seeks.saturating_sub(1);
            }
            Command::Playing(playing) => {
                // At the end of the last song, play means once more.
                if playing && self.line.as_ref().is_some_and(|l| l.ended && l.played.load(Relaxed) >= l.written) && let Some((song, _, _)) = self.heard() {
                    self.start(song, 0.0);
                }
                self.tries = 0;
                self.retry_at = Instant::now();
                self.set_playing(playing && self.line.is_some());
            }
            Command::Fade(seconds) => self.fade = seconds.clamp(0.0, 12.0),
            Command::Even(even) if even != self.even => {
                self.even = even;
                // What is decoded has the old loudness.
                if let Some((song, at, _)) = self.heard() {
                    self.start_again(song, at);
                }
            }
            Command::Even(_) => {}
            Command::Stop => {
                self.set_playing(false);
                (self.line, self.next, self.open) = (None, None, None);
                *self.now.lock().unwrap() = Now::default();
            }
            Command::Lost(which, why) if which == self.opened && self.open.is_some() => self.lost(&why),
            Command::Lost(..) | Command::Quit => {}
        }
    }

    // ---- the songs ----

    /// The song that is heard now, the second it is at, and its length.
    fn heard(&self) -> Option<(Song, f64, Option<f64>)> {
        let line = self.line.as_ref()?;
        let played = line.played.load(Relaxed);
        let part = line.parts.iter().rev().find(|p| p.shown <= played)?;
        Some((part.song.clone(), part.at + (played - part.start) as f64 / line.rate as f64, part.seconds))
    }

    fn start(&mut self, song: Song, at: f64) {
        if self.rate == 0 {
            // The first song: which rate, only the output can tell. Without one it is a guess, put right later.
            self.rate = self.output.find().unwrap_or(48000);
        }
        let source = match Source::open(&song.path, at) {
            Ok(source) => source,
            Err(why) => {
                self.set_playing(false);
                self.line = None;
                (self.tell)(Event::Failed { id: song.id, why });
                return;
            }
        };
        let (samples, taken) = RingBuffer::new((self.rate as f64 * AHEAD) as usize);
        let played = Arc::new(AtomicU64::new(0));
        let mut line = Line {
            rate: self.rate, samples, played: played.clone(), written: 0, ready: VecDeque::new(), over: None, gain: self.gain(&song), resampler: None,
            parts: vec![Part { song, start: 0, shown: 0, at, seconds: source.seconds }], told: 0, source: Some(source), ended: false,
        };
        // A little in the ring before it is needed.
        for _ in 0..4 {
            line.decode();
        }
        self.line = Some(line);
        self.fill();
        self.controls.go_on_with(Ring { samples: taken, played });
    }

    /// The same song from another place (or for another output): what follows it stays.
    fn start_again(&mut self, song: Song, at: f64) {
        let after = self.line.as_mut().and_then(|l| l.parts.iter().position(|p| p.song.id == song.id).and_then(|i| l.parts.get(i + 1)).map(|p| p.song.clone()));
        let told = self.line.as_ref().is_some_and(|l| l.told > 0);
        if let Some(after) = after {
            self.set_next_source(after); // before the start, which may reach the end of the song at once
        }
        self.start(song, at.max(0.0));
        if let Some(line) = &mut self.line {
            line.told = told as usize; // it is no new song
        }
    }

    fn set_next(&mut self, song: Option<Song>) {
        let Some((heard, at, _)) = self.heard() else { return };
        let line = self.line.as_ref().expect("something is heard");
        let joined = line.parts.iter().position(|p| p.song.id == heard.id).and_then(|i| line.parts.get(i + 1));
        if let Some(joined) = joined {
            // Too late when it can be heard already: then it is the next one, whatever was wished.
            if song.as_ref().map(|s| s.id) == Some(joined.song.id) || joined.start <= line.played.load(Relaxed) {
                return;
            }
            // Another one is in the ring already: once more from here, without it.
            self.next = None;
            let told = line.told;
            self.start(heard, at);
            if let Some(line) = &mut self.line {
                line.told = told.min(1);
            }
        }
        self.next = None;
        if let Some(song) = song {
            self.set_next_source(song);
        }
    }

    fn set_next_source(&mut self, song: Song) {
        if self.even {
            self.levels.ask(&song.path); // known by the time it is needed
        }
        match Source::open(&song.path, 0.0) {
            Ok(source) => self.next = Some((song, source)),
            Err(why) => {
                self.next = None;
                (self.tell)(Event::Failed { id: song.id, why });
            }
        }
    }

    /// What to multiply a song by.
    fn gain(&self, song: &Song) -> f32 {
        if self.even { self.levels.gain(&song.path) } else { 1.0 }
    }

    /// Decode until the ring is full or nothing is left.
    fn fill(&mut self) {
        let Some(line) = &mut self.line else { return };
        let fade = (self.fade * line.rate as f64) as usize;
        loop {
            // The last seconds stay here: any moment they may turn out to be the end, which the next song fades over.
            let held = if line.source.is_some() || self.next.is_some() { fade } else { 0 };
            // At the end, with nothing following YET: it may still be named while the ring empties.
            let waits = line.source.is_none() && self.next.is_none() && line.written - line.played.load(Relaxed) > line.rate as u64 / 4;
            let n = if waits && fade > 0 { 0 } else { line.ready.len().saturating_sub(held).min(line.samples.slots()) };
            for frame in line.ready.drain(..n) {
                let _ = line.samples.push(frame);
            }
            line.written += n as u64;
            if line.samples.slots() == 0 || waits {
                return;
            }
            if line.source.is_some() {
                if let Some(why) = line.decode() {
                    let id = line.parts.last().map_or(0, |p| p.song.id);
                    (self.tell)(Event::Failed { id, why });
                }
                continue;
            }
            // The song is through. Without a fade, what follows goes through the same filter if it has the same rate:
            // then there is no seam at all.
            let same_rate = |r: &Resampler| self.next.as_ref().is_some_and(|(_, s)| s.rate == r.from);
            if line.resampler.as_ref().is_some_and(|r| fade > 0 || !same_rate(r)) {
                line.finish();
                continue;
            }
            let Some((song, source)) = self.next.take() else {
                if !line.ready.is_empty() {
                    continue;
                }
                line.ended = true;
                return;
            };
            line.gain = if self.even { self.levels.gain(&song.path) } else { 1.0 };
            line.ended = false;
            // No longer than half of the song that comes: it has an end to fade, too.
            let half = source.seconds.map_or(usize::MAX, |s| (s * line.rate as f64 / 2.0) as usize);
            let long = fade.min(line.ready.len()).min(half);
            if long > 0 {
                line.over = Some(Over { frames: line.ready.split_off(line.ready.len() - long), long });
            }
            let held = line.resampler.as_ref().map_or(0, |r| r.held());
            let start = line.written + line.ready.len() as u64 + held;
            line.parts.push(Part { song, start, shown: start + long as u64 / 2, at: 0.0, seconds: source.seconds });
            line.source = Some(source);
        }
    }

    /// Tell what is heard, and when that changed.
    fn report(&mut self) {
        let Some(line) = &mut self.line else { return };
        let played = line.played.load(Relaxed);
        while line.parts.get(line.told).is_some_and(|p| p.shown <= played) {
            // Only once it is really heard - except the one that waits, paused.
            (self.tell)(Event::Started(line.parts[line.told].song.id));
            line.told += 1;
        }
        if line.ended && played >= line.written && self.controls.playing.load(Relaxed) {
            self.set_playing(false);
            (self.tell)(Event::Ended);
        }
        let line = self.line.as_ref().expect("still there");
        if let Some(part) = line.parts.iter().rev().find(|p| p.shown <= played) {
            let mut now = self.now.lock().unwrap();
            (now.id, now.seconds) = (Some(part.song.id), part.seconds);
            if now.seeks == 0 {
                now.clock = Some((line.played.clone(), part.start, part.at, line.rate));
            }
        }
    }

    // ---- the output ----

    fn lost(&mut self, why: &str) {
        self.open = None;
        self.tries = 0;
        self.retry_at = Instant::now();
        if self.playing() {
            (self.tell)(Event::OutputLost(why.into()));
        }
    }

    fn keep_output(&mut self) {
        if !self.playing() {
            if self.open.is_some() && self.controls.silent.load(Relaxed) && self.paused_at.elapsed() > LET_GO {
                self.open = None;
            }
            return;
        }
        if self.open.is_some() {
            let calls = self.controls.calls.load(Relaxed);
            if calls != self.calls.0 {
                self.calls = (calls, Instant::now());
            } else if self.calls.1.elapsed() > HANGS {
                self.lost("it stands still");
            }
        }
        if self.open.is_none() && Instant::now() >= self.retry_at {
            match self.open_output() {
                Ok(()) => {
                    if self.tries > 0 {
                        (self.tell)(Event::OutputBack);
                    }
                    self.tries = 0;
                }
                Err(why) => {
                    self.tries += 1;
                    match RETRY.get(self.tries) {
                        Some(wait) => self.retry_at = Instant::now() + Duration::from_secs_f64(*wait * PACE),
                        None => {
                            self.set_playing(false);
                            (self.tell)(Event::NoOutput(why));
                        }
                    }
                }
            }
        }
    }

    fn open_output(&mut self) -> Result<(), String> {
        let rate = self.output.find()?;
        if rate != self.rate {
            // Another device, another rate: what was decoded for the last one is of no use.
            self.rate = rate;
            if let Some((song, at, _)) = self.heard() {
                self.start_again(song, at);
            }
        }
        self.feed.lock().unwrap_or_else(|e| e.into_inner()).restart();
        self.opened += 1;
        let (to_self, which) = (self.to_self.clone(), self.opened);
        let lost = Box::new(move |why| drop(to_self.send(Command::Lost(which, why))));
        self.open = Some(self.output.open(self.feed.clone(), lost)?);
        self.calls = (self.controls.calls.load(Relaxed), Instant::now());
        Ok(())
    }
}

impl Line {
    /// The next part of the song into `ready`. Why, if the rest of the song can't be played.
    fn decode(&mut self) -> Option<String> {
        let source = self.source.as_mut()?;
        let mut frames = vec![];
        let more = source.read(&mut frames);
        if !frames.is_empty() {
            let from = source.rate;
            if self.gain != 1.0 {
                frames.iter_mut().for_each(|f| *f = f.map(|s| s * self.gain));
            }
            if self.resampler.as_ref().is_some_and(|r| r.from != from) {
                self.finish();
            }
            let mut out = vec![];
            self.resampler.get_or_insert_with(|| Resampler::new(from, self.rate)).push(&frames, &mut out);
            self.take(&out);
        }
        match more {
            Ok(true) => None,
            Ok(false) => {
                self.source = None;
                None
            }
            Err(why) => {
                self.source = None;
                Some(why)
            }
        }
    }

    /// What is left in the filter, and of the song before if this one was over sooner.
    fn finish(&mut self) {
        let mut out = vec![];
        if let Some(mut resampler) = self.resampler.take() {
            resampler.finish(&mut out);
        }
        self.take(&out);
        if self.source.is_none() && let Some(over) = &self.over {
            self.take(&vec![[0.0; 2]; over.frames.len()]);
        }
    }

    /// Put it to what is ready, mixed with the end of the song before.
    fn take(&mut self, frames: &[[f32; 2]]) {
        let Some(over) = &mut self.over else { return self.ready.extend(frames) };
        for frame in frames {
            let Some(old) = over.frames.pop_front() else {
                self.ready.push_back(*frame);
                continue;
            };
            // Equal power: as loud in the middle as at both ends.
            let part = 1.0 - (over.frames.len() as f32 + 0.5) / over.long as f32;
            let (up, down) = (part * std::f32::consts::FRAC_PI_2).sin_cos();
            self.ready.push_back([frame[0] * up + old[0] * down, frame[1] * up + old[1] * down]);
        }
        if over.frames.is_empty() {
            self.over = None;
        }
    }
}
