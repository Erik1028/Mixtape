//! Drawing into a window's pixels: blue, green, red and a byte for nothing, as Windows wants them.

use crate::pixels::{self, Small};
use crate::reel::Frame;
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

    pub fn common(&self, other: &Rect) -> Rect {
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

/// What corners look like, of a picture too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shape {
    #[default]
    Round,
    /// Cut off at the lower right, and half as much at the upper left.
    Cut,
    Square,
    /// The same, and pictures have only 256 colors.
    Coarse,
}

/// What is behind everything: a color at the window's top, another at its bottom, and a grid with so many pixels from line to line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub top: Color,
    pub bottom: Color,
    pub grid: Option<(Color, f32)>,
}

impl Ground {
    /// In the window's row `y`, away from the lines; `high` is the window.
    fn at(&self, y: f32, high: f32) -> Color {
        mix(self.top, self.bottom, y / high)
    }

    /// The first line is half as far from the edge.
    fn is_line(&self, at: usize) -> bool {
        self.grid.is_some_and(|(_, step)| {
            let n = (at as f32 / step - 0.5).round().max(0.0);
            ((n + 0.5) * step).round() as usize == at
        })
    }
}

impl Shape {
    /// The old look: whole pixels, and nothing between two colors.
    pub fn is_square(self) -> bool {
        matches!(self, Shape::Square | Shape::Coarse)
    }
}

pub struct Canvas<'a> {
    pixels: PixmapMut<'a>,
    pub shape: Shape,
    pub text: &'a mut Text,
    /// Rows and their text stay inside this.
    pub clip: Rect,
    /// All is painted so many pixels lower: for what is still on its way.
    pub lower: f32,
}

/// Between two colors.
pub fn mix(a: Color, b: Color, k: f32) -> Color {
    let part = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round().clamp(0.0, 255.0) as u8;
    Color(part(a.0, b.0), part(a.1, b.1), part(a.2, b.2), a.3 + (b.3 - a.3) * k)
}

fn paint(c: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    // Red and blue change places: the pixels are the other way round.
    paint.set_color_rgba8(c.2, c.1, c.0, (c.3 * 255.0).round() as u8);
    paint
}

/// The same with all its edges between two pixels.
fn whole(r: Rect) -> Rect {
    let (x, y) = (r.x.round(), r.y.round());
    Rect::new(x, y, r.right().round() - x, r.bottom().round() - y)
}

/// How much of the lower right corner is cut off instead of so round a one.
fn cut(r: Rect, radius: f32) -> f32 {
    let c = (2.0 * (radius * 1.1).min(0.35 * r.w.min(r.h))).round() / 2.0;
    if c < 1.5 { 0.0 } else { c }
}

/// A rectangle with such corners.
fn rounded(shape: Shape, r: Rect, radius: f32) -> Option<Path> {
    if shape != Shape::Round {
        let c = if shape == Shape::Cut { cut(r, radius) } else { 0.0 };
        let mut p = PathBuilder::new();
        p.move_to(r.x + c / 2.0, r.y);
        p.line_to(r.right(), r.y);
        p.line_to(r.right(), r.bottom() - c);
        p.line_to(r.right() - c, r.bottom());
        p.line_to(r.x, r.bottom());
        p.line_to(r.x, r.y + c / 2.0);
        p.close();
        return p.finish();
    }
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

/// So many at once do what one alone would take too long for.
pub fn hands() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)).min(4)
}

const SQUARE: usize = 16;

