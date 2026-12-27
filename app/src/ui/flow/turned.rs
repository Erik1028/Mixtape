//! A cover that is turned about its upright middle, as it is seen from near by, and its picture in the floor under it.
//! It is painted column by column, and so are the pixels kept that it is painted on: one column after the other.

use crate::draw::Color;
use tiny_skia::Pixmap;

/// How far a cover beside the middle is turned.
const ANGLE: f32 = 70.0;
/// From how far it is seen, in sides of a cover.
const AWAY: f32 = 1.85;
/// Of its round corners, in sides of a cover.
const CORNER: f32 = 0.12;
/// Of the floor's color in the picture under the cover: at its beginning, and how much more at its end.
const DULL: (f32, f32) = (0.66, 0.34);

/// A cover, ready to be turned: column after column, and the same half as wide, and again half as wide...
pub struct Cover {
    pub side: usize,
    /// So many pixels are kept of a column: one more at its top and some at its end, so that nobody has to look whether there is a next one.
    tall: usize,
    /// How many columns each has, and their pixels.
    levels: Vec<(usize, Vec<[u8; 4]>)>,
}

impl Cover {
    /// `ground` is seen through it where it is transparent.
    pub fn new(from: &Pixmap, ground: Color) -> Cover {
        let (side, across) = (from.width().min(from.height()) as usize, from.width() as usize);
        let (pixels, ground) = (from.data().as_chunks::<4>().0, [ground.2, ground.1, ground.0]);
        let tall = (side + 2).next_multiple_of(4);
        let mut first = vec![[255; 4]; side * tall];
        let color = |p: [u8; 4]| {
            let through = 255 - p[3] as u32;
            if through == 0 { p } else { std::array::from_fn(|i| if i == 3 { 255 } else { (p[i] as u32 + ground[i] as u32 * through / 255).min(255) as u8 }) }
        };
        // Some columns at once: what is read of a row then lies together.
        for (n, columns) in first.chunks_mut(16 * tall).enumerate() {
            for y in 0..side {
                for (column, p) in columns.chunks_exact_mut(tall).zip(&pixels[y * across + n * 16..]) {
                    column[y + 1] = color(*p);
                }
            }
        }
        for column in first.chunks_exact_mut(tall) {
            let last = column[side];
            column[0] = column[1];
            column[side + 1..].fill(last);
        }
        let mut levels = vec![(side, first)];
        while let Some((many, columns)) = levels.last().filter(|l| l.0 > 6) {
            let half = many.div_ceil(2);
            let column = |i: usize| columns[i.min(many - 1) * tall..][..tall].as_flattened();
            let mut next = vec![[0; 4]; half * tall];
            for (i, to) in next.chunks_exact_mut(tall).enumerate() {
                for ((to, a), b) in to.as_flattened_mut().iter_mut().zip(column(2 * i)).zip(column(2 * i + 1)) {
                    *to = (*a as u16 + *b as u16).div_ceil(2) as u8;
                }
            }
            levels.push((half, next));
        }
        Cover { side, tall, levels }
    }
}

/// Where a cover is, and how far it is turned.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// Its left edge, and the height that its middle is at.
    pub x: f32,
    pub middle: f32,
    /// How high its near edge is.
    pub high: f32,
    /// From 0, flat, to 1.
    pub turn: f32,
    /// The near edge is the right one.
    pub right: bool,
}

impl Pose {
    pub fn wide(&self) -> f32 {
        self.high * (ANGLE * self.turn).to_radians().cos()
    }

    /// How high the far edge is, of the near one.
    fn far(&self) -> f32 {
        let deep = 0.5 * (ANGLE * self.turn).to_radians().sin();
        (AWAY - deep) / (AWAY + deep)
    }

