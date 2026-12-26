//! What the sound card takes its samples from. This side runs on the sound card's own thread: it never waits, never
//! allocates, and every change of loudness is a short ramp, so that nothing clicks.

use crate::eq::{BANDS, Eq, Limiter};
use rtrb::Consumer;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// Samples decoded ahead, and how many of them were played.
pub struct Ring {
    pub samples: Consumer<[f32; 2]>,
    pub played: Arc<AtomicU64>,
}

/// Set by the player, read by the sound card's thread.
#[derive(Default)]
pub struct Controls {
    pub playing: AtomicBool,
    volume: AtomicU32,
    /// The equalizer, in dB; all 0 when it is off.
    eq: [AtomicU32; BANDS],
    /// Another ring to go on with: after a jump, or another song.
    next: Mutex<Option<Ring>>,
    has_next: AtomicBool,
    /// Goes up with every call from the sound card: when it stops, the output hangs.
    pub calls: AtomicU64,
    /// Nothing is heard: paused, and the ramp down is over.
    pub silent: AtomicBool,
}

impl Controls {
    pub fn set_volume(&self, volume: f32) {
        self.volume.store(volume.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    pub fn set_eq(&self, db: [f32; BANDS]) {
        self.eq.iter().zip(db).for_each(|(to, db)| to.store(db.clamp(-crate::eq::MOST, crate::eq::MOST).to_bits(), Relaxed));
    }

    pub fn go_on_with(&self, ring: Ring) {
        // An earlier one that was never reached goes; it is freed here, not on the sound card's thread.
        let _old = self.next.lock().unwrap().replace(ring);
        self.has_next.store(true, Relaxed);
    }

    /// How many samples the ring that is waiting (if one is) holds.
    #[cfg(test)]
    pub fn waiting(&self) -> Option<usize> {
        self.next.lock().unwrap().as_ref().map(|r| r.samples.slots())
    }
}

pub struct Feed {
    controls: Arc<Controls>,
    ring: Option<Ring>,
    /// Loudness now: moves towards the volume, or 0 when paused.
    gain: f32,
    /// 1 normally; goes to 0 before the ring is exchanged and back after.
    edge: f32,
    eq: Eq,
    limiter: Limiter,
    /// The ring before this one, until there is a safe moment to free it.
    old: Option<Ring>,
}

impl Feed {
    pub fn new(controls: Arc<Controls>) -> Feed {
        Feed { controls, ring: None, gain: 0.0, edge: 0.0, eq: Eq::new(), limiter: Limiter::new(), old: None }
    }

    /// A new output begins from silence.
    pub fn restart(&mut self) {
        self.gain = 0.0;
        self.old = None;
    }

    #[cfg(test)]
    pub fn holds(&self) -> usize {
        self.ring.as_ref().map_or(0, |r| r.samples.slots())
    }

    /// Fill what the sound card asks for: `channels` samples for each frame, the first two of them ours.
    pub fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) {
        self.controls.calls.fetch_add(1, Relaxed);
        let playing = self.controls.playing.load(Relaxed);
        let volume = if playing { f32::from_bits(self.controls.volume.load(Relaxed)) } else { 0.0 };
        let step = 1.0 / (rate as f32 * 0.012); // all the way in 12 ms
        let edge_step = 1.0 / (rate as f32 * 0.005);
        let eq: [f32; BANDS] = std::array::from_fn(|i| f32::from_bits(self.controls.eq[i].load(Relaxed)));
        self.eq.at_rate(rate);
        let mut played = 0;
        for frame in out.chunks_mut(channels) {
            let swap = self.controls.has_next.load(Relaxed);
            if swap && (self.edge == 0.0 || self.gain == 0.0 || self.ring.is_none()) {
                self.exchange(&mut played);
            }
            self.edge = if swap && self.controls.has_next.load(Relaxed) { (self.edge - edge_step).max(0.0) } else { (self.edge + edge_step).min(1.0) };
            self.gain += (volume - self.gain).clamp(-step, step);
            // Paused and quiet: the song stands still.
            let sample = if playing || self.gain > 0.0 {
                let sample = self.ring.as_mut().and_then(|r| r.samples.pop().ok());
                played += sample.is_some() as u64;
                self.eq.pass(sample.unwrap_or_default(), &eq)
            } else {
                [0.0; 2]
            };
            frame.fill(0.0);
            let gain = self.gain * self.edge;
            let sample = self.limiter.pass(sample.map(|s| s * gain), rate);
            match frame {
                [one] => *one = (sample[0] + sample[1]) * 0.5,
                [left, right, ..] => (*left, *right) = (sample[0], sample[1]),
                [] => {}
            }
        }
        self.count(played);
        self.controls.silent.store(!playing && self.gain == 0.0, Relaxed);
    }

    fn exchange(&mut self, played: &mut u64) {
        // If the player is just putting a newer one there, the next sample will do.
        let Ok(mut next) = self.controls.next.try_lock() else { return };
        let Some(ring) = next.take() else { return };
        self.controls.has_next.store(false, Relaxed);
        drop(next);
        self.count(std::mem::take(played));
        self.old = self.ring.replace(ring);
        self.edge = 0.0;
    }

    fn count(&self, played: u64) {
        if let Some(ring) = &self.ring {
            ring.played.fetch_add(played, Relaxed);
        }
    }
}
