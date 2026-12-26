//! Drawing into a window's pixels: blue, green, red and a byte for nothing, as Windows wants them.

use crate::text::{Font, Text};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke, Transform};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Smaller by this much on every side; bigger if it is negative.
    pub fn inset(&self, x: f32, y: f32) -> Rect {
        Rect::new(self.x + x, self.y + y, self.w - 2.0 * x, self.h - 2.0 * y)
    }

    fn common(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Rect::new(x, y, self.right().min(other.right()) - x, self.bottom().min(other.bottom()) - y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8, pub f32);

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color(r, g, b, 1.0)
}

impl Color {
    pub const fn alpha(self, a: f32) -> Color {
        Color(self.0, self.1, self.2, a)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

pub struct Canvas<'a> {
    pixels: PixmapMut<'a>,
    pub text: &'a mut Text,
    /// Rows and their text stay inside this.
    pub clip: Rect,
}

fn paint(c: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    // Red and blue change places: the pixels are the other way round.
    paint.set_color_rgba8(c.2, c.1, c.0, (c.3 * 255.0).round() as u8);
    paint
}

/// A rectangle with round corners.
fn rounded(r: Rect, radius: f32) -> Option<Path> {
    let k = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let c = k * 0.5523;
    let (l, t, rt, b) = (r.x, r.y, r.right(), r.bottom());
    let mut p = PathBuilder::new();
    p.move_to(l + k, t);
    p.line_to(rt - k, t);
    p.cubic_to(rt - k + c, t, rt, t + k - c, rt, t + k);
    p.line_to(rt, b - k);
    p.cubic_to(rt, b - k + c, rt - k + c, b, rt - k, b);
    p.line_to(l + k, b);
    p.cubic_to(l + k - c, b, l, b - k + c, l, b - k);
    p.line_to(l, t + k);
    p.cubic_to(l, t + k - c, l + k - c, t, l + k, t);
    p.close();
    p.finish()
}

impl<'a> Canvas<'a> {
    pub fn new(bytes: &'a mut [u8], width: u32, height: u32, text: &'a mut Text) -> Option<Canvas<'a>> {
        let pixels = PixmapMut::from_bytes(bytes, width, height)?;
        Some(Canvas { pixels, text, clip: Rect::new(0.0, 0.0, width as f32, height as f32) })
    }

    pub fn whole(&self) -> Rect {
        Rect::new(0.0, 0.0, self.pixels.width() as f32, self.pixels.height() as f32)
    }