impl<'a> Canvas<'a> {
    pub fn new(bytes: &'a mut [u8], width: u32, height: u32, text: &'a mut Text) -> Option<Canvas<'a>> {
        let pixels = PixmapMut::from_bytes(bytes, width, height)?;
        Some(Canvas { pixels, shape: Shape::Round, text, clip: Rect::new(0.0, 0.0, width as f32, height as f32), lower: 0.0 })
    }

    /// A picture of a video, as large as this place, which is within the window.
    pub fn moving(&mut self, from: &Frame, r: Rect) {
        let (left, top, wide, high, across) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize, self.pixels.width() as usize);
        let rows = self.pixels.data_mut().as_chunks_mut::<4>().0;
        if wide == 0 || high == 0 || left + wide > across || (top + high) * across > rows.len() || from.pixels.len() < from.width * from.height * 4 || from.pixels.is_empty() {
            return;
        }
        // Between which two pixels each one lies, and how near to the second.
        let places = |n: usize, to: usize| (0..to).map(|i| {
            let at = ((i as f32 + 0.5) * n as f32 / to as f32 - 0.5).clamp(0.0, (n - 1) as f32);
            (at as usize, (at.fract() * 256.0) as u32)
        }).collect::<Vec<_>>();
        let (columns, lines) = (&places(from.width, wide), &places(from.height, high));
        // Two colors at a time.
        let mixed = |a: u32, b: u32, on: u32| {
            let two = |a: u32, b: u32| ((a & 0xFF00FF) * (256 - on) + (b & 0xFF00FF) * on) >> 8 & 0xFF00FF;
            two(a, b) | two(a >> 8, b >> 8) << 8
        };
        let source = from.pixels.as_chunks::<4>().0;
        let part = high.div_ceil(hands());
        std::thread::scope(|scope| {
            for (n, rows) in rows[top * across..][..high * across].chunks_mut(part * across).enumerate() {
                scope.spawn(move || {
                    // A row of it, as wide as it is to be: each is needed for several that are painted.
                    let stretched = |y: usize, to: &mut Vec<u32>| {
                        let row = &source[y * from.width..][..from.width];
                        to.clear();
                        to.extend(columns.iter().map(|(x, on)| mixed(u32::from_le_bytes(row[*x]), u32::from_le_bytes(row[(x + 1).min(from.width - 1)]), *on)));
                    };
                    let (mut above, mut under, mut has) = (vec![], vec![], None);
                    for (row, (y, on)) in rows.chunks_exact_mut(across).zip(&lines[n * part..]) {
                        if has != Some(*y) {
                            if has.is_some_and(|h| h + 1 == *y) {
                                std::mem::swap(&mut above, &mut under);
                            } else {
                                stretched(*y, &mut above);
                            }
                            stretched((y + 1).min(from.height - 1), &mut under);
                            has = Some(*y);
                        }
                        for ((to, a), b) in row[left..left + wide].iter_mut().zip(&above).zip(&under) {
                            *to = (mixed(*a, *b, *on) | 0xFF000000).to_le_bytes();
                        }
                    }
                });
            }
        });
    }

    /// A picture whose pixels are kept column after column.
    pub fn put_columns(&mut self, columns: &[[u8; 4]], r: Rect) {
        let (left, top, high) = (r.x as usize, r.y as usize, r.h as usize);
        let across = self.pixels.width() as usize;
        let wide = (r.w as usize).min(across.saturating_sub(left));
        let rows = self.pixels.data_mut().as_chunks_mut::<4>().0;
        let low = high.min((rows.len() / across.max(1)).saturating_sub(top));
        if wide == 0 || low == 0 {
            return;
        }
        let part = low.div_ceil(hands()).next_multiple_of(SQUARE);
        std::thread::scope(|scope| {
            for (n, rows) in rows[top * across..][..low * across].chunks_mut(part * across).enumerate() {
                scope.spawn(move || {
                    // In small squares: so what is read and what is written both stay near.
                    for (m, rows) in rows.chunks_mut(SQUARE * across).enumerate() {
                        let from = n * part + m * SQUARE;
                        for x in (0..wide).step_by(SQUARE) {
                            for (y, row) in rows.chunks_exact_mut(across).enumerate() {
                                for (i, to) in row[left + x..left + (x + SQUARE).min(wide)].iter_mut().enumerate() {
                                    *to = columns[(x + i) * high + from + y];
                                }
                            }
                        }
                    }
                });
            }
        });
    }

    pub fn whole(&self) -> Rect {
        Rect::new(0.0, 0.0, self.pixels.width() as f32, self.pixels.height() as f32)
    }

    /// A plain rectangle, inside the clip.
    pub fn fill(&mut self, r: Rect, c: Color) {
        let r = r.common(&self.clip);
        if r.w > 0.0 && r.h > 0.0 && let Some(r) = tiny_skia::Rect::from_xywh(r.x, r.y + self.lower, r.w, r.h) {
            self.pixels.fill_rect(r, &paint(c), Transform::identity(), None);
        }
    }

    /// What is behind everything.
    pub fn shade(&mut self, r: Rect, ground: Ground) {
        let (across, height) = (self.pixels.width() as usize, self.pixels.height() as f32);
        let rows = self.pixels.data_mut().chunks_exact_mut(across * 4).enumerate().take(r.bottom() as usize).skip(r.y as usize);
        let lines: Vec<usize> = (0..across).filter(|x| ground.is_line(*x)).collect();
        for (y, row) in rows {
            let bytes = |c: Color| [c.2, c.1, c.0, 255];
            let row = row.as_chunks_mut::<4>().0;
            match ground.grid {
                Some((line, _)) if ground.is_line(y) => row.fill(bytes(line)),
                grid => {
                    row.fill(bytes(ground.at(y as f32, height)));
                    lines.iter().for_each(|x| row[*x] = grid.map_or([0; 4], |g| bytes(g.0)));
                }
            }
        }
    }

    pub fn round(&mut self, r: Rect, radius: f32, c: Color) {
        if self.shape.is_square() {
            return self.fill(whole(r), c);
        }
        let r = r.common(&self.clip);
        if r.w > 0.0 && r.h > 0.0 && let Some(path) = rounded(self.shape, r, radius) {
            self.pixels.fill_path(&path, &paint(c), FillRule::Winding, Transform::from_translate(0.0, self.lower), None);
        }
    }

    /// The line around a rounded rectangle, one pixel wide, inside it.
    pub fn outline(&mut self, r: Rect, radius: f32, c: Color) {
        if self.shape.is_square() {
            return self.ring(r, 1.0, c, c);
        }
        if let Some(path) = rounded(self.shape, r.inset(0.5, 0.5), radius - 0.5) {
            self.pixels.stroke_path(&path, &paint(c), &Stroke::default(), Transform::from_translate(0.0, self.lower), None);
        }
    }

    /// A color between so many points.
    /// A line around it on whole pixels: of one color above and at the left, of another at the right and below.
    pub fn ring(&mut self, r: Rect, w: f32, light: Color, dark: Color) {
        let r = whole(r);
        self.fill(Rect::new(r.x, r.y, r.w - w, w), light);
        self.fill(Rect::new(r.x, r.y + w, w, r.h - 2.0 * w), light);
        self.fill(Rect::new(r.x, r.bottom() - w, r.w, w), dark);
        self.fill(Rect::new(r.right() - w, r.y, w, r.h - w), dark);
    }

    /// Every other pixel in one color, those between them in the other.
    pub fn checkered(&mut self, r: Rect, a: Color, b: Color) {
        let r = whole(r).common(&self.clip).common(&self.whole());
        let across = self.pixels.width() as usize;
        let (left, right) = (r.x as usize, r.right().max(r.x) as usize);
        for y in r.y as usize..r.bottom().max(r.y) as usize {
            let row = &mut self.pixels.data_mut()[(y * across + left) * 4..(y * across + right) * 4];
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let c = if (left + x + y).is_multiple_of(2) { a } else { b };
                *pixel = [c.2, c.1, c.0, 255];
            }
        }
    }

    /// A picture of letters in the middle of `r`, each pixel of it `k` wide. `alone`: only what is dark of it, in this color.
    pub fn small(&mut self, rows: &[&str], r: Rect, k: f32, alone: Option<Color>) {
        let (wide, high) = (rows.first().map_or(0, |r| r.len()) as f32 * k, rows.len() as f32 * k);
        let (left, top) = ((r.x + (r.w - wide) / 2.0).round(), (r.y + (r.h - high) / 2.0).round());
        for (y, row) in rows.iter().enumerate() {
            let mut from = 0;
            for part in row.as_bytes().chunk_by(|a, b| a == b) {
                let place = Rect::new(left + from as f32 * k, top + y as f32 * k, part.len() as f32 * k, k);
                from += part.len();
                match (pixels::color(part[0]), alone) {
                    (Some(c), None) => self.fill(place, c),
                    (Some(c), Some(alone)) if c.0 as u32 + c.1 as u32 + (c.2 as u32) < 390 => self.fill(place, alone),
                    _ => {}
                }
            }
        }
    }

    pub fn shape_of(&mut self, points: &[(f32, f32)], c: Color) {
        let mut path = PathBuilder::new();
        points.iter().enumerate().for_each(|(i, (x, y))| if i == 0 { path.move_to(*x, *y) } else { path.line_to(*x, *y) });
        path.close();
        if let Some(path) = path.finish() {
            self.pixels.fill_path(&path, &paint(c), FillRule::Winding, Transform::from_translate(0.0, self.lower), None);
        }
    }

    /// From point to point, with round ends.
    pub fn line(&mut self, points: &[(f32, f32)], width: f32, c: Color) {
        let mut line = PathBuilder::new();
        points.iter().enumerate().for_each(|(i, (x, y))| if i == 0 { line.move_to(*x, *y) } else { line.line_to(*x, *y) });
        if let Some(path) = line.finish() {
            let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            self.pixels.stroke_path(&path, &paint(c), &stroke, Transform::from_translate(0.0, self.lower), None);
        }
    }

    /// The edge of something round, half of it inside and half outside.
    pub fn ring_of(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if let Some(path) = rounded(self.shape, r, radius) {
            self.pixels.stroke_path(&path, &paint(c), &Stroke { width, ..Stroke::default() }, Transform::from_translate(0.0, self.lower), None);
        }
    }

    /// Lines along the two corners that are cut off.
    pub fn cuts(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        let n = cut(r, radius);
        for (n, x, y, there) in [(n, r.right(), r.bottom(), -1.0), (n / 2.0, r.x, r.y, 1.0)] {
            let mut line = PathBuilder::new();
            line.move_to(x, y + there * n);
            line.line_to(x + there * n, y);
            if let Some(path) = line.finish().filter(|_| n > 0.0) {
                self.pixels.stroke_path(&path, &paint(c), &Stroke { width, ..Stroke::default() }, Transform::from_translate(0.0, self.lower), None);
            }
        }
    }

    /// A thicker one, of short pieces.
    pub fn dashed(&mut self, r: Rect, radius: f32, width: f32, c: Color) {
        if let Some(path) = rounded(self.shape, r, radius) {
            let stroke = Stroke { width, dash: tiny_skia::StrokeDash::new(vec![4.0 * width, 3.0 * width], 0.0), ..Stroke::default() };
            self.pixels.stroke_path(&path, &paint(c), &stroke, Transform::from_translate(0.0, self.lower), None);
        }
    }

    pub fn circle(&mut self, x: f32, y: f32, radius: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, radius) {
            let paint = |c| Paint { anti_alias: !self.shape.is_square(), ..paint(c) };
            self.pixels.fill_path(&path, &paint(c), FillRule::Winding, Transform::from_translate(0.0, self.lower), None);
        }
    }

    /// A part of a ring, so thick, inside this radius. It goes round once from 0 to 1, beginning at the top.
    pub fn arc(&mut self, (x, y): (f32, f32), radius: f32, width: f32, from: f32, to: f32, c: Color) {
        let r = radius - width / 2.0;
        // Pieces so short that nobody sees that they are straight.
        let n = (((to - from) * 160.0).ceil() as usize).max(1);
        let mut line = PathBuilder::new();
        for i in 0..=n {
            let angle = (from + (to - from) * i as f32 / n as f32) * std::f32::consts::TAU;
            let (x, y) = (x + r * angle.sin(), y - r * angle.cos());
            if i == 0 { line.move_to(x, y) } else { line.line_to(x, y) }
        }
        if let Some(path) = line.finish().filter(|_| to > from) {
            let paint = |c| Paint { anti_alias: !self.shape.is_square(), ..paint(c) };
            self.pixels.stroke_path(&path, &paint(c), &Stroke { width, ..Stroke::default() }, Transform::from_translate(0.0, self.lower), None);
        }
    }

    pub fn image(&mut self, image: &Pixmap, x: f32, y: f32, opacity: f32) {
        let how = PixmapPaint { opacity, ..PixmapPaint::default() };
        self.pixels.draw_pixmap(x.round() as i32, (y + self.lower).round() as i32, image.as_ref(), &how, Transform::identity(), None);
    }

    /// The same, but only what is inside the clip.
    pub fn image_inside(&mut self, image: &Pixmap, x: f32, y: f32, opacity: f32) {
        let r = Rect::new(x.round(), y.round(), image.width() as f32, image.height() as f32);
        let seen = r.common(&self.clip);
        if seen == r {
            return self.image(image, x, y, opacity);
        }
        if seen.w > 0.0 && seen.h > 0.0 && let Some(to) = tiny_skia::Rect::from_xywh(seen.x, seen.y + self.lower, seen.w, seen.h) {
            let place = Transform::from_translate(r.x, r.y + self.lower.round());
            let shader = tiny_skia::Pattern::new(image.as_ref(), tiny_skia::SpreadMode::Pad, tiny_skia::FilterQuality::Nearest, opacity, place);
            self.pixels.fill_rect(to, &Paint { shader, anti_alias: false, ..Paint::default() }, Transform::identity(), None);
        }
    }

    /// A part of the window as it is now, as a picture.
    pub fn copy(&self, r: Rect) -> Option<Pixmap> {
        let r = r.common(&self.whole());
        let (x, y, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        let mut to = Pixmap::new(w as u32, h as u32)?;
        let across = self.pixels.width() as usize * 4;
        let from = self.pixels.as_ref().data().chunks_exact(across).skip(y);
        to.data_mut().chunks_exact_mut(w * 4).zip(from).for_each(|(to, from)| to.copy_from_slice(&from[x * 4..][..w * 4]));
        Some(to)
    }

    /// Such a picture somewhere else, inside the clip. Nothing shines through it.
    pub fn put(&mut self, picture: &Pixmap, x: f32, y: f32) {
        let (x, y) = (x.round(), y.round());
        let r = Rect::new(x, y, picture.width() as f32, picture.height() as f32).common(&self.clip).common(&self.whole());
        if r.w < 1.0 || r.h < 1.0 {
            return;
        }
        let (left, top, w) = (r.x.ceil() as usize, r.y.ceil() as usize, (r.right().floor() - r.x.ceil()).max(0.0) as usize * 4);
        let (across, wide) = (self.pixels.width() as usize * 4, picture.width() as usize * 4);
        let from = picture.data().chunks_exact(wide).skip((top as f32 - y) as usize);
        let to = self.pixels.data_mut().chunks_exact_mut(across).take(r.bottom().floor() as usize).skip(top);
        let skipped = (left as f32 - x) as usize * 4;
        to.zip(from).for_each(|(to, from)| to[left * 4..][..w].copy_from_slice(&from[skipped..][..w]));
    }

    /// Paint something that is only partly there, `k` from 0 to 1: what is under it shines through. It is all inside `r`.
    pub fn veiled(&mut self, r: Rect, k: f32, lower: f32, draw: impl FnOnce(&mut Canvas)) {
        if k >= 1.0 && lower == 0.0 {
            return draw(self);
        }
        let r = Rect::new((r.x - 1.0).floor(), (r.y + lower.min(0.0) - 1.0).floor(), r.w.ceil() + 3.0, (r.h + lower.abs()).ceil() + 3.0);
        let r = r.common(&self.whole());
        let Some(before) = self.copy(r) else { return };
        let was = std::mem::replace(&mut self.lower, lower.round());
        draw(self);
        self.lower = was;
        let k = (k.clamp(0.0, 1.0) * 256.0) as u32;
        if k >= 256 {
            return;
        }
        let across = self.pixels.width() as usize * 4;
        let (x, w) = (r.x as usize * 4, before.width() as usize * 4);
        let rows = self.pixels.data_mut().chunks_exact_mut(across).skip(r.y as usize);
        for (row, old) in rows.zip(before.data().chunks_exact(w)) {
            row[x..][..w].iter_mut().zip(old).for_each(|(new, old)| *new = ((*new as u32 * k + *old as u32 * (256 - k)) >> 8) as u8);
        }
    }

    /// Paint rows that begin above `r` or end below it, by `over` at most: what is there stays as it is.
    pub fn inside(&mut self, r: Rect, over: f32, draw: impl FnOnce(&mut Canvas)) {
        let bands = [Rect::new(r.x, r.y + self.lower - over, r.w, over), Rect::new(r.x, r.bottom() + self.lower, r.w, over)];
        let bands = bands.map(|b| b.common(&self.whole())).map(|b| (self.copy(b), b));
        let clip = std::mem::replace(&mut self.clip, r);
        draw(self);
        self.clip = self.whole();
        for (kept, b) in &bands {
            if let Some(kept) = kept {
                self.put(kept, b.x, b.y);
            }
        }
        self.clip = clip;
    }

    /// The window's background again outside the corners of something; if they are round only of the lower ones.
    pub fn corners(&mut self, r: Rect, radius: f32, ground: Ground) {
        let (across, height) = (self.pixels.width() as usize, self.pixels.height() as f32);
        if self.shape != Shape::Round {
            let c = if self.shape == Shape::Cut { cut(r, radius) } else { 0.0 };
            for (c, x, y, there) in [(c, r.right(), r.bottom(), -1.0), (c / 2.0, r.x, r.y, 1.0)] {
                let n = c.ceil() as usize;
                for i in 0..n * n {
                    let (i, j) = ((i / n) as f32 + 0.5, (i % n) as f32 + 0.5);
                    let (x, y) = ((x + there * i).floor().max(0.0) as usize, (y + there * j).floor().max(0.0) as usize);
                    if i + j < c && x < across && y < height as usize {
                        let color = if ground.is_line(x) || ground.is_line(y) { ground.grid.map_or(ground.top, |g| g.0) } else { ground.at(y as f32, height) };
                        self.pixels.data_mut()[(y * across + x) * 4..][..3].copy_from_slice(&[color.2, color.1, color.0]);
                    }
                }
            }
            return;
        }
        let n = radius.ceil() as usize;
        let (left, right, low) = (r.x as usize, r.right() as usize, r.bottom() as usize);
        for i in 0..n {
            for j in 0..n {
                // How far the pixel is outside the circle.
                let out = ((radius - i as f32 - 0.5).hypot(radius - j as f32 - 0.5) - radius + 0.5).clamp(0.0, 1.0);
                let y = low - 1 - j;
                if out == 0.0 || y >= height as usize || right > across {
                    continue;
                }
                let back = ground.at(y as f32, height);
                for x in [left + i, right - 1 - i] {
                    let pixel = &mut self.pixels.data_mut()[(y * across + x) * 4..][..3];
                    let part = |to: &mut u8, c: u8| *to = (*to as f32 + (c as f32 - *to as f32) * out).round() as u8;
                    part(&mut pixel[0], back.2);
                    part(&mut pixel[1], back.1);
                    part(&mut pixel[2], back.0);
                }
            }
        }
    }

    /// Text in the middle of the height of `r`. Its width, as drawn.
    pub fn text(&mut self, font: Font, s: &str, r: Rect, c: Color, align: Align) -> f32 {
        let mut clip = self.clip;
        clip.y += self.lower;
        let clip = clip.common(&self.whole());
        let mask = self.text.mask(font, s, r.w as i32);
        let free = r.w - mask.width as f32;
        let x = r.x + if align == Align::Left { 0.0 } else if align == Align::Centre { free / 2.0 } else { free };
        let (x, y) = (x.round() as i32, (r.y + self.lower + (r.h - mask.height as f32) / 2.0).round() as i32);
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
        if self.shape.is_square() && icon == Icon::Star {
            return self.small(&pixels::STAR, r, (size / 13.0).round().max(1.0), Some(c));
        }
        // What is white stands on something dark, and those pictures are for light ground.
        if self.shape.is_square() && let Some(small) = icon.small().filter(|_| (c.0, c.1, c.2) != (255, 255, 255)) {
            return self.small(small.rows(), r, (size / 16.0).round().max(1.0), None);
        }
        self.sign(icon, r, size, c);
    }

    /// The same, but never as one of the small pictures.
    pub fn sign(&mut self, icon: Icon, r: Rect, size: f32, c: Color) {
        let k = size / 16.0;
        let at = Transform::from_row(k, 0.0, 0.0, k, r.x + (r.w - size) / 2.0, r.y + self.lower + (r.h - size) / 2.0);
        let (filled, lines) = icon.paths(self.shape);
        let paint = |c| Paint { anti_alias: !self.shape.is_square(), ..paint(c) };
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
    /// What somebody says.
    Lyrics,
    Queue,
    /// The same lines, and a plus at their end.
    AddTo,
    /// A wand with its sparks.
    Wand,
    Gear,
    /// A small window inside a big one.
    Mini,
    Dots,
    /// A keyboard.
    Keys,
    Info,
    /// Half of it light, half dark.
    Palette,
    Search,
    Clear,
    Home,
    /// Three bars: how much was heard.
    Bars,
    Note,
    Disc,
    Person,
    /// Four squares.
    Grid,
    Globe,
    Phone,
    /// One cover, and others behind it at both sides.
    Flow,
    /// Lines with a note at the end: a playlist.
    List,
    Plus,
    Star,
    Ipod,
    /// A triangle over a line.
    Eject,
    /// An arrow into a tray.
    Down,
    /// Hills and the sun, in a frame; and a piece of a film.
    Picture,
    Film,
    /// Over the whole screen, and back.
    Larger,
    Smaller,
    Back,
    Tick,
    /// There is more behind it, or under it.
    More,
    Unfold,
    Minimize,
    Maximize,
    Restore,
    /// The window's own cross.
    Shut,
    Close,
}

impl Icon {
    /// What it is in the old look, if somebody drew it.
    fn small(self) -> Option<Small> {
        Some(match self {
            Icon::Home => Small::Home,
            Icon::Ipod => Small::Ipod,
            Icon::Note => Small::Songs,
            Icon::Disc => Small::Album,
            Icon::Person => Small::Artist,
            Icon::Bars => Small::Chart,
            Icon::List => Small::List,
            Icon::Lyrics => Small::Lyrics,
            Icon::Queue => Small::Queue,
            Icon::Wand => Small::Wand,
            Icon::Sound => Small::Sliders,
            Icon::Speaker => Small::Speaker,
            Icon::Muted => Small::Muted,
            Icon::Flow => Small::Flow,
            Icon::Gear => Small::Gear,
            Icon::Shuffle => Small::Shuffle,
            Icon::Repeat => Small::Repeat,
            Icon::RepeatOne => Small::RepeatOne,
            Icon::AddTo => Small::AddTo,
            _ => return None,
        })
    }

    /// What is filled and what is drawn as lines, on a field of 16 by 16.
    fn paths(self, corners: Shape) -> (PathBuilder, PathBuilder) {
        let rounded = |r: Rect, radius: f32| rounded(corners, r, radius);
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
            Icon::Phone => {
                if let Some(case) = rounded(Rect::new(4.2, 1.4, 7.6, 13.2), 1.7) {
                    l.push_path(&case);
                }
                shape(&mut l, &[(7.0, 12.2), (9.0, 12.2)], false);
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
                shape(&mut f, &[(x(3.25), 1.5), (x(9.75), 8.0), (x(3.25), 14.5)], true);
                shape(&mut f, &[(x(10.15), 1.5), (x(12.75), 1.5), (x(12.75), 14.5), (x(10.15), 14.5)], true);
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
            Icon::Lyrics => {
                if let Some(bubble) = rounded(Rect::new(1.4, 2.0, 13.2, 9.6), 3.0) {
                    l.push_path(&bubble);
                }
                shape(&mut f, &[(4.4, 11.4), (3.8, 14.8), (8.2, 11.4)], true);
                shape(&mut l, &[(4.4, 5.3), (9.6, 5.3)], false);
                shape(&mut l, &[(4.4, 8.3), (11.6, 8.3)], false);
            }
            Icon::Queue => {
                shape(&mut l, &[(2.4, 4.0), (13.6, 4.0)], false);
                shape(&mut l, &[(2.4, 8.0), (13.6, 8.0)], false);
                shape(&mut l, &[(2.4, 12.0), (8.0, 12.0)], false);
            }
            Icon::AddTo => {
                [3.6, 7.0, 10.4].into_iter().for_each(|y| shape(&mut l, &[(1.8, y), (8.6, y)], false));
                shape(&mut l, &[(12.0, 7.4), (12.0, 13.8)], false);
                shape(&mut l, &[(8.8, 10.6), (15.2, 10.6)], false);
            }
            Icon::Wand => {
                let spark = |p: &mut PathBuilder, x: f32, y: f32, o: f32, i: f32| shape(p, &[(x, y - o), (x + i, y - i), (x + o, y), (x + i, y + i), (x, y + o), (x - i, y + i), (x - o, y), (x - i, y - i)], true);
                shape(&mut l, &[(2.2, 13.8), (8.8, 7.2)], false);
                shape(&mut l, &[(2.6, 13.4), (8.8, 7.2)], false);
                spark(&mut f, 11.2, 4.8, 4.4, 1.3);
                spark(&mut f, 4.2, 4.0, 2.4, 0.7);
            }
            Icon::Gear => {
                // Eight teeth around a ring.
                let points: Vec<_> = (0..32).map(|i| {
                    let (angle, far) = ((i as f32 - 1.5) * std::f32::consts::PI / 16.0, if i % 4 < 2 { 7.2 } else { 5.4 });
                    let angle = angle + if i % 4 == 0 { 0.05 } else if i % 4 == 1 { -0.05 } else { 0.0 };
                    (8.0 + far * angle.sin(), 8.0 - far * angle.cos())
                }).collect();
                shape(&mut f, &points, true);
                f.push_circle(8.0, 8.0, 2.5);
            }
            Icon::Dots => [3.0, 8.0, 13.0].into_iter().for_each(|x| f.push_circle(x, 8.0, 1.5)),
            Icon::Mini => {
                if let Some(big) = rounded(Rect::new(3.86, 4.5, 8.28, 7.0), 2.04) {
                    l.push_path(&big);
                }
                if let Some(small) = rounded(Rect::new(6.73, 6.45, 4.14, 3.78), 1.15) {
                    f.push_path(&small);
                }
            }
            Icon::Keys => {
                if let Some(board) = rounded(Rect::new(1.2, 3.4, 13.6, 9.2), 2.2) {
                    l.push_path(&board);
                }
                [4.4, 6.8, 9.2, 11.6].into_iter().for_each(|x| f.push_circle(x, 6.6, 0.75));
                shape(&mut l, &[(5.0, 9.8), (11.0, 9.8)], false);
            }
            Icon::Info => {
                l.push_circle(8.0, 8.0, 6.4);
                f.push_circle(8.0, 5.0, 0.95);
                shape(&mut l, &[(8.0, 7.7), (8.0, 11.2)], false);
            }
            Icon::Palette => {
                l.push_circle(8.0, 8.0, 6.0);
                f.move_to(8.0, 2.0);
                f.cubic_to(11.3, 2.0, 14.0, 4.7, 14.0, 8.0);
                f.cubic_to(14.0, 11.3, 11.3, 14.0, 8.0, 14.0);
                f.close();
            }
            Icon::Globe => {
                l.push_circle(8.0, 8.0, 6.2);
                l.move_to(8.0, 1.8);
                l.cubic_to(4.4, 5.2, 4.4, 10.8, 8.0, 14.2);
                l.cubic_to(11.6, 10.8, 11.6, 5.2, 8.0, 1.8);
                shape(&mut l, &[(1.8, 8.0), (14.2, 8.0)], false);
            }
            Icon::Flow => {
                [(4.6, 3.8, 6.8, 8.4, 1.4), (0.9, 5.2, 2.3, 5.6, 0.7), (12.8, 5.2, 2.3, 5.6, 0.7)].into_iter().filter_map(|(x, y, w, h, r)| rounded(Rect::new(x, y, w, h), r)).for_each(|p| f.push_path(&p));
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
            Icon::Home => {
                shape(&mut l, &[(1.8, 8.2), (8.0, 2.4), (14.2, 8.2)], false);
                // With an open door.
                shape(&mut f, &[(3.6, 7.8), (8.0, 3.7), (12.4, 7.8), (12.4, 13.8), (9.6, 13.8), (9.6, 9.8), (6.4, 9.8), (6.4, 13.8), (3.6, 13.8)], true);
            }
            Icon::Bars => [(2.2, 8.6), (6.7, 5.6), (11.2, 2.4)].into_iter().for_each(|(x, y)| rect(&mut f, x, y, 2.6, 13.6 - y)),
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
            Icon::Grid => [(2.2, 2.2), (9.0, 2.2), (2.2, 9.0), (9.0, 9.0)].into_iter().for_each(|(x, y)| rect(&mut f, x, y, 4.8, 4.8)),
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
            Icon::Picture => {
                l.push_path(&rounded(Rect::new(1.8, 2.8, 12.4, 10.4), 2.0).expect("a size"));
                shape(&mut l, &[(2.4, 11.2), (6.2, 7.4), (8.8, 10.0), (10.4, 8.4), (13.6, 11.2)], false);
                f.push_circle(10.8, 5.8, 1.1);
            }
            Icon::Film => {
                l.push_path(&rounded(Rect::new(1.8, 2.8, 12.4, 10.4), 2.0).expect("a size"));
                shape(&mut f, &[(6.4, 5.4), (10.8, 8.0), (6.4, 10.6)], true);
            }
            Icon::Larger | Icon::Smaller => {
                // Four corners, that open to the outside or to the inside.
                let (tip, end) = if self == Icon::Larger { (2.8, 6.2) } else { (6.2, 2.8) };
                for (x, y) in [(false, false), (true, false), (false, true), (true, true)] {
                    let at = |far: bool, v: f32| if far { 16.0 - v } else { v };
                    shape(&mut l, &[(at(x, tip), at(y, end)), (at(x, tip), at(y, tip)), (at(x, end), at(y, tip))], false);
                }
            }
            Icon::Tick => shape(&mut l, &[(2.8, 8.4), (6.4, 12.0), (13.2, 4.6)], false),
            Icon::More => shape(&mut l, &[(6.0, 3.0), (11.0, 8.0), (6.0, 13.0)], false),
            Icon::Unfold => shape(&mut l, &[(3.0, 5.5), (8.0, 10.5), (13.0, 5.5)], false),
            // The window's buttons, as they always were in Mixtape. These and the small window's are drawn bigger than
            // the others (see `WINDOW` in the strip), so that their lines are bolder.
            Icon::Minimize => shape(&mut l, &[(4.5, 8.0), (11.5, 8.0)], false),
            Icon::Maximize => {
                if let Some(all) = rounded(Rect::new(4.5, 4.5, 7.0, 7.0), 2.04) {
                    l.push_path(&all);
                }
            }
            Icon::Restore => {
                if let Some(front) = rounded(Rect::new(4.5, 5.9, 5.6, 5.6), 1.63) {
                    l.push_path(&front);
                }
                // As much of the one behind it as looks out.
                if corners == Shape::Round {
                    l.move_to(6.1, 3.9);
                    l.quad_to(6.6, 3.1, 7.5, 3.1);
                    l.line_to(9.9, 3.1);
                    l.quad_to(11.5, 3.1, 11.5, 4.7);
                    l.line_to(11.5, 7.1);
                    l.quad_to(11.5, 8.0, 10.7, 8.5);
                } else {
                    shape(&mut l, &[(6.4, 3.1), (11.5, 3.1), (11.5, 8.2)], false);
                }
            }
            Icon::Shut => {
                shape(&mut l, &[(4.5, 4.5), (11.5, 11.5)], false);
                shape(&mut l, &[(11.5, 4.5), (4.5, 11.5)], false);
            }
        }
        (f, l)
    }
}

/// A picture made `size` pixels big, with such corners, ready to be drawn. The middle of one that isn't square.
pub fn picture(image: &image::RgbaImage, size: u32, shape: Shape, radius: f32) -> Option<Pixmap> {
    let (w, h) = image.dimensions();
    let side = w.min(h);
    let middle = image::imageops::crop_imm(image, (w - side) / 2, (h - side) / 2, side, side);
    let small = if side == size { middle.to_image() } else { image::imageops::resize(&*middle, size, size, image::imageops::FilterType::Triangle) };
    let mut out = Pixmap::new(size, size)?;
    out.fill_path(&rounded(shape, Rect::new(0.0, 0.0, size as f32, size as f32), radius)?, &paint(rgb(255, 255, 255)), FillRule::Winding, Transform::identity(), None);
    for (to, from) in out.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(small.pixels()) {
        let alpha = to[3] as u32 * from[3] as u32 / 255;
        *to = [from[2], from[1], from[0], 255].map(|c| (c as u32 * alpha / 255) as u8);
    }
    if shape == Shape::Coarse {
        coarsen(&mut out);
    }
    Some(out)
}

/// As a screen with 256 colors showed a picture: six steps of red, green and blue, rounded differently from pixel to pixel.
fn coarsen(picture: &mut Pixmap) {
    let wide = picture.width() as usize;
    for (y, row) in picture.data_mut().chunks_exact_mut(wide * 4).enumerate() {
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            coarse(pixel, x, y);
        }
    }
}

/// The same for columns, the first of which is the `left`th.
pub fn coarsen_columns(pixels: &mut [[u8; 4]], high: usize, left: usize) {
    for (x, column) in pixels.chunks_exact_mut(high).enumerate() {
        for (y, pixel) in column.iter_mut().enumerate() {
            coarse(pixel, left + x, y);
        }
    }
}

fn coarse(pixel: &mut [u8; 4], x: usize, y: usize) {
    /// Those that such a screen had besides.
    const OWN: [[u8; 3]; 6] = [[128, 128, 128], [192, 192, 192], [192, 220, 192], [240, 202, 166], [240, 251, 255], [164, 160, 160]];
    const STEPS: [[u32; 8]; 8] = {
        let mut steps = [[0; 8]; 8];
        let mut i = 0;
        while i < 64 {
            let (x, y, mut bit) = (i % 8, i / 8, 0);
            while bit < 3 {
                steps[y][x] = steps[y][x] << 2 | (((x ^ y) >> bit & 1) << 1 | (y >> bit & 1)) as u32;
                bit += 1;
            }
            i += 1;
        }
        steps
    };
    let [b, g, r, alpha] = *pixel;
    let is_dark = [b, g, r].iter().all(|c| matches!(c, 0 | 128));
    if alpha < 255 || is_dark || OWN.contains(&[b, g, r]) {
        return;
    }
    let up = (2 * STEPS[y % 8][x % 8] + 1) * 51;
    let step = |c: u8| (((c as u32 * 128 + up) / 6528).min(5) * 51) as u8;
    *pixel = [step(b), step(g), step(r), 255];
}

/// A square picture in another size, with such corners; `light` lets white shine over it, up to 1.
pub fn fitted(from: &Pixmap, size: u32, shape: Shape, radius: f32, light: f32) -> Option<Pixmap> {
    let (mut out, side) = (Pixmap::new(size, size)?, from.width().min(from.height()) as usize);
    // Between which two pixels each one lies, and how near to the second.
    let step = side as f32 / size as f32;
    let places: Vec<(usize, usize, u32)> = (0..size).map(|i| {
        let at = ((i as f32 + 0.5) * step - 0.5).clamp(0.0, (side - 1) as f32);
        (at as usize, (at as usize + 1).min(side - 1), (at.fract() * 256.0) as u32)
    }).collect();
    let (pixels, across, light) = (from.data(), from.width() as usize * 4, (light.clamp(0.0, 1.0) * 256.0) as u32);
    for (row, (above, under, down)) in out.data_mut().chunks_exact_mut(size as usize * 4).zip(&places) {
        let (above, under) = (&pixels[above * across..][..across], &pixels[under * across..][..across]);
        for (to, (left, right, on)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&places) {
            for (n, to) in to.iter_mut().enumerate() {
                let mixed = |line: &[u8]| line[left * 4 + n] as u32 * (256 - on) + line[right * 4 + n] as u32 * on;
                let color = (mixed(above) * (256 - down) + mixed(under) * down + (1 << 15)) >> 16;
                *to = if n == 3 { color } else { color + (((255 - color) * light) >> 8) } as u8;
            }
        }
    }
    match shape {
        Shape::Square => {}
        Shape::Coarse => coarsen(&mut out),
        _ if radius > 0.0 => round_off(&mut out, shape, radius),
        _ => {}
    }
    Some(out)
}

/// A whole picture in another size.
pub fn stretched(from: &Pixmap, width: u32, height: u32, shape: Shape) -> Option<Pixmap> {
    let image = image::RgbaImage::from_raw(from.width(), from.height(), from.data().to_vec())?;
    let large = image::imageops::resize(&image, width, height, image::imageops::FilterType::CatmullRom);
    let mut out = Pixmap::from_vec(large.into_raw(), tiny_skia::IntSize::from_wh(width, height)?)?;
    if shape == Shape::Coarse {
        coarsen(&mut out);
    }
    Some(out)
}

/// The same picture as it is drawn from; nothing of it can be seen through.
pub fn uncut(image: &image::RgbaImage) -> Option<Pixmap> {
    let pixels = image.pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    Pixmap::from_vec(pixels, tiny_skia::IntSize::from_wh(image.width(), image.height())?)
}

/// A square that goes from one color to another, from its upper left.
pub fn tile(size: u32, shape: Shape, radius: f32, from: Color, to: Color, light: f32) -> Option<Pixmap> {
    let mut out = Pixmap::new(size, size)?;
    let [from, to] = [from, to].map(|c| mix(c, rgb(255, 255, 255), light));
    // Steeper than from corner to corner.
    let (x, y) = (60f32.to_radians().cos(), 60f32.to_radians().sin());
    let far = (size as f32 * (x + y)).max(1.0);
    for (row, pixels) in out.data_mut().chunks_exact_mut(size as usize * 4).enumerate() {
        for (column, to_pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let c = mix(from, to, (column as f32 * x + row as f32 * y) / far);
            *to_pixel = [c.2, c.1, c.0, 255];
        }
    }
    if radius > 0.0 {
        round_off(&mut out, shape, radius);
    }
    Some(out)
}

/// Such corners, and a fine line along the edge.
fn round_off(square: &mut Pixmap, shape: Shape, radius: f32) {
    let size = square.width() as usize;
    let corner = radius.ceil() as usize;
    let edge = Rect::new(0.0, 0.0, size as f32, size as f32);
    if let Some(path) = rounded(shape, edge.inset(0.5, 0.5), radius - 0.5) {
        square.stroke_path(&path, &paint(rgb(255, 255, 255).alpha(0.09)), &Stroke::default(), Transform::identity(), None);
    }
    if shape != Shape::Round {
        if let (Some(path), Some(mut mask)) = (rounded(shape, edge, radius), tiny_skia::Mask::new(square.width(), square.height())) {
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
            square.apply_mask(&mask);
        }
        return;
    }
    let pixels = square.data_mut().as_chunks_mut::<4>().0;
    for i in 0..corner.min(size / 2) {
        for j in 0..corner.min(size / 2) {
            let inside = (radius - (radius - i as f32 - 0.5).hypot(radius - j as f32 - 0.5) + 0.5).clamp(0.0, 1.0);
            if inside < 1.0 {
                for (x, y) in [(i, j), (size - 1 - i, j), (i, size - 1 - j), (size - 1 - i, size - 1 - j)] {
                    let pixel = &mut pixels[y * size + x];
                    *pixel = pixel.map(|c| (c as f32 * inside).round() as u8);
                }
            }
        }
    }
}
