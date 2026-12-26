//! The player's own thread: decodes ahead into the ring the sound card empties, joins one song to the next, and keeps
//! the output alive.

use crate::decode::Source;
use crate::feed::{Controls, Feed, Ring};
use crate::output::{Output, Running};
use crate::resample::Resampler;
use crate::{Event, Now, Song};
use rtrb::{Producer, RingBuffer};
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
    /// Where in the song that is, in seconds.
    pub at: f64,
    pub seconds: Option<f64>,
}

/// One ring and what is in it. Another one is made after every jump.
pub(crate) struct Line {
    rate: u32,
    samples: Producer<[f32; 2]>,
    pub played: Arc<AtomicU64>,
    written: u64,
    /// Decoded but not in the ring yet, when that is full.
    ready: Vec<[f32; 2]>,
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
    pub next: Option<(Song, Option<Source>)>,
    pub open: Option<Box<dyn Running>>,
    /// Goes up with every output opened: what an earlier one still reports doesn't count.
    pub opened: u64,
    pub tries: usize,
    pub retry_at: Instant,
    pub calls: (u64, Instant),
    pub paused_at: Instant,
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
        let part = line.parts.iter().rev().find(|p| p.start <= played)?;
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
            rate: self.rate, samples, played: played.clone(), written: 0, ready: vec![], resampler: None,
            parts: vec![Part { song, start: 0, at, seconds: source.seconds }], told: 0, source: Some(source), ended: false,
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
            self.next = Some((after, None));
        }
        self.start(song, at.max(0.0));
        if let Some(line) = &mut self.line {
            line.told = told as usize; // it is no new song
        }
        if let Some((song, None)) = &self.next {
            self.set_next_source(song.clone());
        }
    }

    fn set_next(&mut self, song: Option<Song>) {
        let Some((heard, at, _)) = self.heard() else { return };
        let line = self.line.as_ref().expect("something is heard");
        let joined = line.parts.iter().position(|p| p.song.id == heard.id).and_then(|i| line.parts.get(i + 1)).map(|p| p.song.id);
        if let Some(joined) = joined {
            if song.as_ref().map(|s| s.id) == Some(joined) {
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
        match Source::open(&song.path, 0.0) {
            Ok(source) => self.next = Some((song, Some(source))),
            Err(why) => {
                self.next = None;
                (self.tell)(Event::Failed { id: song.id, why });
            }
        }
    }

    /// Decode until the ring is full or nothing is left.
    fn fill(&mut self) {
        let Some(line) = &mut self.line else { return };
        loop {
            let n = line.ready.len().min(line.samples.slots());
            for frame in line.ready.drain(..n) {
                let _ = line.samples.push(frame);
            }
            line.written += n as u64;
            if !line.ready.is_empty() {
                return;
            }
            if line.source.is_some() {
                if let Some(why) = line.decode() {
                    let id = line.parts.last().map_or(0, |p| p.song.id);
                    (self.tell)(Event::Failed { id, why });
                }
                continue;
            }
            // The song is through. What follows is joined to it: through the same filter if it has the same rate.
            let same_rate = |r: &Resampler| self.next.as_ref().and_then(|(_, s)| s.as_ref()).is_some_and(|s| s.rate == r.from);
            if line.resampler.as_ref().is_some_and(|r| !same_rate(r)) {
                // Nothing follows YET: it may still be named while the ring empties.
                let left = line.written - line.played.load(Relaxed);
                if self.next.is_none() && left > line.rate as u64 / 4 {
                    return;
                }
                line.resampler.take().expect("just seen").finish(&mut line.ready);
                continue;
            }
            match self.next.take() {
                Some((song, Some(source))) => {
                    line.ended = false;
                    let held = line.resampler.as_ref().map_or(0, |r| r.held());
                    let start = line.written + line.ready.len() as u64 + held;
                    line.parts.push(Part { song, start, at: 0.0, seconds: source.seconds });
                    line.source = Some(source);
                }
                _ => {
                    line.ended = true;
                    return;
                }
            }
        }
    }

    /// Tell what is heard, and when that changed.
    fn report(&mut self) {
        let Some(line) = &mut self.line else { return };
        let played = line.played.load(Relaxed);
        while line.parts.get(line.told).is_some_and(|p| p.start <= played) {
            // Only once it is really heard - except the one that waits, paused.
            (self.tell)(Event::Started(line.parts[line.told].song.id));
            line.told += 1;
        }
        if line.ended && played >= line.written && self.controls.playing.load(Relaxed) {
            self.set_playing(false);
            (self.tell)(Event::Ended);
        }
        let line = self.line.as_ref().expect("still there");
        if let Some(part) = line.parts.iter().rev().find(|p| p.start <= played) {
            let mut now = self.now.lock().unwrap();
            (now.id, now.seconds) = (Some(part.song.id), part.seconds);
            now.clock = Some((line.played.clone(), part.start, part.at, line.rate));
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
            if self.resampler.as_ref().is_none_or(|r| r.from != from)
                && let Some(mut old) = self.resampler.replace(Resampler::new(from, self.rate))
            {
                old.finish(&mut self.ready);
            }
            self.resampler.as_mut().expect("just made").push(&frames, &mut self.ready);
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
}
