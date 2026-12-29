//! What only the old look has: edges of light and shadow, the window's title and its menus, the tree, the clock, and the line at the bottom.

use super::menu::{Menu, Pick};
use super::*;
use crate::pixels::Small;

/// How high the window's edge is, its title, the menus under it, the buttons for the music, and the line at the bottom.
const EDGE: f32 = 3.0;
const TITLE: f32 = 20.0;
const TOPS: f32 = 20.0;
const TOOLS: f32 = 66.0;
const STATUS: f32 = 22.0;
/// A row of the tree, how far those in a folder stand in, and how wide a scrollbar is.
const LINE: f32 = 20.0;
const STEP: f32 = 19.0;
pub(super) const BAR: f32 = 16.0;

pub(super) const HALF: Color = rgb(223, 223, 223);
const SHADOW: Color = rgb(128, 128, 128);
const DARK: Color = rgb(0, 0, 0);

/// The menus at the top. What comes after "&" is their letter.
pub(crate) const NAMES: [&str; 5] = ["&File", "&Edit", "&View", "&Play", "&Help"];

const UP: [&str; 4] = ["...k...", "..kkk..", ".kkkkk.", "kkkkkkk"];
const DOWN: [&str; 4] = ["kkkkkkk", ".kkkkk.", "..kkk..", "...k..."];
const TICK: [&str; 7] = ["......k", ".....kk", "k...kkk", "kk.kkk.", "kkkkk..", ".kkk...", "..k...."];
const MINIMIZE: [&str; 7] = ["......", "......", "......", "......", "......", "kkkkkk", "kkkkkk"];
const MAXIMIZE: [&str; 9] = ["kkkkkkkkk", "kkkkkkkkk", "k.......k", "k.......k", "k.......k", "k.......k", "k.......k", "k.......k", "kkkkkkkkk"];
const RESTORE: [&str; 9] = ["..kkkkkk", "..kkkkkk", "..k....k", "kkkkkk.k", "kkkkkk.k", "k....kkk", "k....k..", "k....k..", "kkkkkk.."];
const SMALLER: [&str; 9] = ["kkkkkkkkk", "kkkkkkkkk", "k.......k", "k..kkkkkk", "k..kkkkkk", "k..k....k", "k..k....k", "k..k....k", "kkkkkkkkk"];
pub(super) const CLOSE: [&str; 7] = ["kk....kk", ".kk..kk.", "..kkkk..", "...kk...", "..kkkk..", ".kk..kk.", "kk....kk"];

/// The rail in this look.
pub(super) struct Tree {
    pub search: Rect,
    pub all: Rect,
    pub nav: [Rect; 6],
    pub ipods: Vec<Rect>,
    pub cover: Option<Rect>,
    pub rescan: Rect,
    pub folder: Rect,
}

/// A name without its "&", and the how manyth letter came after that.
fn letter(name: &str) -> (String, Option<usize>) {
    (name.replacen('&', "", 1), name.chars().position(|c| c == '&'))
}

/// "THIS IPOD" as it was written then: "This iPod".
pub(super) fn quiet(text: &str) -> String {
    if text.chars().any(|c| c.is_lowercase()) {
        return text.into();
    }
    let mut words = text.to_lowercase().replace("ipod", "iPod");
    if !words.starts_with("iPod") && let Some(first) = words.chars().next() {
        words.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
    }
    words
}

impl Ui {
    /// The big window in this look.
    fn is_old(&self) -> bool {
        self.look.is_classic() && !self.mini
    }

    /// How high the strip is with all that is over it.
    pub fn above(&self) -> f32 {
        let s = |v: f32| (v * self.scale).round();
        if self.is_old() { s(EDGE) + s(TITLE) + s(TOPS) + s(TOOLS) } else { s(STRIP) }
    }