    /// At a place across: how high it is there, of the near edge, and which part of the cover that is, from its left.
    fn at(&self, x: f32) -> (f32, f32) {
        let (across, far) = (((x - self.x) / self.wide()).clamp(0.0, 1.0), self.far());
        let from_near = if self.right { 1.0 - across } else { across };
        let high = 1.0 - from_near + from_near * far;
        let part = from_near * far / high;
        (high, if self.right { 1.0 - part } else { part })
    }

    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.wide() && (y - self.middle).abs() < self.at(x).0 * self.high / 2.0
    }
}

/// How much a round corner takes off here, at the top as at the bottom.
fn corner(part: f32, round: bool) -> f32 {
    let into = CORNER - part.min(1.0 - part);
    if into <= 0.0 || !round { 0.0 } else { CORNER - (CORNER * CORNER - into * into).max(0.0).sqrt() }
}

/// What a cover is painted on.
pub struct Ground<'a> {
    /// Column after column, each so high.
    pub pixels: &'a mut [[u8; 4]],
    pub high: usize,
    /// Where the first one is.
    pub left: i32,
    pub floor: Color,
    /// It is seen in the floor.
    pub mirror: bool,
    /// The covers have round corners.
    pub round: bool,
    /// What it is darkened with, and how much at a place across.
    pub shadow: Color,
    pub dark: &'a dyn Fn(f32) -> f32,
}

/// Of so many 256ths each: a part of one color and a part of another, and of a third.
fn sum(parts: [([u8; 4], u32); 3]) -> [u8; 4] {
    // Two of the four at once, each with room for what comes when they are multiplied.
    let (mut one, mut two) = (0x0080_0080, 0x0080_0080);
    for (c, k) in parts {
        let c = u32::from_le_bytes(c);
        one += (c & 0x00ff_00ff) * k;
        two += (c >> 8 & 0x00ff_00ff) * k;
    }
    (one >> 8 & 0x00ff_00ff | two & 0xff00_ff00).to_le_bytes()
}

/// Four columns of the cover, so much of each, and the shadow over them.
fn mixed(to: &mut [[u8; 4]], from: [&[[u8; 4]]; 4], share: [u16; 4], shadow: [u16; 4]) {
    let shadow: [u16; 16] = std::array::from_fn(|i| shadow[i % 4]);
    let [a, b, c, d] = from.map(|f| f.as_flattened().as_chunks::<16>().0);
    for ((((to, a), b), c), d) in to.as_flattened_mut().as_chunks_mut::<16>().0.iter_mut().zip(a).zip(b).zip(c).zip(d) {
        for i in 0..16 {
            to[i] = ((a[i] as u16 * share[0] + b[i] as u16 * share[1] + c[i] as u16 * share[2] + d[i] as u16 * share[3] + shadow[i]) >> 8) as u8;
        }
    }
}

/// Each pixel with half of its two neighbors.
fn soften(column: &mut [[u8; 4]]) {
    let mut above = column[0];
    for i in 0..column.len() - 1 {
        let (is, below) = (column[i], column[i + 1]);
        column[i] = std::array::from_fn(|n| ((above[n] as u16 + 2 * is[n] as u16 + below[n] as u16 + 2) >> 2) as u8);
        above = is;
    }
}