    /// A plain rectangle, inside the clip.
    pub fn fill(&mut self, r: Rect, c: Color) {
        let r = r.common(&self.clip);
        if r.w > 0.0 && r.h > 0.0 && let Some(r) = tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h) {
            self.pixels.fill_rect(r, &paint(c), Transform::identity(), None);
        }
    }

    /// The background: one color at the window's top, another at its bottom.
    pub fn shade(&mut self, r: Rect, top: Color, bottom: Color) {
        let (across, height) = (self.pixels.width() as usize, self.pixels.height() as usize);
        let rows = self.pixels.data_mut().chunks_exact_mut(across * 4).enumerate().take(r.bottom() as usize).skip(r.y as usize);
        for (y, row) in rows {
            let k = y as f32 / height as f32;
            let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
            let color = [mix(top.2, bottom.2), mix(top.1, bottom.1), mix(top.0, bottom.0), 255];
            row.as_chunks_mut::<4>().0.fill(color);
        }
    }

    pub fn round(&mut self, r: Rect, radius: f32, c: Color) {
        let r = r.common(&self.clip);
        if r.w > 0.0 && r.h > 0.0 && let Some(path) = rounded(r, radius) {
            self.pixels.fill_path(&path, &paint(c), FillRule::Winding, Transform::identity(), None);
        }
    }

    /// The line around a rounded rectangle, one pixel wide, inside it.
    pub fn outline(&mut self, r: Rect, radius: f32, c: Color) {
        if let Some(path) = rounded(r.inset(0.5, 0.5), radius - 0.5) {
            self.pixels.stroke_path(&path, &paint(c), &Stroke::default(), Transform::identity(), None);
        }
    }

    pub fn circle(&mut self, x: f32, y: f32, radius: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, radius) {
            self.pixels.fill_path(&path, &paint(c), FillRule::Winding, Transform::identity(), None);
        }
    }

    pub fn image(&mut self, image: &Pixmap, x: f32, y: f32) {
        self.pixels.draw_pixmap(x.round() as i32, y.round() as i32, image.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }

    /// Text in the middle of the height of `r`. Its width, as drawn.
    pub fn text(&mut self, font: Font, s: &str, r: Rect, c: Color, align: Align) -> f32 {
        let mask = self.text.mask(font, s, r.w as i32);
        let free = r.w - mask.width as f32;
        let x = r.x + if align == Align::Left { 0.0 } else if align == Align::Centre { free / 2.0 } else { free };
        let (x, y) = (x.round() as i32, (r.y + (r.h - mask.height as f32) / 2.0).round() as i32);
        let clip = self.clip.common(&Rect::new(0.0, 0.0, self.pixels.width() as f32, self.pixels.height() as f32));
        let (left, right) = ((clip.x.ceil() as i32 - x).max(0), (clip.right().floor() as i32 - x).min(mask.width as i32));
        let (top, bottom) = ((clip.y.ceil() as i32 - y).max(0), (clip.bottom().floor() as i32 - y).min(mask.height as i32));
        let color = [c.2 as u32, c.1 as u32, c.0 as u32];
        let alpha = (c.3 * 256.0) as u32;
        let across = self.pixels.width() as usize;
        let data = self.pixels.data_mut();
        for row in top..bottom {
            if left >= right {
                break;
            }
            let from = &mask.cover[row as usize * mask.width..][left as usize..right as usize];
            let to = &mut data[((y + row) as usize * across + (x + left) as usize) * 4..];
            for (cover, pixel) in from.iter().zip(to.as_chunks_mut::<4>().0) {
                for i in 0..3 {
                    let k = cover[2 - i] as u32 * alpha / 256;
                    pixel[i] = ((color[i] * k + pixel[i] as u32 * (255 - k) + 127) / 255) as u8;
                }
            }
        }
        mask.width as f32
    }

    /// An icon in the middle of `r`, `size` pixels big.
    pub fn icon(&mut self, icon: Icon, r: Rect, size: f32, c: Color) {
        let k = size / 16.0;
        let at = Transform::from_row(k, 0.0, 0.0, k, r.x + (r.w - size) / 2.0, r.y + (r.h - size) / 2.0);
        let (filled, lines) = icon.paths();
        if let Some(path) = filled.finish() {
            self.pixels.fill_path(&path, &paint(c), FillRule::EvenOdd, at, None);
        }
        if let Some(path) = lines.finish() {
            let stroke = Stroke { width: 1.4, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            self.pixels.stroke_path(&path, &paint(c), &stroke, at, None);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    RepeatOne,
    Speaker,
    Muted,
    /// Three sliders.
    Sound,
    Search,
    Clear,
    Note,
    Disc,
    Person,
    /// Lines with a note at the end: a playlist.
    List,
    Plus,
    Star,
    Ipod,
    /// A triangle over a line.
    Eject,
    /// An arrow into a tray.
    Down,
    Back,
    /// There is more behind it.
    More,
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Icon {
    /// What is filled and what is drawn as lines, on a field of 16 by 16.
    fn paths(self) -> (PathBuilder, PathBuilder) {
        let (mut f, mut l) = (PathBuilder::new(), PathBuilder::new());
        let shape = |p: &mut PathBuilder, points: &[(f32, f32)], close: bool| {
            points.iter().enumerate().for_each(|(i, (x, y))| if i == 0 { p.move_to(*x, *y) } else { p.line_to(*x, *y) });
            if close {
                p.close();
            }
        };
        let rect = |p: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32| p.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h).expect("a size"));
        match self {
            Icon::Play => shape(&mut f, &[(4.0, 2.2), (13.6, 8.0), (4.0, 13.8)], true),
            Icon::Ipod => {
                // The case, the screen, and the wheel.
                if let Some(case) = rounded(Rect::new(3.6, 1.6, 8.8, 12.8), 1.6) {
                    l.push_path(&case);
                }
                rect(&mut f, 5.6, 3.6, 4.8, 3.2);
                l.push_circle(8.0, 10.7, 1.9);
            }
            Icon::Eject => {
                shape(&mut f, &[(8.0, 3.0), (13.4, 9.6), (2.6, 9.6)], true);
                rect(&mut f, 2.6, 11.4, 10.8, 2.0);
            }
            Icon::Down => {
                shape(&mut l, &[(8.0, 2.0), (8.0, 9.6)], false);
                shape(&mut l, &[(4.8, 6.6), (8.0, 9.8), (11.2, 6.6)], false);
                shape(&mut l, &[(2.4, 10.6), (2.4, 13.8), (13.6, 13.8), (13.6, 10.6)], false);
            }
            Icon::Pause => {
                rect(&mut f, 3.6, 2.6, 3.2, 10.8);
                rect(&mut f, 9.2, 2.6, 3.2, 10.8);
            }
            Icon::Next | Icon::Previous => {
                let x = |x: f32| if self == Icon::Next { x } else { 16.0 - x };
                shape(&mut f, &[(x(3.0), 2.8), (x(10.8), 8.0), (x(3.0), 13.2)], true);
                shape(&mut l, &[(x(12.4), 3.4), (x(12.4), 12.6)], false);
            }
            Icon::Shuffle => {
                l.move_to(1.5, 4.5);
                l.cubic_to(7.0, 4.5, 7.5, 11.5, 13.6, 11.5);
                l.move_to(1.5, 11.5);
                l.cubic_to(7.0, 11.5, 7.5, 4.5, 13.6, 4.5);
                shape(&mut l, &[(11.8, 2.5), (14.0, 4.5), (11.8, 6.5)], false);
                shape(&mut l, &[(11.8, 9.5), (14.0, 11.5), (11.8, 13.5)], false);
            }
            Icon::Repeat | Icon::RepeatOne => {
                l.move_to(2.0, 8.0);
                l.cubic_to(2.0, 5.2, 3.6, 4.0, 6.0, 4.0);
                l.line_to(13.4, 4.0);
                l.move_to(14.0, 8.0);
                l.cubic_to(14.0, 10.8, 12.4, 12.0, 10.0, 12.0);
                l.line_to(2.6, 12.0);
                shape(&mut l, &[(11.4, 2.0), (13.6, 4.0), (11.4, 6.0)], false);
                shape(&mut l, &[(4.6, 10.0), (2.4, 12.0), (4.6, 14.0)], false);
                if self == Icon::RepeatOne {
                    shape(&mut l, &[(7.2, 7.0), (8.3, 6.3), (8.3, 9.8)], false);
                }
            }
            Icon::Speaker | Icon::Muted => {
                shape(&mut f, &[(1.4, 5.8), (4.2, 5.8), (8.0, 2.6), (8.0, 13.4), (4.2, 10.2), (1.4, 10.2)], true);
                if self == Icon::Speaker {
                    l.move_to(10.4, 5.8);
                    l.cubic_to(11.6, 7.0, 11.6, 9.0, 10.4, 10.2);
                    l.move_to(12.4, 3.8);
                    l.cubic_to(14.8, 6.2, 14.8, 9.8, 12.4, 12.2);
                } else {
                    shape(&mut l, &[(10.6, 6.0), (14.6, 10.0)], false);
                    shape(&mut l, &[(14.6, 6.0), (10.6, 10.0)], false);
                }
            }
            Icon::Sound => {
                for (x, y) in [(3.0, 10.5), (8.0, 5.0), (13.0, 9.0)] {
                    shape(&mut l, &[(x, 2.0), (x, y - 2.4)], false);
                    shape(&mut l, &[(x, y + 2.4), (x, 14.0)], false);
                    f.push_circle(x, y, 1.9);
                }
            }
            Icon::Search => {
                l.push_circle(6.8, 6.8, 4.6);
                shape(&mut l, &[(10.3, 10.3), (14.0, 14.0)], false);
            }
            Icon::Clear | Icon::Close => {
                let e = if self == Icon::Close { 2.6 } else { 4.4 };
                shape(&mut l, &[(e, e), (16.0 - e, 16.0 - e)], false);
                shape(&mut l, &[(16.0 - e, e), (e, 16.0 - e)], false);
            }
            Icon::Note => {
                f.push_circle(4.6, 12.0, 2.3);
                f.push_circle(11.4, 10.6, 2.3);
                shape(&mut f, &[(5.6, 3.4), (13.7, 1.6), (13.7, 10.6), (12.2, 10.6), (12.2, 5.0), (6.9, 6.2), (6.9, 12.0), (5.6, 12.0)], true);
            }
            Icon::Disc => {
                l.push_circle(8.0, 8.0, 6.0);
                f.push_circle(8.0, 8.0, 2.0);
            }
            Icon::Person => {
                f.push_circle(8.0, 5.0, 2.9);
                f.move_to(2.6, 14.0);
                f.cubic_to(2.6, 7.4, 13.4, 7.4, 13.4, 14.0);
                f.close();
            }
            Icon::List => {
                for (y, x) in [(3.4, 13.6), (7.4, 8.4), (11.4, 6.4)] {
                    shape(&mut l, &[(2.2, y), (x, y)], false);
                }
                f.push_circle(10.2, 12.4, 1.9);
                shape(&mut l, &[(11.5, 12.4), (11.5, 6.8), (14.0, 7.6)], false);
            }
            Icon::Plus => {
                shape(&mut l, &[(8.0, 3.0), (8.0, 13.0)], false);
                shape(&mut l, &[(3.0, 8.0), (13.0, 8.0)], false);
            }
            Icon::Star => {
                let points: Vec<_> = (0..10).map(|i| {
                    let (angle, far) = (i as f32 * std::f32::consts::PI / 5.0, if i % 2 == 0 { 7.4 } else { 3.1 });
                    (8.0 + far * angle.sin(), 8.5 - far * angle.cos())
                }).collect();
                shape(&mut f, &points, true);
            }
            Icon::Back => shape(&mut l, &[(10.0, 3.0), (5.0, 8.0), (10.0, 13.0)], false),
            Icon::More => shape(&mut l, &[(6.0, 3.0), (11.0, 8.0), (6.0, 13.0)], false),
            Icon::Minimize => shape(&mut l, &[(2.6, 8.0), (13.4, 8.0)], false),
            Icon::Maximize => rect(&mut l, 3.0, 3.0, 10.0, 10.0),
            Icon::Restore => {
                rect(&mut l, 2.8, 5.2, 8.0, 8.0);
                shape(&mut l, &[(5.4, 2.8), (13.2, 2.8), (13.2, 10.6)], false);
            }
        }
        (f, l)
    }
}

/// A picture made `size` pixels big, with round corners, ready to be drawn. The middle of one that isn't square.
pub fn picture(image: &image::RgbaImage, size: u32, radius: f32) -> Option<Pixmap> {
    let (w, h) = image.dimensions();
    let side = w.min(h);
    let middle = image::imageops::crop_imm(image, (w - side) / 2, (h - side) / 2, side, side);
    let small = if side == size { middle.to_image() } else { image::imageops::resize(&*middle, size, size, image::imageops::FilterType::Triangle) };
    let mut out = Pixmap::new(size, size)?;
    out.fill_path(&rounded(Rect::new(0.0, 0.0, size as f32, size as f32), radius)?, &paint(rgb(255, 255, 255)), FillRule::Winding, Transform::identity(), None);
    for (to, from) in out.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(small.pixels()) {
        let alpha = to[3] as u32 * from[3] as u32 / 255;
        *to = [from[2], from[1], from[0], 255].map(|c| (c as u32 * alpha / 255) as u8);
    }
    Some(out)
}