    /// The buttons for the music, under the menus.
    pub(super) fn old_strip(&self) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        Rect::new(s(EDGE), self.above() - s(TOOLS), self.size.0 - 2.0 * s(EDGE), s(TOOLS))
    }

    pub(super) fn title_buttons(&self) -> Vec<(Hit, Rect)> {
        let s = |v: f32| (v * self.scale).round();
        let mut right = self.size.0 - s(EDGE) - s(2.0);
        let all = [(Hit::Close, 2.0), (Hit::Maximize, 0.0), (Hit::Minimize, 2.0), (Hit::Mini, 0.0)].map(|(hit, gap)| {
            right -= s(16.0);
            let r = Rect::new(right, s(EDGE) + s(3.0), s(16.0), s(14.0));
            right -= s(gap);
            (hit, r)
        });
        all.into_iter().rev().collect()
    }

    pub(super) fn status(&self) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        if !self.is_old() {
            return Rect::default();
        }
        Rect::new(s(EDGE), self.size.1 - s(EDGE) - s(STATUS), self.size.0 - 2.0 * s(EDGE), s(STATUS))
    }

    /// The window can be made bigger there.
    pub fn is_grip(&self, p: (f32, f32)) -> bool {
        let r = self.status();
        r.w > 0.0 && p.0 >= r.right() - 16.0 * self.scale && p.1 >= r.y + 4.0 * self.scale
    }

    pub(super) fn tree(&self, rail: Rect) -> Tree {
        let s = |v: f32| (v * self.scale).round();
        let inside = rail.inset(s(4.0), s(5.0));
        let search = Rect::new(inside.x, inside.y, inside.w, s(26.0));
        let half = ((inside.w - s(6.0)) / 2.0).floor();
        let rescan = Rect::new(inside.x, inside.bottom() - s(26.0), half, s(26.0));
        let folder = Rect::new(inside.right() - half, rescan.y, half, s(26.0));
        let (top, low) = (search.bottom() + s(6.0), rescan.y - s(7.0));
        // What the tree leaves is for the cover.
        let lines = 7 + if self.ipods.is_empty() { 0 } else { 1 + self.ipods.len() };
        let size = (low - top - lines as f32 * s(LINE) - s(8.0) - s(6.0)).min(inside.w);
        let cover = (size >= s(90.0)).then(|| Rect::new(inside.x + ((inside.w - size) / 2.0).round(), low - size, size, size));
        let all = Rect::new(inside.x, top, inside.w, cover.map_or(low, |c| c.y - s(6.0)) - top);
        let line = |i: usize| Rect::new(all.x + s(2.0), all.y + s(4.0) + i as f32 * s(LINE), all.w - s(4.0), s(LINE));
        Tree {
            search,
            all,
            nav: [0, 2, 3, 4, 5, 6].map(line),
            ipods: (0..self.ipods.len()).map(|i| line(8 + i)).take_while(|r| r.bottom() <= all.bottom() - s(2.0)).collect(),
            cover,
            rescan,
            folder,
        }
    }

    // ---- edges ----

    /// So wide is one line of an edge.
    fn thick(&self) -> f32 {
        self.scale.floor().max(1.0)
    }

    pub(super) fn raised(&self, c: &mut Canvas, r: Rect) {
        let w = self.thick();
        c.ring(r, w, WHITE, DARK);
        c.ring(r.inset(w, w), w, HALF, SHADOW);
    }

    pub(super) fn sunken(&self, c: &mut Canvas, r: Rect) {
        let w = self.thick();
        c.ring(r, w, SHADOW, WHITE);
        c.ring(r.inset(w, w), w, DARK, HALF);
    }

    /// Only one line of it.
    fn thin(&self, c: &mut Canvas, r: Rect, up: bool) {
        let (light, dark) = if up { (WHITE, SHADOW) } else { (SHADOW, WHITE) };
        c.ring(r, self.thick(), light, dark);
    }

    /// A line across that is cut into the ground.
    pub(super) fn rule(&self, c: &mut Canvas, x: f32, y: f32, wide: f32) {
        let w = self.thick();
        c.fill(Rect::new(x.round(), y.round(), wide.round(), w), SHADOW);
        c.fill(Rect::new(x.round(), y.round() + w, wide.round(), w), WHITE);
    }

    /// A field that something can be written into, or that shows something.
    pub(super) fn hollow(&self, c: &mut Canvas, r: Rect) {
        c.round(r, 0.0, WHITE);
        self.sunken(c, r);
    }

    /// What belongs together, with its name in the line around it.
    pub(super) fn group(&self, c: &mut Canvas, r: Rect, name: &str) {
        let (s, w, font) = (self.scale, self.thick(), self.font(12.0, Weight::Regular));
        let r = Rect::new(r.x, r.y + (7.0 * s).round(), r.w, r.h - (7.0 * s).round());
        c.ring(Rect::new(r.x + w, r.y + w, r.w - w, r.h - w), w, WHITE, WHITE);
        c.ring(Rect::new(r.x, r.y, r.w - w, r.h - w), w, SHADOW, SHADOW);
        let name = quiet(name);
        let wide = c.text.width(font, &name) as f32;
        let at = Rect::new(r.x + (8.0 * s).round(), r.y - (7.0 * s).round(), wide + (6.0 * s).round(), (15.0 * s).round());
        c.round(at, 0.0, self.look.card);
        c.text(font, &name, Rect::new(at.x + (3.0 * s).round(), at.y, wide + 2.0, at.h), self.look.text, Align::Left);
    }

    /// The ground of a button. What is on it belongs into the rectangle that comes back: it moves with the button.
    pub(super) fn plate_of(&self, c: &mut Canvas, r: Rect, down: bool, on: bool, first: bool) -> Rect {
        let w = self.thick();
        let mut r = r;
        if first {
            c.ring(r, w, DARK, DARK);
            r = r.inset(w, w);
        }
        if on && !down { c.checkered(r, WHITE, self.look.card) } else { c.round(r, 0.0, self.look.card) }
        if down || on {
            self.sunken(c, r);
            return Rect::new(r.x + w, r.y + w, r.w, r.h);
        }
        self.raised(c, r);
        r
    }

    /// Words on it. If it does nothing now they are only pressed into it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn label(&self, c: &mut Canvas, font: Font, text: &str, r: Rect, color: Color, align: Align, off: bool) -> f32 {
        if !off {
            return c.text(font, text, r, color, align);
        }
        let w = self.thick();
        c.text(font, text, Rect::new(r.x + w, r.y + w, r.w, r.h), WHITE, align);
        c.text(font, text, r, SHADOW, align)
    }

    /// A button that is only a picture.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn old_tool(&self, c: &mut Canvas, r: Rect, icon: Icon, size: f32, hit: Hit, on: bool, off: bool) {
        let at = self.plate_of(c, r, self.pressed == hit && !off, on, false);
        if off {
            let w = self.thick();
            c.sign(icon, Rect::new(at.x + w, at.y + w, at.w, at.h), size * self.scale, WHITE);
            c.sign(icon, at, size * self.scale, SHADOW);
        } else {
            c.icon(icon, at, size * self.scale, self.look.text);
        }
    }

    /// Something like a card in a box: the chosen one is a little higher, and open towards what is under the line at `low`.
    pub(super) fn old_tab(&self, c: &mut Canvas, r: Rect, low: f32, on: bool) {
        let (w, more) = (self.thick(), if on { (2.0 * self.scale).round() } else { 0.0 });
        let top = r.y + (2.0 * self.scale).round() - more;
        let r = Rect::new(r.x - more, top, r.w + 2.0 * more, low - top);
        c.fill(Rect::new(r.x, r.y + w, r.w, r.h - w + if on { w } else { 0.0 }), self.look.card);
        c.fill(Rect::new(r.x, r.y + 2.0 * w, w, r.h - 2.0 * w), WHITE);
        c.fill(Rect::new(r.x + w, r.y + w, w, w), WHITE);
        c.fill(Rect::new(r.x + 2.0 * w, r.y, r.w - 4.0 * w, w), WHITE);
        c.fill(Rect::new(r.right() - 2.0 * w, r.y + 2.0 * w, w, r.h - 2.0 * w), SHADOW);
        c.fill(Rect::new(r.right() - 2.0 * w, r.y + w, w, w), DARK);
        c.fill(Rect::new(r.right() - w, r.y + 2.0 * w, w, r.h - 2.0 * w), DARK);
    }

    /// A box with a tick, or without one.
    pub(super) fn tick_box(&self, c: &mut Canvas, r: Rect, on: bool) {
        let side = (13.0 * self.scale).round();
        let r = Rect::new((r.x + (r.w - side) / 2.0).round(), (r.y + (r.h - side) / 2.0).round(), side, side);
        self.hollow(c, r);
        if on {
            c.small(&TICK, r, self.thick(), None);
        }
    }

    /// A round cake seen from the side, cut into parts: each to where it goes, from 0 to 1.
    pub(super) fn cake(&self, c: &mut Canvas, (x, y): (f32, f32), wide: f32, parts: &[(f32, Color)]) {
        let (x, y) = (x.round(), y.round());
        let (rx, ry, deep) = (wide.round(), (wide * 0.42).round(), (13.0 * self.scale).round());
        let is_in = |px: f32, py: f32| (px / rx).powi(2) + (py / ry).powi(2) <= 1.0;
        let color = |px: f32, py: f32| {
            let at = (px / rx).atan2(-py / ry) / std::f32::consts::TAU;
            let at = if at < 0.0 { at + 1.0 } else { at };
            parts.iter().find(|p| at <= p.0).or(parts.last()).map_or(WHITE, |p| p.1)
        };
        for column in -(rx as i32)..=rx as i32 {
            let px = column as f32;
            let half = (ry * (1.0 - (px / rx).powi(2)).max(0.0).sqrt()).floor();
            let put = |c: &mut Canvas, py: f32, color: Color| c.fill(Rect::new(x + px, y + py, 1.0, 1.0), color);
            let side = mix(color(px, half), DARK, 0.5);
            for row in -(half as i32)..=half as i32 {
                let py = row as f32;
                let rim = [(px - 1.0, py), (px + 1.0, py), (px, py - 1.0), (px, py + 1.0)].iter().any(|(a, b)| !is_in(*a, *b));
                put(c, py, if rim { DARK } else { color(px, py) });
            }
            for down in 1..=deep as i32 {
                let is_rim = down == deep as i32 || column.abs() == rx as i32;
                put(c, half + down as f32, if is_rim { DARK } else { side });
            }
        }
    }

    /// How much of something there is: blocks in a trough.
    pub(super) fn blocks(&self, c: &mut Canvas, r: Rect, part: f32) {
        let (s, w) = (self.scale, self.thick());
        let high = r.h.max((12.0 * s).round());
        let r = Rect::new(r.x.round(), (r.y + (r.h - high) / 2.0).round(), r.w.round(), high);
        self.thin(c, r, false);
        let inner = r.inset(2.0 * w, 2.0 * w);
        let (wide, gap) = ((inner.h * 2.0 / 3.0).round().max(4.0), (2.0 * s).round());
        let end = inner.x + inner.w * part.clamp(0.0, 1.0);
        let mut x = inner.x;
        while x < end - 0.5 && part > 0.0 {
            c.fill(Rect::new(x, inner.y, wide.min(inner.right() - x), inner.h), self.look.accent);
            x += wide + gap;
        }
    }

    /// What a slider runs in, and its handle if there is one.
    pub(super) fn old_slider(&self, c: &mut Canvas, r: Rect, part: f32, has_handle: bool) {
        let s = self.scale;
        let h = (6.0 * s).round();
        let line = Rect::new(r.x.round(), (r.y + (r.h - h) / 2.0).round(), r.w.round(), h);
        self.hollow(c, line);
        let inner = line.inset(2.0 * self.thick(), 2.0 * self.thick());
        c.fill(Rect::new(inner.x, inner.y, (inner.w * part).round(), inner.h), self.look.accent);
        if has_handle {
            let (wide, high) = ((11.0 * s).round(), (r.h - 2.0 * s).min(16.0 * s).round());
            let at = Rect::new((r.x + (r.w - wide) * part).round(), (line.y + (h - high) / 2.0).round(), wide, high);
            self.plate_of(c, at, false, false, false);
        }
    }

    /// The same upright, as the bands of the equalizer have it.
    pub(super) fn old_upright(&self, c: &mut Canvas, x: f32, (top, bottom): (f32, f32), y: f32) {
        let s = self.scale;
        self.sunken(c, Rect::new(x - (2.0 * s).round(), top, (4.0 * s).round().max(4.0), bottom - top));
        let (wide, high) = ((21.0 * s).round(), (11.0 * s).round());
        self.plate_of(c, Rect::new(x - (10.0 * s).round(), (y - high / 2.0).round(), wide, high), false, false, false);
    }

    /// Beside a list: two arrows, and between them what is moved. It is there even if all fits.
    pub(super) fn paint_scrollbar(&self, c: &mut Canvas, list: Rect) {
        let wide = (BAR * self.scale).round();
        let all = Rect::new(list.right(), list.y, wide, list.h);
        c.checkered(all, WHITE, self.look.card);
        for (y, arrow, is_down) in [(all.y, &UP, self.pressed == Hit::Scrollbar && self.mouse.1 < all.y + wide), (all.bottom() - wide, &DOWN, self.pressed == Hit::Scrollbar && self.mouse.1 >= all.bottom() - wide)] {
            let at = self.plate_of(c, Rect::new(all.x, y, wide, wide), is_down, false, false);
            c.small(arrow, at, self.thick(), None);
        }
        if let Some(handle) = self.handle(list) {
            self.plate_of(c, handle, false, false, false);
        }
    }

    /// Where the handle of the list's scrollbar can be.
    pub(super) fn track(&self, list: Rect) -> Rect {
        if self.look.is_classic() { list.inset(0.0, (BAR * self.scale).round()) } else { list }
    }

    /// Of a picture: it lies a little deeper than what is around it.
    pub(super) fn deeper(&self, c: &mut Canvas, r: Rect) {
        if self.look.is_classic() {
            self.sunken(c, r);
        }
    }

    /// What stands for a missing cover.
    pub(super) fn no_cover(&self, c: &mut Canvas, r: Rect) {
        c.round(r, 0.0, self.look.card);
        let size = r.w / self.scale;
        let times = (size / 44.0).floor().max(((size - 8.0) / 16.0).floor().min(2.0)).max(1.0);
        c.small(Small::Album.rows(), r, (times * self.scale).round().max(1.0), None);
    }

    /// The title of something that asks: a bar at its top. False in the other looks, which have words there.
    pub(super) fn titled(&self, c: &mut Canvas, all: Rect, title: &str, close: Option<Hit>) -> bool {
        if !self.look.is_classic() {
            return false;
        }
        let s = |v: f32| (v * self.scale).round();
        let bar = Rect::new(all.x + s(EDGE), all.y + s(EDGE), all.w - 2.0 * s(EDGE), s(TITLE));
        c.fill(bar, self.look.accent);
        c.text(self.font(13.0, Weight::Semibold), title, Rect::new(bar.x + s(5.0), bar.y, bar.w - s(30.0), bar.h), WHITE, Align::Left);
        if let Some(hit) = close {
            let at = self.plate_of(c, self.close_box(all), self.pressed == hit, false, false);
            c.small(&CLOSE, at, self.thick(), None);
        }
        true
    }

    /// The cross in that bar.
    pub(super) fn close_box(&self, all: Rect) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        if !self.look.is_classic() {
            return Rect::default();
        }
        Rect::new(all.right() - s(EDGE) - s(2.0) - s(16.0), all.y + s(EDGE) + s(3.0), s(16.0), s(14.0))
    }

    // ---- the window ----

    /// The edge around it, the title, the menus and the buttons.
    pub(super) fn paint_old_strip(&mut self, c: &mut Canvas) {
        let (l, s) = (self.strip(), self.scale);
        c.shape = self.look.shape();
        let clip = std::mem::replace(&mut c.clip, Rect::new(0.0, 0.0, self.size.0, self.above()));
        c.fill(c.clip, self.look.card);
        self.raised(c, Rect::new(0.0, 0.0, self.size.0, self.size.1));
        c.clip = clip;
        if !self.mini {
            self.paint_title(c, &l);
            self.paint_tops(c);
            self.thin(c, l.all, true);
        }
        let empty = self.now.track.is_none();
        for (hit, r) in l.buttons {
            let (icon, size, on, off) = match hit {
                Hit::Shuffle => (Icon::Shuffle, 15.0, self.now.shuffle, false),
                Hit::Previous => (Icon::Previous, 14.0, false, empty),
                Hit::Play => (if self.now.playing { Icon::Pause } else { Icon::Play }, 16.0, false, false),
                Hit::Next => (Icon::Next, 14.0, false, empty),
                _ => (if self.now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, 15.0, self.now.repeat != Repeat::Off, false),
            };
            self.old_tool(c, r, icon, size, hit, on, off);
        }
        self.paint_deck(c, &l);
        for (hit, r) in &l.tools {
            let icon = match hit {
                Hit::Lyrics => Icon::Lyrics,
                Hit::Flows => Icon::Flow,
                Hit::Queue => Icon::Queue,
                Hit::AddPlaying => Icon::AddTo,
                Hit::Wand => Icon::Wand,
                Hit::Sound => Icon::Sound,
                Hit::Mute => if self.now.muted || self.now.volume == 0.0 { Icon::Muted } else { Icon::Speaker },
                _ => Icon::Gear,
            };
            // The loudspeaker is no button there, only a picture beside its line.
            if *hit == Hit::Mute {
                c.icon(icon, *r, 16.0 * s, self.look.text);
                continue;
            }
            let (open, on) = self.tool_is(*hit);
            self.old_tool(c, *r, icon, 16.0, *hit, open || on && *hit != Hit::Queue, false);
        }
        if let Some(r) = l.stars {
            self.paint_rated(c, r);
        }
        if let Some(r) = l.volume {
            self.old_slider(c, r, if self.now.muted { 0.0 } else { self.now.volume }, true);
        }
        if self.mini {
            for (hit, r) in &l.window {
                let at = self.plate_of(c, *r, self.pressed == *hit, false, false);
                c.small(&CLOSE, at, s.round().max(1.0), None);
            }
        }
    }

    fn paint_title(&mut self, c: &mut Canvas, l: &Strip) {
        let s = |v: f32| (v * self.scale).round();
        let bar = Rect::new(s(EDGE), s(EDGE), self.size.0 - 2.0 * s(EDGE), s(TITLE));
        c.fill(bar, self.look.accent);
        if self.logo_picture.is_none() {
            self.logo_picture = picture(&self.logo, s(16.0) as u32, Shape::Square, 0.0);
        }
        if let Some(logo) = &self.logo_picture {
            c.image(logo, l.logo.x, l.logo.y, 1.0);
        }
        c.text(self.font(13.0, Weight::Semibold), "Mixtape", Rect::new(l.logo.right() + s(5.0), bar.y, s(200.0), bar.h), WHITE, Align::Left);
        for (hit, r) in &l.window {
            let at = self.plate_of(c, *r, self.pressed == *hit, false, false);
            let sign: &[&str] = match hit {
                Hit::Mini => &SMALLER,
                Hit::Minimize => &MINIMIZE,
                Hit::Maximize if self.maximized => &RESTORE,
                Hit::Maximize => &MAXIMIZE,
                _ => &CLOSE,
            };
            c.small(sign, at, self.thick(), None);
        }
    }

    /// The names of the menus.
    fn paint_tops(&mut self, c: &mut Canvas) {
        let s = |v: f32| (v * self.scale).round();
        let font = self.font(13.0, Weight::Regular);
        let open = self.menu.as_ref().and_then(|m| m.top);
        let mut x = s(EDGE) + s(3.0);
        for (i, name) in NAMES.iter().enumerate() {
            let (name, at) = letter(t(name));
            let wide = c.text.width(font, &name) as f32;
            let r = Rect::new(x, s(EDGE) + s(TITLE), wide + s(16.0), s(TOPS));
            let is = open == Some(i as u8);
            if is {
                c.fill(r.inset(0.0, self.thick()), self.look.accent);
            }
            let color = if is { WHITE } else { self.look.text };
            c.text(font, &name, Rect::new(r.x + s(8.0), r.y, wide + 2.0, r.h), color, Align::Left);
            if let Some(at) = at {
                let before: String = name.chars().take(at).collect();
                let one: String = name.chars().skip(at).take(1).collect();
                let from = if before.is_empty() { 0.0 } else { c.text.width(font, &before) as f32 };
                let wide = c.text.width(font, &one) as f32 - 1.0;
                c.fill(Rect::new(r.x + s(8.0) + from, r.y + s(16.0), wide, self.thick()), color);
            }
            self.tops[i] = r;
            x += r.w;
        }
    }

    pub(super) fn top_at(&self, p: (f32, f32)) -> Option<u8> {
        if !self.is_old() || self.is_asking() {
            return None;
        }
        self.tops.iter().position(|r| r.has(p)).map(|i| i as u8)
    }

    /// The menu with this letter.
    pub fn open_by_letter(&mut self, c: &str) -> bool {
        if !self.is_old() || self.is_asking() {
            return false;
        }
        let is = |name: &'static str| {
            let (name, at) = letter(t(name));
            at.and_then(|at| name.chars().nth(at)).is_some_and(|l| l.to_lowercase().eq(c.chars().flat_map(char::to_lowercase)))
        };
        let which = NAMES.iter().position(|n| is(n));
        if let Some(i) = which {
            self.open_top(i as u8);
            self.first_item();
        }
        which.is_some()
    }

    pub(super) fn open_top(&mut self, i: u8) {
        let r = self.tops[i as usize];
        let mut m = Menu::at((r.x, r.bottom()));
        m.top = Some(i);
        m.wide = 210.0;
        let shows = !self.hides_page();
        let (songs, any) = (self.can_be_several() && shows, self.rows.len() > 0 && shows);
        match i {
            0 => {
                m.add(Pick::AddFolder, t("Add a folder…"), true);
                m.add(Pick::Click(Hit::Rescan), t("Read again"), true);
                m.add(Pick::Click(Hit::NewList), t("New playlist…"), self.view == View::Playlists && shows);
                m.group(|m| m.add(Pick::Click(Hit::Settings), t("Settings…"), true));
                m.group(|m| m.add(Pick::Exit, t("Exit"), true));
            }
            1 => {
                m.add(Pick::Press(Key::All), t("Select all").to_string() + "\tCtrl+A", songs && any);
                m.add(Pick::Press(Key::Edit), t("Edit…").to_string() + "\tF2", any && self.can_edit());
                m.add(Pick::Press(Key::Delete), t("Delete…").to_string() + "\tDel", any && self.can_delete());
                m.group(|m| m.add(Pick::Press(Key::Find), t("Search").to_string() + "\tCtrl+F", true));
            }
            2 => {
                for (i, name) in ["Home", "All songs", "Albums", "Artists", "Playlists", "Listening"].into_iter().enumerate() {
                    m.choice(Pick::Click(Hit::Nav(i as u8)), t(name), shows && self.chosen_nav() == Hit::Nav(i as u8));
                }
                m.group(|m| {
                    m.choice(Pick::Click(Hit::Flows), "Cover Flow", self.has_flow());
                    m.choice(Pick::Click(Hit::Lyrics), t("Lyrics"), self.has_stage());
                    m.choice(Pick::Click(Hit::Queue), t("Up next"), self.has_side());
                });
                m.group(|m| {
                    m.add(Pick::Click(Hit::Look), if self.cards { t("As a list") } else { t("As covers") }, self.can_be_grid() && shows);
                    m.add(Pick::Click(Hit::Mini), t("Mini player"), true);
                });
            }
            3 => {
                let is = self.now.track.is_some();
                m.add(Pick::Click(Hit::Play), (if self.now.playing { t("Pause") } else { t("Play") }).to_string() + "\t" + t("Space"), true);
                m.add(Pick::Click(Hit::Previous), t("Previous song").to_string(), is);
                m.add(Pick::Click(Hit::Next), t("Next song").to_string(), is);
                m.group(|m| {
                    m.choice(Pick::Click(Hit::Shuffle), t("Shuffle"), self.now.shuffle);
                    m.choice(Pick::Click(Hit::Repeat), if self.now.repeat == Repeat::One { t("Repeats this song") } else { t("Repeat") }, self.now.repeat != Repeat::Off);
                });
                m.group(|m| {
                    m.add(Pick::Click(Hit::Sound), t("Equalizer"), true);
                    m.add(Pick::Click(Hit::Wand), t("Crossfade, mono, sleep timer"), true);
                });
            }
            _ => {
                m.add(Pick::Page(prefs::HELP), t("Keys"), true);
                m.group(|m| m.add(Pick::Page(prefs::ABOUT), t("About Mixtape"), true));
            }
        }
        (self.menu, self.flyout, self.typing) = (Some(m), None, false);
    }

    /// The next menu, or the one before.
    pub(super) fn turn_top(&mut self, by: i8) {
        if let Some(i) = self.menu.as_ref().and_then(|m| m.top) {
            self.open_top((i as i8 + by).rem_euclid(NAMES.len() as i8) as u8);
            self.first_item();
        }
    }

    /// What is around the pages: at the bottom three fields, and a corner that can be pulled.
    pub(super) fn paint_status(&self, c: &mut Canvas) {
        if !self.is_old() {
            return;
        }
        let (s, w, font, all) = (self.scale, self.thick(), self.font(13.0, Weight::Regular), self.status());
        let state = if self.now.playing { t("Playing") } else if self.now.track.is_some() { t("Paused") } else { t("Stopped") };
        let ipod = self.ipods.first().map(|(i, _)| i.space.map_or(i.name.clone(), |(free, _)| say!("{}, {} free", i.name, bytes(free))));
        let mut wide = |text: &str, least: f32, most: f32| (c.text.width(font, text) as f32 + 14.0 * s).clamp(least * s, most * s).round();
        let mut fields = vec![(state.to_string(), wide(state, 70.0, 120.0))];
        fields.extend(ipod.map(|i| (i.clone(), wide(&i, 90.0, 240.0))));
        let mut right = all.right() - (17.0 * s).round();
        let first = all.right() - (17.0 * s).round() - all.x - fields.iter().map(|f| f.1 + (2.0 * s).round()).sum::<f32>();
        fields.push((self.page_says(), first));
        for (text, wide) in fields {
            right -= wide;
            let r = Rect::new(right, all.y + (3.0 * s).round(), wide, all.h - (4.0 * s).round());
            self.thin(c, r, false);
            c.text(font, &text, r.inset((6.0 * s).round(), 0.0), self.look.text, Align::Left);
            right -= (2.0 * s).round();
        }
        // Three lines across the corner.
        for i in 0..3 {
            for k in 0..(4 * i + 3) {
                let at = |n: i32| Rect::new(all.right() - w * (4 * i + 3 - k + n) as f32, all.bottom() - w * (k + 1) as f32, w, w);
                c.fill(at(0), WHITE);
                c.fill(at(-1).common(&all), SHADOW);
            }
        }
    }

    /// The pages as a tree: folders, and lines of dots to what is in them.
    pub(super) fn paint_tree(&self, c: &mut Canvas, l: &Places) {
        let (s, w) = (|v: f32| (v * self.scale).round(), self.thick());
        let font = self.font(13.0, Weight::Regular);
        let tree = self.tree(l.rail);
        self.hollow(c, tree.all);
        let clip = std::mem::replace(&mut c.clip, tree.all.inset(2.0 * w, 2.0 * w));
        let chosen = self.chosen_nav();
        let [songs, albums, artists] = self.here.counts;
        let row = |c: &mut Canvas, r: Rect, step: f32, icon: Small, name: &str, n: Option<usize>, is: bool| {
            let x = r.x + s(4.0) + s(step * STEP);
            c.small(icon.rows(), Rect::new(x, r.y, s(16.0), r.h), w, None);
            let count = n.map_or(0.0, |n| c.text(font, &n.to_string(), Rect::new(r.right() - s(50.0), r.y, s(44.0), r.h), self.look.faint, Align::Right) + s(10.0));
            let at = Rect::new(x + s(20.0), r.y, r.right() - s(4.0) - count - x - s(20.0), r.h);
            let wide = (c.text.width(font, name) as f32).min(at.w);
            if is {
                c.fill(Rect::new(at.x - s(2.0), r.y + s(2.0), wide + s(4.0), r.h - s(4.0)), self.look.accent);
            }
            c.text(font, name, at, if is { WHITE } else { self.look.text }, Align::Left);
        };
        // The line down to the last one, and from it to each.
        let branch = |c: &mut Canvas, folder: Rect, all: &[Rect]| {
            let x = folder.x + s(4.0) + s(8.0);
            let Some(last) = all.last() else { return };
            let middle = |r: &Rect| (r.y + r.h / 2.0).round();
            let mut y = folder.bottom() - s(1.0);
            while y < middle(last) {
                c.fill(Rect::new(x, y, w, w), SHADOW);
                y += 2.0 * w;
            }
            for r in all {
                (0..5).for_each(|i| c.fill(Rect::new(x + i as f32 * 2.0 * w, middle(r), w, w), SHADOW));
            }
        };
        let folder = |r: &Rect| Rect::new(r.x, r.y - r.h, r.w, r.h);
        row(c, tree.nav[0], 0.0, Small::Home, t("Home"), None, chosen == Hit::Nav(0));
        let library = folder(&tree.nav[1]);
        row(c, library, 0.0, Small::Folder, &quiet(t("LIBRARY")), None, false);
        branch(c, library, &tree.nav[1..]);
        let all = [(Small::Songs, "All songs", Some(songs)), (Small::Album, "Albums", Some(albums)), (Small::Artist, "Artists", Some(artists)), (Small::List, "Playlists", Some(self.lists.len())), (Small::Chart, "Listening", None)];
        for (i, (icon, name, n)) in all.into_iter().enumerate() {
            row(c, tree.nav[i + 1], 1.0, icon, t(name), n, chosen == Hit::Nav(i as u8 + 1));
        }
        if let Some(first) = tree.ipods.first() {
            row(c, folder(first), 0.0, Small::Folder, &quiet(if self.ipods.len() == 1 { t("IPOD") } else { t("IPODS") }), None, false);
            branch(c, folder(first), &tree.ipods);
        }
        for (i, ((d, _), r)) in self.ipods.iter().zip(&tree.ipods).enumerate() {
            row(c, *r, 1.0, Small::Ipod, &d.name, Some(if d.songs.is_empty() { d.files.len() } else { d.songs.len() }), chosen == Hit::Ipod(i as u8));
        }
        c.clip = clip;
    }

    /// The captions of a list are buttons, side by side: which one is where.
    pub(super) fn heads(&self, l: &Places) -> Vec<(usize, Rect)> {
        let (s, mut last) = (self.scale, l.captions.x);
        let mut order: Vec<usize> = (0..l.columns.len()).filter(|i| l.columns[*i].w > 0.0).collect();
        order.sort_by(|a, b| l.columns[*a].x.total_cmp(&l.columns[*b].x));
        order.into_iter().map(|i| {
            // The first one also stands over the pictures.
            let end = if l.columns[i].right() < l.captions.right() - s { l.columns[i].right() - 7.0 * s } else { l.columns[i].right() };
            let r = Rect::new(last, l.captions.y, end - last, l.captions.h);
            last = r.right();
            (i, r)
        }).collect()
    }

    pub(super) fn paint_heads(&self, c: &mut Canvas, l: &Places, captions: &[&str]) {
        let (s, font) = (self.scale, self.font(12.0, Weight::Regular));
        let mut last = l.captions.x;
        for (i, r) in self.heads(l) {
            last = r.right();
            let at = self.plate_of(c, r, self.pressed == Hit::Column(i as u8), false, false);
            let words = Rect::new(l.columns[i].x + at.x - r.x, at.y, l.columns[i].w - if i == 3 { 10.0 } else { 14.0 } * s, at.h);
            let wide = c.text(font, &quiet(captions[i]), words, self.look.text, if i == 3 || i == 5 { Align::Right } else { Align::Left });
            if self.is_sorted() && self.sort.0 as usize == i {
                let sign: &[&str] = if self.sort.1 { &DOWN } else { &UP };
                let beside = if i == 3 || i == 5 { words.right() - wide - 12.0 * s } else { words.x + wide + 6.0 * s };
                c.small(sign, Rect::new(beside, at.y, 7.0 * s, at.h), self.thick(), Some(SHADOW));
            }
        }
        self.plate_of(c, Rect::new(last, l.captions.y, l.captions.right() + (BAR * s).round() - last, l.captions.h), false, false, false);
    }

    // ---- the clock ----

    pub(super) fn clock_box(&self, deck: Rect) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        Rect::new(deck.right() - s(60.0), deck.y + s(5.0), s(54.0), s(34.0))
    }

    /// How far the song is, and under it how long it is or how much is left.
    pub(super) fn paint_clock(&self, c: &mut Canvas, r: Rect, at: f64) {
        let s = self.scale;
        c.fill(r, DARK);
        self.sunken(c, r);
        let color = if self.hover == Hit::Time { rgb(255, 255, 0) } else if self.now.playing { rgb(0, 255, 0) } else { rgb(0, 176, 0) };
        let (big, small) = (Rect::new(r.x, r.y + 4.0 * s, r.w, 14.0 * s), Rect::new(r.x, r.y + 21.0 * s, r.w, 9.0 * s));
        if self.now.track.is_none() {
            return figures(c, "--:--", Rect::new(r.x, r.y + 10.0 * s, r.w, 14.0 * s), 8.0 * s, 2.0 * s, color);
        }
        let long = |seconds: f64| format!("{:0>5}", clock(seconds));
        figures(c, &long(at), big, 8.0 * s, 2.0 * s, color);
        let end = if self.left { format!("-{}", long((self.now.seconds - at).max(0.0))) } else { long(self.now.seconds) };
        figures(c, &end, small, 5.0 * s, s, color);
    }
}

