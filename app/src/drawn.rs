//! Pictures that are drawn, for playlists: 24 in eight ways and three times as many colors, and a cassette with the
//! list's name on it. They are the same ones, by the same numbers, as in the other Mixtape.

use crate::draw::{Align, Canvas, Rect, rgb};
use crate::library::Track;
use crate::text::{Face, Font, Text, Weight};
use image::RgbaImage;
use std::sync::Arc;
use tiny_skia::{Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform};

pub const MANY: u32 = 24;
pub const CASSETTE: u32 = 100;
/// They are drawn this big, and made smaller where they are shown.
const SIZE: u32 = 512;
const WAYS: u32 = 8;
const MARK: &str = "\u{1}drawn";

/// Something that has this picture for its cover, for wherever the cover of a song is shown.
pub fn song(which: u32, name: &str) -> Arc<Track> {
    let name = if which == CASSETTE { name } else { "" };
    Arc::new(Track::at(format!("{MARK}/{which}/{name}").into()))
}

/// The picture, if it is one of those.
pub fn of(song: &Track) -> Option<RgbaImage> {
    let (which, name) = song.path.to_str()?.strip_prefix(MARK)?.strip_prefix('/')?.split_once('/')?;
    draw(which.parse().ok()?, name)
}

fn draw(which: u32, name: &str) -> Option<RgbaImage> {
    let mut on = On(Pixmap::new(SIZE, SIZE)?);
    if which == CASSETTE {
        // Each name has a color of its own.
        let sum = name.encode_utf16().fold(17i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32)) & 0x7FFF_FFFF;
        on.cassette(if name.is_empty() { 168.0 } else { (sum % 360) as f32 }, name);
    } else {
        on.pattern(which % MANY % WAYS, (which % MANY) as f32 * 360.0 / MANY as f32);
    }
    RgbaImage::from_raw(SIZE, SIZE, on.0.take())
}

fn hsv(h: f32, s: f32, v: f32) -> Color {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let [r, g, b] = [[c, x, 0.0], [x, c, 0.0], [0.0, c, x], [0.0, x, c], [x, 0.0, c], [c, 0.0, x]][h as usize % 6];
    Color::from_rgba(r + v - c, g + v - c, b + v - c, 1.0).unwrap_or(Color::BLACK)
}

fn faint(mut c: Color, of_255: f32) -> Color {
    c.set_alpha(of_255 / 255.0);
    c
}

fn stops(a: Color, b: Color) -> Vec<GradientStop> {
    vec![GradientStop::new(0.0, a), GradientStop::new(1.0, b)]
}

/// All its places are parts of the side: 0 to 1.
struct On(Pixmap);

