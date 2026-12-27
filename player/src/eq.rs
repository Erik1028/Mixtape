//! The equalizer: ten bands, each a peak or a dip around its frequency. A change glides there within a
//! tenth of a second, so that moving a slider makes no noise. Flat, it changes nothing at all.

use std::f32::consts::TAU;

pub const BANDS: usize = 10;
pub const FREQUENCIES: [f32; BANDS] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// Up or down at most, in dB.
pub const MOST: f32 = 12.0;
const Q: f32 = 1.4;
/// The gains move once in this many frames, by at most this much.
const EVERY: u32 = 32;
const STEP: f32 = 0.1;

#[derive(Clone, Copy, Default)]
struct Band {
    db: f32,
    /// b0, b1, b2, a1, a2.
    k: [f32; 5],
    /// What it remembers of the left and the right side.
    z: [[f32; 2]; 2],
}

impl Band {
    fn tune(&mut self, frequency: f32, rate: u32) {
        let w = TAU * frequency / rate as f32;
        let a = 10f32.powf(self.db / 40.0);
        let alpha = w.sin() / (2.0 * Q);
        let a0 = 1.0 + alpha / a;
        let middle = -2.0 * w.cos() / a0;
        self.k = [(1.0 + alpha * a) / a0, middle, (1.0 - alpha * a) / a0, middle, (1.0 - alpha / a) / a0];
    }
}

pub(crate) struct Eq {
    rate: u32,
    bands: [Band; BANDS],
    until_move: u32,
}

impl Eq {
    pub fn new() -> Eq {
        Eq { rate: 0, bands: [Band::default(); BANDS], until_move: 0 }
    }

    /// Before each part: the output's rate, which may be another one now.
    pub fn at_rate(&mut self, rate: u32) {
        if rate != self.rate {
            self.rate = rate;
            for (band, f) in self.bands.iter_mut().zip(FREQUENCIES) {
                band.z = Default::default();
                band.tune(f, rate);
            }
        }
    }

    pub fn pass(&mut self, mut frame: [f32; 2], wanted: &[f32; BANDS]) -> [f32; 2] {
        if self.until_move == 0 {
            self.until_move = EVERY;
            for ((band, f), want) in self.bands.iter_mut().zip(FREQUENCIES).zip(wanted) {
                // A band the output can't carry does nothing.
                let want = if f < self.rate as f32 * 0.45 { *want } else { 0.0 };
                if band.db != want {
                    band.db += (want - band.db).clamp(-STEP, STEP);
                    band.tune(f, self.rate);
                }
                // After the music, what is left in here gets smaller for ever, and such numbers are slow to work with.
                for z in band.z.iter_mut().flatten().filter(|z| z.abs() < 1e-15) {
                    *z = 0.0;
                }
            }
        }
        self.until_move -= 1;
        for band in self.bands.iter_mut().filter(|b| b.db != 0.0) {
            let [b0, b1, b2, a1, a2] = band.k;
            for (x, z) in frame.iter_mut().zip(&mut band.z) {
                let y = b0 * *x + z[0];
                z[0] = b1 * *x - a1 * y + z[1];
                z[1] = b2 * *x - a2 * y;
                *x = y;
            }
        }
        frame
    }
}

/// Keeps the sound below the most there is: what would be too loud is turned down for a moment instead of cut off.
pub(crate) struct Limiter(f32);

impl Limiter {
    pub fn new() -> Limiter {
        Limiter(1.0)
    }

    pub fn pass(&mut self, frame: [f32; 2], rate: u32) -> [f32; 2] {
        // Back up within a fifth of a second.
        self.0 = (self.0 + 5.0 / rate as f32).min(1.0);
        let loudest = frame[0].abs().max(frame[1].abs());
        if loudest * self.0 > 1.0 {
            self.0 = 1.0 / loudest;
        }
        if self.0 == 1.0 { frame } else { frame.map(|s| (s * self.0).clamp(-1.0, 1.0)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much louder a tone comes out, in dB, once all has settled.
    fn gain(eq: &mut Eq, wanted: &[f32; BANDS], hz: f32, rate: u32) -> f32 {
        eq.at_rate(rate);
        let (mut before, mut after) = (0.0, 0.0);
        for i in 0..rate {
            let x = (i as f64 / rate as f64 * hz as f64 * std::f64::consts::TAU).sin() as f32 * 0.1;
            let y = eq.pass([x, -x], wanted);
            assert!((y[0] + y[1]).abs() < 1e-6);
            if i > rate / 2 {
                before += x * x;
                after += y[0] * y[0];
            }
        }
        10.0 * (after / before).log10()
    }

    #[test]
    fn each_band_moves_its_own_place() {
        for rate in [44100, 48000, 96000] {
            for (i, f) in FREQUENCIES.iter().enumerate() {
                for db in [6.0, -12.0] {
                    let mut wanted = [0.0; BANDS];
                    wanted[i] = db;
                    assert!((gain(&mut Eq::new(), &wanted, *f, rate) - db).abs() < 0.1, "{f} Hz at {rate}");
                    // Three octaves away there is hardly anything of it.
                    let far = if i < 5 { f * 8.0 } else { f / 8.0 };
                    assert!(gain(&mut Eq::new(), &wanted, far, rate).abs() < 0.35, "{f} Hz reaches {far}");
                }
            }
        }
    }

    #[test]
    fn flat_changes_nothing_and_a_change_does_not_click() {
        let mut eq = Eq::new();
        eq.at_rate(48000);
        let tone = |i: usize| (i as f32 / 48000.0 * 100.0 * TAU).sin() * 0.25;
        assert!((0..5000).all(|i| eq.pass([tone(i), 0.3], &[0.0; BANDS]) == [tone(i), 0.3]));
        let (mut last, mut steady, mut moving) = (tone(4999), 0.0f32, 0.0f32);
        for i in 5000..86000 {
            // Everything up, off and on again: moving, it is hardly rougher than when it stands.
            let wanted = if (i / 9000) % 2 == 0 { [12.0; BANDS] } else { [0.0; BANDS] };
            let y = eq.pass([tone(i), 0.0], &wanted)[0];
            let step = if i % 9000 > 5500 { &mut steady } else { &mut moving };
            *step = step.max((y - last).abs());
            last = y;
        }
        assert!(moving < steady * 1.5, "{moving} moving, {steady} standing");
        // Off again: exactly what came in.
        (0..48000).for_each(|i| assert!(eq.pass([tone(i), 0.0], &[0.0; BANDS])[0].abs() < 4.0));
        assert_eq!(eq.pass([0.123, 0.4], &[0.0; BANDS]), [0.123, 0.4]);
    }

    #[test]
    fn nothing_gets_too_loud() {
        let mut limiter = Limiter::new();
        assert_eq!(limiter.pass([0.99, -1.0], 48000), [0.99, -1.0]);
        for i in 0..48000 {
            let x = (i as f32 * 0.05).sin() * 3.0;
            let y = limiter.pass([x, x * 0.5], 48000);
            assert!(y[0].abs() <= 1.0 && (y[1] - y[0] * 0.5).abs() < 1e-5);
        }
        (0..48000).for_each(|_| assert_eq!(limiter.pass([0.0; 2], 48000), [0.0; 2]));
        assert_eq!(limiter.pass([0.5, 0.5], 48000), [0.5, 0.5]);
    }
}
