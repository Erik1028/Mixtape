//! From a song's sample rate to the output's: a windowed sinc, worked out once for every position a sample of the
//! output can have between two of the song's. Flat to 20 kHz at 44.1 kHz, everything it adds 100 dB down.

/// Zero crossings of the sinc on each side.
const HALF: usize = 64;

pub struct Resampler {
    pub from: u32,
    /// Output samples per `down` input samples.
    up: usize,
    down: usize,
    /// `up` rows of `taps` weights.
    weights: Vec<f32>,
    taps: usize,
    left: Vec<f32>,
    right: Vec<f32>,
    /// Which row the next output sample takes.
    row: usize,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Resampler {
        let g = gcd(from, to);
        let (up, down) = ((to / g) as usize, (from / g) as usize);
        // Going down, the filter must be as much wider as it is lower.
        let narrow = (up as f64 / down as f64).min(1.0);
        let half = (HALF as f64 / narrow).ceil() as usize;
        let taps = if up == down { 1 } else { half * 2 };
        let cutoff = narrow * 0.957; // of the lower rate's half: 21.1 kHz of 22.05
        let mut weights = Vec::with_capacity(up * taps);
        for row in 0..up {
            let at = row as f64 / up as f64;
            let start = weights.len();
            for tap in 0..taps {
                let x = (half - 1) as f64 + at - tap as f64;
                weights.push((sinc(x * cutoff) * kaiser(x / half as f64)) as f32);
            }
            // Every row passes a constant unchanged.
            let sum: f32 = weights[start..].iter().sum();
            weights[start..].iter_mut().for_each(|w| *w /= sum);
        }
        if up == down {
            weights = vec![1.0];
        }
        Resampler { from, up, down, weights, taps, left: vec![], right: vec![], row: 0 }
    }

    pub fn push(&mut self, input: &[[f32; 2]], out: &mut Vec<[f32; 2]>) {
        if self.left.is_empty() && self.taps > 1 && let Some(first) = input.first() {
            // Before the first sample, more of the same: it comes out where it went in, and as loud.
            self.left.resize(self.taps / 2 - 1, first[0]);
            self.right.resize(self.taps / 2 - 1, first[1]);
        }
        self.left.extend(input.iter().map(|f| f[0]));
        self.right.extend(input.iter().map(|f| f[1]));
        let mut at = 0;
        while at + self.taps <= self.left.len() {
            let w = &self.weights[self.row * self.taps..][..self.taps];
            out.push([dot(w, &self.left[at..][..self.taps]), dot(w, &self.right[at..][..self.taps])]);
            self.row += self.down;
            at += self.row / self.up;
            self.row %= self.up;
        }
        let used = at.min(self.left.len());
        self.left.drain(..used);
        self.right.drain(..used);
    }

    /// Samples of the output that are still to come for what was pushed.
    pub fn held(&self) -> u64 {
        let centre = (self.taps / 2).saturating_sub(1);
        let inside = self.left.len().saturating_sub(centre) * self.up;
        inside.saturating_sub(self.row).div_ceil(self.down) as u64
    }

    /// The last of the input, when nothing (or something of another rate) follows.
    pub fn finish(&mut self, out: &mut Vec<[f32; 2]>) {
        if let Some((left, right)) = self.left.last().zip(self.right.last()) {
            self.push(&vec![[*left, *right]; self.taps / 2], out);
        }
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a, a_rest) = a.as_chunks::<8>();
    let (b, b_rest) = b.as_chunks::<8>();
    let mut sums = [0.0f32; 8];
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    sums.iter().sum::<f32>() + a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum::<f32>()
}

fn sinc(x: f64) -> f64 {
    let x = x * std::f64::consts::PI;
    if x.abs() < 1e-9 { 1.0 } else { x.sin() / x }
}

/// The Kaiser window for 100 dB; `x` from -1 to 1.
fn kaiser(x: f64) -> f64 {
    const BETA: f64 = 10.06;
    if x.abs() >= 1.0 { 0.0 } else { bessel(BETA * (1.0 - x * x).sqrt()) / bessel(BETA) }
}

fn bessel(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f64, rate: u32, frames: usize) -> Vec<[f32; 2]> {
        (0..frames).map(|i| (i as f64 / rate as f64 * hz * std::f64::consts::TAU).sin() as f32 * 0.5).map(|s| [s, -s]).collect()
    }

    fn all(r: &mut Resampler, input: &[[f32; 2]], part: usize) -> Vec<[f32; 2]> {
        let mut out = vec![];
        input.chunks(part).for_each(|c| r.push(c, &mut out));
        r.finish(&mut out);
        out
    }

    /// How far below the tone everything is that isn't the tone, in dB, away from the edges.
    fn error_db(got: &[[f32; 2]], want: &[[f32; 2]]) -> f64 {
        let edge = 2000;
        let pairs = got.iter().zip(want).skip(edge).take(got.len().min(want.len()) - 2 * edge);
        let (mut wrong, mut right) = (0.0, 0.0);
        for (g, w) in pairs {
            wrong += (g[0] - w[0]).powi(2) as f64 + (g[1] - w[1]).powi(2) as f64;
            right += (w[0].powi(2) + w[1].powi(2)) as f64;
        }
        10.0 * (wrong / right).log10()
    }

    #[test]
    fn tones_come_out_the_same_and_in_time() {
        for (from, to) in [(44100, 48000), (48000, 44100), (96000, 48000), (88200, 48000), (192000, 44100), (22050, 48000), (44100, 96000), (32000, 48000)] {
            for hz in [50.0, 997.0, 9000.0, 0.44 * from.min(to) as f64] {
                let out = all(&mut Resampler::new(from, to), &sine(hz, from, from as usize), 1152);
                assert!(out.len().abs_diff(to as usize) <= 1, "{from} to {to}: {} frames", out.len());
                let db = error_db(&out, &sine(hz, to, to as usize));
                assert!(db < -88.0, "{from} to {to}, {hz} Hz: {db:.1} dB");
            }
        }
    }

    #[test]
    fn what_does_not_fit_is_gone() {
        // 30 kHz of a 96 kHz file has no place at 48: it must not come back as 18.
        let out = all(&mut Resampler::new(96000, 48000), &sine(30_000.0, 96000, 96000), 4096);
        let loudest = out[2000..46000].iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        assert!(loudest < 0.5e-4, "{loudest}");
    }

    #[test]
    fn the_same_rate_changes_nothing_and_parts_do_not_matter() {
        let tone = sine(440.0, 48000, 5000);
        assert!(all(&mut Resampler::new(48000, 48000), &tone, 333) == tone);
        let whole = all(&mut Resampler::new(44100, 48000), &tone, 5000);
        assert!(all(&mut Resampler::new(44100, 48000), &tone, 7) == whole);
    }
}
