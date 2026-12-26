//! How strong the low, the middle and the high tones are now: for a picture that moves with the music.

use crate::feed::HEARD;
use std::f32::consts::PI;

/// From low to high, 0 to 1 each.
pub fn bars<const N: usize>(samples: &[f32; HEARD]) -> [f32; N] {
    let mut re: [f32; HEARD] = std::array::from_fn(|i| samples[i] * 0.5 * (1.0 - (2.0 * PI * i as f32 / (HEARD - 1) as f32).cos()));
    let mut im = [0.0; HEARD];
    transform(&mut re, &mut im);
    // Each part is as many times higher than the one before, as ears have it.
    let (low, high) = (2.0f32, (HEARD / 2 - 1) as f32);
    let edge = |k: usize| low * (high / low).powf(k as f32 / N as f32);
    std::array::from_fn(|k| {
        let from = edge(k) as usize;
        let to = (edge(k + 1).ceil() as usize).clamp(from + 1, HEARD / 2);
        let sum: f32 = (from..to).map(|i| re[i].hypot(im[i]) / HEARD as f32).sum();
        let db = 20.0 * (sum / (to - from) as f32 + 1e-7).log10();
        ((db + 62.0) / 56.0).clamp(0.0, 1.0)
    })
}

/// Fourier's transform, the fast one, in place.
fn transform(re: &mut [f32; HEARD], im: &mut [f32; HEARD]) {
    let bits = HEARD.trailing_zeros();
    for i in 0..HEARD {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut half = 1;
    while half < HEARD {
        for k in 0..half {
            let (sin, cos) = (-PI * k as f32 / half as f32).sin_cos();
            for i in (k..HEARD).step_by(2 * half) {
                let j = i + half;
                let (x, y) = (re[j] * cos - im[j] * sin, re[j] * sin + im[j] * cos);
                (re[j], im[j]) = (re[i] - x, im[i] - y);
                (re[i], im[i]) = (re[i] + x, im[i] + y);
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lifts_its_own_bar() {
        assert_eq!(bars::<4>(&[0.0; HEARD]), [0.0; 4]);
        for (bin, highest) in [(4.0, 0), (16.0, 1), (64.0, 2), (256.0, 3)] {
            let tone = std::array::from_fn(|i| (2.0 * PI * bin * i as f32 / HEARD as f32).sin());
            let all = bars::<4>(&tone);
            let most = (0..4).max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap();
            assert!(most == highest && all[most] > 0.05 && all[(most + 2) % 4] == 0.0, "{bin}: {all:?}");
        }
    }
}