impl On {
    fn path(&mut self, path: Option<Path>, shader: Shader) {
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        if let Some(path) = path {
            self.0.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(SIZE as f32, SIZE as f32), None);
        }
    }

    fn circle(&mut self, x: f32, y: f32, radius: f32, c: Color) {
        self.path(PathBuilder::from_circle(x, y, radius), Shader::SolidColor(c));
    }

    /// By the corner and the width of the square around it.
    fn disc(&mut self, x: f32, y: f32, w: f32, c: Color) {
        self.circle(x + w / 2.0, y + w / 2.0, w / 2.0, c);
    }

    fn round(&mut self, [x, y, w, h]: [f32; 4], radius: f32, c: Color) {
        let (r, b, k) = (x + w, y + h, radius * 0.4477);
        let mut p = PathBuilder::new();
        p.move_to(x + radius, y);
        p.line_to(r - radius, y);
        p.cubic_to(r - k, y, r, y + k, r, y + radius);
        p.line_to(r, b - radius);
        p.cubic_to(r, b - k, r - k, b, r - radius, b);
        p.line_to(x + radius, b);
        p.cubic_to(x + k, b, x, b - k, x, b - radius);
        p.line_to(x, y + radius);
        p.cubic_to(x, y + k, x + k, y, x + radius, y);
        p.close();
        self.path(p.finish(), Shader::SolidColor(c));
    }

    fn shape(&mut self, points: &[(f32, f32)], c: Color) {
        let mut p = PathBuilder::new();
        points.iter().enumerate().for_each(|(i, (x, y))| if i == 0 { p.move_to(*x, *y) } else { p.line_to(*x, *y) });
        p.close();
        self.path(p.finish(), Shader::SolidColor(c));
    }

    fn line(&mut self, (x, y): (f32, f32), (to_x, to_y): (f32, f32), width: f32, c: Color) {
        let mut p = PathBuilder::new();
        p.move_to(x, y);
        p.line_to(to_x, to_y);
        let paint = Paint { shader: Shader::SolidColor(c), anti_alias: true, ..Paint::default() };
        if let Some(path) = p.finish() {
            self.0.stroke_path(&path, &paint, &Stroke { width, ..Stroke::default() }, Transform::from_scale(SIZE as f32, SIZE as f32), None);
        }
    }

    /// From one color to the other over all of it, with the light from above at the left.
    fn slope(&mut self, a: Color, b: Color) {
        let (sin, cos) = 60f32.to_radians().sin_cos();
        let half = (sin + cos) / 2.0;
        let at = |k: f32| Point::from_xy(0.5 + k * half * cos, 0.5 + k * half * sin);
        self.path(PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, 1.0, 1.0).expect("a square")).into(), LinearGradient::new(at(-1.0), at(1.0), stops(a, b), SpreadMode::Pad, Transform::identity()).unwrap_or(Shader::SolidColor(a)));
    }

    fn pattern(&mut self, way: u32, h: f32) {
        let (c1, c2, c3, dark) = (hsv(h, 0.58, 0.88), hsv(h + 28.0, 0.70, 0.52), hsv(h - 34.0, 0.52, 0.97), hsv(h + 10.0, 0.65, 0.26));
        match way {
            0 => self.slope(c1, c2),
            1 => {
                let glow = RadialGradient::new(Point::from_xy(0.38, 0.34), 0.0, Point::from_xy(0.5, 0.5), 0.7, stops(c3, c2), SpreadMode::Pad, Transform::identity());
                self.0.fill(c2);
                self.path(PathBuilder::from_circle(0.5, 0.5, 0.9), glow.unwrap_or(Shader::SolidColor(c3)));
            }
            2 => {
                self.0.fill(c2);
                self.disc(0.18, 0.22, 0.9, c1);
                self.disc(0.5, -0.15, 0.55, faint(c3, 150.0));
            }
            3 => {
                self.slope(c2, dark);
                (0..12).map(|i| i as f32 * 0.26 - 1.0).for_each(|x| self.line((x - 0.1, -0.1), (x + 1.1, 1.1), 0.1, faint(c1, 210.0)));
            }
            4 => {
                self.0.fill(dark);
                (1..=6).rev().for_each(|i| self.circle(0.5, 0.5, 0.12 * i as f32, if i % 2 == 0 { c1 } else { c3 }));
            }
            5 => {
                self.slope(c1, c2);
                let all = || (0..5).map(|i| (i as f32 + 0.6) / 5.0);
                all().for_each(|y| all().for_each(|x| self.disc(x, y, 0.1, faint(c3, 120.0))));
            }
            6 => {
                self.slope(c3, c1);
                for (c, base, high) in [(c2, 0.62, 0.55), (dark, 0.78, 0.30)] {
                    self.shape(&[(-0.02, 1.0), (0.32, base - high), (0.66, base), (1.02, base - high * 0.6), (1.02, 1.0)], c);
                }
            }
            _ => {
                self.slope(c2, dark);
                self.disc(-0.1, 0.45, 0.8, faint(c1, 200.0));
                self.disc(0.45, 0.05, 0.7, faint(c3, 170.0));
            }
        }
    }

    fn cassette(&mut self, h: f32, name: &str) {
        self.slope(hsv(h, 0.52, 0.44), hsv(h + 16.0, 0.66, 0.22));
        let (w, high) = (0.8, 0.54);
        let (x, y) = ((1.0 - w) / 2.0, (1.0 - high) / 2.0);
        let shell = hsv(h, 0.10, 0.93);
        self.round([x, y, w, high], 0.045, shell);
        let label = [x + w * 0.09, y + high * 0.09, w * 0.82, high * 0.30];
        self.round(label, 0.018, Color::WHITE);
        self.path(tiny_skia::Rect::from_xywh(label[0], label[1], label[2], label[3] * 0.2).map(PathBuilder::from_rect), Shader::SolidColor(hsv(h, 0.78, 0.72)));
        self.name(name, label, hsv(h, 0.55, 0.24));
        let tape = [x + w * 0.13, y + high * 0.52, w * 0.74, high * 0.34];
        self.round(tape, 0.02, hsv(h, 0.42, 0.13));
        let (reel, middle) = (tape[3] * 0.36, tape[1] + tape[3] / 2.0);
        for cx in [tape[0] + tape[2] * 0.27, tape[0] + tape[2] * 0.73] {
            self.circle(cx, middle, reel, Color::from_rgba8(66, 60, 54, 255));
            for i in 0..6 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
                self.line((cx, middle), (cx + cos * reel * 0.92, middle + sin * reel * 0.92), reel * 0.16, Color::from_rgba8(28, 26, 23, 130));
            }
            self.circle(cx, middle, reel * 0.36, shell);
        }
        for (a, b) in [(0.05, 0.08), (0.95, 0.08), (0.05, 0.92), (0.95, 0.92)] {
            self.circle(x + w * a, y + high * b, 0.009, hsv(h, 0.08, 0.66));
        }
    }

    fn name(&mut self, name: &str, [x, y, w, h]: [f32; 4], c: Color) {
        let mut text = Text::new();
        let k = SIZE as f32;
        let r = Rect::new((x + w * 0.05) * k, (y + h * 0.24) * k, w * 0.9 * k, h * 0.74 * k);
        // The canvas has blue where this one has red.
        let c = c.to_color_u8();
        if let Some(mut on) = Canvas::new(self.0.data_mut(), SIZE, SIZE, &mut text) {
            on.text(Font((0.066 * k) as i32, Weight::Semibold, Face::Plain), name, r, rgb(c.blue(), c.green(), c.red()), Align::Centre);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_another_one_and_whole() {
        let all: Vec<_> = (0..MANY).map(|i| of(&song(i, "of no use")).unwrap()).chain(["", "Nyári út", "Another"].map(|n| of(&song(CASSETTE, n)).unwrap())).collect();
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.dimensions(), (SIZE, SIZE));
            assert!(a.pixels().all(|p| p.0[3] == 255), "{i} has a hole");
            assert!(all[..i].iter().all(|b| b != a), "{i} is there twice");
        }
        // The first one goes from a light red to a dark one.
        let [first, last] = [(0, 0), (SIZE - 1, SIZE - 1)].map(|(x, y)| all[0].get_pixel(x, y).0);
        assert!(first[0] > 215 && first[1] < 100 && last[0] < 140, "{first:?} {last:?}");
        assert_eq!(song(3, "a").path, song(3, "b").path);
        assert!(of(&Track::named("a", "b", "c")).is_none());
    }
}
