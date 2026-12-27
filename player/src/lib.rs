//! Mixtape's player. It plays one song after the other without a gap, told each time what follows, and says what it
//! does through events. The sound output is Windows' default one; if that goes away, the player finds the new one and
//! goes on where it was.

mod bars;
pub mod decode;
mod engine;
pub mod eq;
mod feed;
pub mod guard;
pub mod level;
mod mp3;
mod opus;
pub mod output;
mod resample;
pub use feed::EBB;
#[cfg(test)]
mod tests;

use engine::{Command, Engine};
use feed::{Controls, Feed};
use level::Levels;
use output::Output;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Instant;

/// A song to play. The caller gives each one an `id` of its own - also when the same file comes twice.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub id: u64,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// This one is heard now.
    Started(u64),
    /// This one can't be played, or not to its end. If it was the one that follows, another can be named.
    Failed { id: u64, why: String },
    /// The last song is over; paused.
    Ended,
    /// The output is gone. The player is getting another one.
    OutputLost(String),
    OutputBack,
    /// There was none for a good while; paused.
    NoOutput(String),
}

#[derive(Default)]
struct Now {
    playing: bool,
    id: Option<u64>,
    seconds: Option<f64>,
    /// Samples played, at which of them the song began, the second that was, samples in a second.
    clock: Option<(Arc<AtomicU64>, u64, f64, u32)>,
    /// So many times it was told to go elsewhere and isn't there yet: until then the clock shows where that is.
    seeks: u32,
}

/// Where the player is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub id: Option<u64>,
    pub playing: bool,
    pub at: f64,
    /// The length of the song, if its file says it.
    pub seconds: Option<f64>,
}

/// What tells where the player is, for whoever wants to keep up with it.
#[derive(Clone)]
pub struct Clock(Arc<Mutex<Now>>);

impl Clock {
    pub fn position(&self) -> Position {
        let now = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let at = now.clock.as_ref().map_or(0.0, |(played, start, at, rate)| at + played.load(Relaxed).saturating_sub(*start) as f64 / *rate as f64);
        Position { id: now.id, playing: now.playing, at: now.seconds.map_or(at, |s| at.min(s)), seconds: now.seconds }
    }
}

pub struct Player {
    commands: mpsc::Sender<Command>,
    controls: Arc<Controls>,
    now: Arc<Mutex<Now>>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// `tell` is called on the player's own thread. How loud songs are is remembered in the file `levels`.
    pub fn new(output: impl Output + 'static, levels: Option<PathBuf>, tell: impl Fn(Event) + Send + 'static) -> Player {
        Self::build(output, levels, tell).0
    }

    fn build(output: impl Output + 'static, levels: Option<PathBuf>, tell: impl Fn(Event) + Send + 'static) -> (Player, Arc<Mutex<Feed>>) {
        let (to_self, commands) = mpsc::channel();
        let controls = Arc::new(Controls::default());
        controls.set_volume(1.0);
        let now = Arc::new(Mutex::new(Now::default()));
        let feed = Arc::new(Mutex::new(Feed::new(controls.clone())));
        let start = Instant::now();
        let engine = {
            let (to_self, controls, feed, now) = (to_self.clone(), controls.clone(), feed.clone(), now.clone());
            move || {
                let (output, tell) = (Box::new(output), Box::new(tell));
                let engine = Engine {
                    commands, to_self, controls, feed, output, now, tell, rate: 0, line: None, next: None, open: None, opened: 0, tries: 0,
                    retry_at: start, calls: (0, start), paused_at: start, fade: 0.0, even: false, levels: Levels::new(levels),
                };
                engine.run()
            }
        };
        let thread = std::thread::Builder::new().name("player".into()).spawn(engine).expect("a thread");
        (Player { commands: to_self, controls, now, thread: Some(thread) }, feed)
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// Play a song from a second on, or only have it there, paused.
    pub fn start(&self, song: Song, at: f64, playing: bool) {
        self.send(Command::Start { song, at, playing });
    }

    /// What follows the song that is heard. It can be changed until it begins.
    pub fn set_next(&self, song: Option<Song>) {
        self.send(Command::Next(song));
    }

    pub fn seek(&self, seconds: f64) {
        {
            let mut now = self.now.lock().unwrap_or_else(|e| e.into_inner());
            now.clock = Some((Arc::default(), 0, seconds.max(0.0), 1));
            now.seeks += 1;
        }
        self.send(Command::Seek(seconds));
    }

    pub fn set_playing(&self, playing: bool) {
        // So it is from now on for whoever asks, even if a song is being opened still.
        self.now.lock().unwrap_or_else(|e| e.into_inner()).playing = playing;
        self.send(Command::Playing(playing));
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    /// 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.controls.set_volume(volume);
    }

    /// Fade each song into the next for so many seconds, 12 at most; 0 joins them without a gap.
    pub fn set_fade(&self, seconds: f64) {
        self.send(Command::Fade(seconds));
    }

    /// Play all songs equally loud.
    pub fn set_even(&self, even: bool) {
        self.send(Command::Even(even));
    }

    /// The equalizer's bands in dB (see [`eq`]), or None for off.
    pub fn set_eq(&self, bands: Option<[f32; eq::BANDS]>) {
        self.controls.set_eq(bands.unwrap_or_default());
    }

    /// Both channels the same.
    pub fn set_mono(&self, mono: bool) {
        self.controls.set_mono(mono);
    }

    /// Get quieter and quieter: after [`EBB`] seconds nothing is heard, but the song goes on until it is paused. False
    /// brings the sound back.
    pub fn set_ebb(&self, ebb: bool) {
        self.controls.set_ebb(ebb);
    }

    /// How strong the tones are now, from low to high, 0 to 1 each.
    pub fn bars<const N: usize>(&self) -> [f32; N] {
        bars::bars(&self.controls.heard.last())
    }

    pub fn position(&self) -> Position {
        self.clock().position()
    }

    pub fn clock(&self) -> Clock {
        Clock(self.now.clone())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