/// Only what is between `seen.0` and `seen.1`: other covers hide the rest. `k` is how much of it is there.
pub fn paint(on: &mut Ground, cover: &Cover, pose: &Pose, seen: (f32, f32), k: f32, column: &mut Vec<[u8; 4]>) {
    let (left, wide, side, tall) = (pose.x, pose.wide(), cover.side as f32, cover.tall);
    let right = left + wide;
    let from = (left.max(seen.0).floor() as i32).max(on.left);
    let to = (right.min(seen.1).ceil() as i32).min(on.left + (on.pixels.len() / on.high) as i32);
    let (floor, long, far) = (pose.middle + pose.high / 2.0, pose.high / 2.0, pose.far());
    let parts = |c: Color| [c.2, c.1, c.0].map(|c| c as f32);
    let (dull, shadow) = (parts(on.floor), parts(on.shadow));
    let bottom = on.high as i32;
    column.clear();
    column.resize(tall, [255; 4]);
    // In the picture under it: how much of the floor's color there is at this height, and how much of all that is there.
    let under = |y: i32| {
        let gone = ((y as f32 + 0.5 - floor) / long).clamp(0.0, 1.0);
        (DULL.0 + DULL.1 * gone, ((1.0 - gone) * 2.5).min(1.0))
    };
    for x in from..to {
        let (a, b) = ((x as f32).max(left), (x as f32 + 1.0).min(right));
        if b <= a {
            continue;
        }
        let there = (b - a) * k;
        let ((high, part), (_, at_a), (_, at_b)) = (pose.at((a + b) / 2.0), pose.at(a), pose.at(b));
        // So many columns of the cover are in this one: between the two versions that are nearest to that.
        let level = (side * far / (high * high * wide)).log2().clamp(0.0, (cover.levels.len() - 1) as f32);
        let (first, between) = (level as usize, level.fract());
        let two = |level: usize| {
            let (many, columns) = &cover.levels[level.min(cover.levels.len() - 1)];
            let at = (part * *many as f32 - 0.5).clamp(0.0, (many - 1) as f32);
            let i = at as usize;
            (&columns[i * tall..][..tall], &columns[(i + 1).min(many - 1) * tall..][..tall], at.fract())
        };
        let ((c0, c1, f0), (c2, c3, f1)) = (two(first), two(first + 1));
        let dark = (on.dark)(x as f32 + 0.5);
        let bright = 256.0 * (1.0 - dark);
        // What is lost by the rounding, the first one gets: else it would be a little darker.
        let mut share = [0.0, (1.0 - between) * f0, between * (1.0 - f1), between * f1].map(|s| (s * bright) as u16);
        share[0] = bright.round() as u16 - share[1] - share[2] - share[3];
        let over = shadow.map(|c| (c * dark * 256.0) as u16);
        mixed(column, [c0, c1, c2, c3], share, [over[0] + 127, over[1] + 127, over[2] + 127, 127]);

        let high = high * pose.high;
        let top = pose.middle - high / 2.0;
        let line = &mut on.pixels[(x - on.left) as usize * on.high..][..on.high];
        // The corner's edge goes through this column from one height to another.
        let (one, other) = (corner(at_a, on.round) * high, corner(at_b, on.round) * high);
        let (cut, slope) = (one.min(other), (one - other).abs() + 1.0);
        let step = side / high;
        let edge = (1.6 - (x as f32 + 0.5 - left).min(right - x as f32 - 0.5)).clamp(0.0, 1.0);
        // Where it is a good deal smaller than the cover, none of its pixels is to be left out.
        if step > 1.25 {
            soften(column);
        }
        // The color at a place in the column, in 65536ths of its pixels.
        let color = |at: u32| {
            let (i, k) = ((at >> 16) as usize, at >> 8 & 255);
            sum([(column[i], 256 - k), (column[i + 1], k), ([0; 4], 0)])
        };
        let place = |down: f32| ((down.clamp(0.0, high) * step + 0.5) * 65536.0) as u32;
        // How much of a pixel is inside, and how near to the edge it is.
        let inside = |down: f32| {
            let near = down.min(high - down) - cut;
            (((near + 0.5) / slope).clamp(0.0, 1.0), edge.max((1.6 + (slope - 1.0) / 2.0 - near).clamp(0.0, 1.0)))
        };
        let mut put = |y: i32, color: [f32; 3], k: f32| {
            for (to, c) in line[y as usize].iter_mut().zip(color) {
                *to = (*to as f32 + (c - *to as f32) * k + 0.5) as u8;
            }
        };
        let slow = |c: [u8; 4]| [c[0], c[1], c[2]].map(|c| c as f32);
        let (below, dull) = (floor + (pose.high - high) / 2.0, std::array::from_fn::<f32, 3, _>(|i| dull[i] * (1.0 - dark) + shadow[i] * dark));
        // Nearer to its ends than this, it has to be looked at pixel by pixel; at the left and right edge everywhere.
        let margin = if edge > 0.0 { high } else { cut + (slope - 0.5).max(1.6 + (slope - 1.0) / 2.0) };
        let rows = |begin: f32, end: f32| {
            let (all, plain) = ((begin.floor() as i32, end.ceil() as i32), ((begin - cut + margin - 0.5).ceil() as i32, (end + cut - margin - 0.5).floor() as i32 + 1));
            let all = (all.0.max(0), all.1.min(bottom));
            let begin = plain.0.clamp(all.0, all.1.max(all.0));
            (all.0, begin, plain.1.clamp(begin, all.1.max(begin)), all.1)
        };

        let (begin, plain, slows, end) = rows(top + cut, top + high - cut);
        for y in (begin..plain).chain(slows..end) {
            let down = y as f32 + 0.5 - top;
            let (is, light) = inside(down);
            if is > 0.0 {
                let light = 0.13 * light * (1.0 - dark);
                put(y, slow(color(place(down))).map(|c| c + (255.0 - c) * light), is * there);
            }
        }
        // The other way round, from the floor on, and less and less of it.
        let (begin2, plain2, slows2, end2) = rows(below + cut, below + high - cut);
        let last = if on.mirror { ((floor + long).ceil() as i32).min(bottom) } else { 0 };
        for y in (begin2..plain2.min(last)).chain(slows2..end2.min(last)) {
            let down = y as f32 + 0.5 - below;
            let ((is, _), (t, k)) = (inside(high - down), under(y));
            if is > 0.0 {
                let c = slow(color(place(high - down)));
                put(y, std::array::from_fn(|i| c[i] + (dull[i] - c[i]) * t), is * there * k);
            }
        }
        let by = (step * 65536.0) as u32;
        let (mut at, share) = (place(plain as f32 + 0.5 - top), (there * 256.0).round() as u32);
        if plain < slows {
            let to = line[plain as usize..slows as usize].iter_mut();
            if share == 256 {
                to.for_each(|to| {
                    *to = color(at);
                    at += by;
                });
            } else {
                to.for_each(|to| {
                    *to = sum([(*to, 256 - share), (color(at), share), ([0; 4], 0)]);
                    at += by;
                });
            }
        }
        let slows2 = slows2.min(last);
        if plain2 < slows2 {
            let dull = [dull[0] as u8, dull[1] as u8, dull[2] as u8, 255];
            let mut at = place(high - (plain2 as f32 + 0.5 - below));
            for (y, to) in (plain2..slows2).zip(&mut line[plain2 as usize..]) {
                let (t, k) = under(y);
                let k = there * k;
                let (floor, back) = ((t * k * 256.0) as u32, ((1.0 - k) * 256.0) as u32);
                *to = sum([(color(at), 256 - floor - back), (dull, floor), (*to, back)]);
                at = at.saturating_sub(by);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::rgb;

    const GRAY: Color = rgb(40, 40, 40);

    /// Red at the left, blue at the right, brighter and brighter downwards.
    fn picture(side: u32) -> Pixmap {
        let mut p = Pixmap::new(side, side).unwrap();
        for (i, to) in p.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % side, i as u32 / side);
            *to = [(x * 255 / side) as u8, (y * 255 / side) as u8, 255 - (x * 255 / side) as u8, 255];
        }
        p
    }

    fn painted(cover: &Cover, pose: Pose, seen: (f32, f32), size: usize) -> Vec<[u8; 4]> {
        let mut pixels = vec![[40; 4]; size * size];
        // In two parts, as it is done to have it faster.
        for (i, part) in pixels.chunks_mut(size * 77).enumerate() {
            let mut ground = Ground { pixels: part, high: size, left: i as i32 * 77, floor: GRAY, mirror: true, round: true, shadow: GRAY, dark: &|_| 0.0 };
            paint(&mut ground, cover, &pose, seen, 1.0, &mut vec![]);
        }
        (0..size * size).map(|i| pixels[i % size * size + i / size]).collect()
    }

    #[test]
    fn flat_it_is_the_cover_itself() {
        let from = picture(100);
        let cover = Cover::new(&from, GRAY);
        let pixels = painted(&cover, Pose { x: 20.0, middle: 70.0, high: 100.0, turn: 0.0, right: true }, (0.0, 200.0), 200);
        let from = from.data().as_chunks::<4>().0;
        for (x, y) in [(50, 50), (20, 50), (80, 14), (3, 90), (94, 5), (50, 2)] {
            let (is, was) = (pixels[(y + 20) * 200 + x + 20], from[y * 100 + x]);
            assert!((0..3).all(|i| is[i].abs_diff(was[i]) <= 1), "{x} {y}: {is:?} {was:?}");
        }
        // Its corners are round, and nothing is beside it.
        assert!([(20, 20), (119, 20), (20, 119), (22, 21), (19, 70), (120, 70), (70, 19), (70, 175)].iter().all(|(x, y)| pixels[y * 200 + x][..3] == [40; 3]));
        // Under it the same upside down, and duller.
        let (last, under) = (pixels[115 * 200 + 70], pixels[124 * 200 + 70]);
        assert!(under[1] < last[1] && under[1] > 90, "{last:?} {under:?}");
    }

    #[test]
    fn turned_to_one_side_as_to_the_other() {
        let from = picture(120);
        let mut mirrored = from.clone();
        mirrored.data_mut().as_chunks_mut::<480>().0.iter_mut().for_each(|row| row.as_chunks_mut::<4>().0.reverse());
        let pose = Pose { x: 30.25, middle: 80.0, high: 110.0, turn: 0.6, right: false };
        let one = painted(&Cover::new(&from, GRAY), pose, (0.0, 200.0), 200);
        let other = painted(&Cover::new(&mirrored, GRAY), Pose { x: 200.0 - 30.25 - pose.wide(), right: true, ..pose }, (0.0, 200.0), 200);
        for y in 0..200 {
            for x in 0..200 {
                let (a, b) = (one[y * 200 + x], other[y * 200 + 199 - x]);
                assert!((0..3).all(|i| a[i].abs_diff(b[i]) <= 3), "{x} {y}: {a:?} {b:?}");
            }
        }
        // The near edge is as high as it was, the far one lower; and what is hidden isn't painted.
        let high = |pixels: &[[u8; 4]], x: usize| (0..135).filter(|y| pixels[y * 200 + x][..3] != [40; 3]).count();
        let (near, end) = (high(&one, 40), high(&one, (pose.x + pose.wide()) as usize - 8));
        assert!(near > 100 && end < 95, "{near} {end}");
        let part = painted(&Cover::new(&from, GRAY), pose, (30.0, 50.0), 200);
        assert!(high(&part, 40) == near && high(&part, 60) == 0);
        assert!(pose.has((40.0, 80.0)) && !pose.has((29.0, 80.0)) && pose.has((32.0, 27.0)) && !pose.has((pose.x + pose.wide() - 2.0, 30.0)));
    }

    #[test]
    fn any_place_and_any_size() {
        let cover = Cover::new(&picture(37), GRAY);
        assert_eq!(cover.levels.iter().map(|l| l.0).collect::<Vec<_>>(), [37, 19, 10, 5]);
        for turn in [0.0, 0.001, 0.4, 1.0] {
            for x in [-60.0, -3.3, 0.0, 90.5, 199.9, 260.0] {
                for (middle, high) in [(100.0, 400.0), (-20.0, 60.0), (190.0, 90.0), (100.0, 9.0)] {
                    painted(&cover, Pose { x, middle, high, turn, right: turn > 0.3 }, (-1e9, 1e9), 200);
                }
            }
        }
        painted(&Cover::new(&picture(1), GRAY), Pose { x: 3.0, middle: 90.0, high: 50.0, turn: 0.5, right: true }, (-1e9, 1e9), 200);
    }
}