/// Numbers of seven bars each, in the middle of `r`: so wide, with bars so thick. If they are too long they get narrower.
fn figures(c: &mut Canvas, text: &str, r: Rect, wide: f32, thick: f32, color: Color) {
    /// Which bars are lit: at the top, upper left and right, in the middle, lower left and right, and at the bottom.
    const LIT: [u8; 10] = [0b1110111, 0b0100100, 0b1011101, 0b1101101, 0b0101110, 0b1101011, 0b1111011, 0b0100101, 0b1111111, 0b1101111];
    let (thick, high) = (thick.round().max(1.0), r.h.round());
    let gap = (1.6 * thick).round().max(2.0);
    let long = |wide: f32| text.chars().map(|c| if c == ':' { thick } else { wide } + gap).sum::<f32>() - gap;
    let mut wide = wide.round();
    while long(wide) > r.w - 6.0 * thick.min(2.0) && wide > 3.0 * thick {
        wide -= 1.0;
    }
    let (mut x, y) = ((r.x + (r.w - long(wide)) / 2.0).round(), r.y.round());
    let half = ((high - thick) / 2.0).round();
    for letter in text.chars() {
        if letter == ':' {
            c.fill(Rect::new(x, y + (high * 0.28).round(), thick, thick), color);
            c.fill(Rect::new(x, y + (high * 0.68).round(), thick, thick), color);
            x += thick + gap;
            continue;
        }
        let lit = letter.to_digit(10).map_or(0b0001000, |n| LIT[n as usize]);
        let side = x + wide - thick;
        let bars = [
            Rect::new(x, y, wide, thick),
            Rect::new(x, y, thick, half + thick),
            Rect::new(side, y, thick, half + thick),
            Rect::new(x, y + half, wide, thick),
            Rect::new(x, y + half, thick, high - half),
            Rect::new(side, y + half, thick, high - half),
            Rect::new(x, y + high - thick, wide, thick),
        ];
        bars.into_iter().enumerate().filter(|(i, _)| lit >> i & 1 == 1).for_each(|(_, r)| c.fill(r, color));
        x += wide + gap;
    }
}

#[cfg(test)]
mod tests;
