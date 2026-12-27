//! What all pages are made of: panels, captions, buttons and bars, in each of the looks.

use super::*;

use crate::text::Face;

/// How long a caption writes itself, and when its letters begin and end, as parts of that.
const WIPED: f32 = 0.35;
const LETTERS: (f32, f32) = (0.25, 0.95);

impl Ui {
    /// Under a panel with round corners: a few soft edges.
    pub(super) fn paint_shadow(&self, c: &mut Canvas, r: Rect, radius: f32) {
        if self.look.style != Style::Modern {
            return;
        }
        for i in 1..=6 {
            let out = 2.0 * i as f32 * self.scale;
            c.round(r.inset(-out, -out), radius * self.scale + out, rgb(0, 0, 0).alpha(0.07));
        }
    }

    /// Over all that is on a big panel: its edge.
    pub(super) fn frame(&self, c: &mut Canvas, r: Rect, radius: f32) {
        if self.look.is_cyber() {
            let s = self.scale;
            c.outline(r, radius * s, self.look.border);
            c.cuts(r, radius * s, 2.0 * s, self.look.tag);
        }
    }

    /// Something that lies over the page.
    pub(super) fn floating(&self, c: &mut Canvas, r: Rect, radius: f32, color: Color, line: Color) {
        if self.look.is_classic() {
            c.round(r, 0.0, color);
            return self.raised(c, r);
        }
        c.round(r, radius * self.scale, color);
        if self.look.is_cyber() {
            return self.frame(c, r, radius);
        }
        c.outline(r, radius * self.scale, line);
    }

    /// While something is asked, what is under it gets darker. Not in the old look.
    pub(super) fn dim(&self, c: &mut Canvas, k: f32) {
        if !self.look.is_classic() {
            c.fill(c.whole(), self.look.veil.alpha(k));
        }
    }

    /// A few things on a page that belong together.
    pub(super) fn board(&self, c: &mut Canvas, r: Rect, name: &str) {
        if self.look.is_classic() {
            return self.group(c, r, name);
        }
        let s = self.scale;
        c.round(r, 10.0 * s, self.look.panel);
        if !name.is_empty() {
            self.caption(c, name, Rect::new(r.x + 16.0 * s, r.y + 10.0 * s, r.w - 32.0 * s, 24.0 * s));
        }
    }

    /// The name over a few things.
    pub(super) fn caption(&self, c: &mut Canvas, text: &str, r: Rect) {
        if self.look.is_classic() {
            let wide = c.text(self.font(12.0, Weight::Regular), &old::quiet(text), r, self.look.text, Align::Left);
            let from = r.x + wide + 8.0 * self.scale;
            return self.rule(c, from, r.y + r.h / 2.0, (r.right() - from).max(0.0));
        }
        if !self.look.is_cyber() {
            c.text(self.font(12.0, Weight::Regular), text, r, self.look.faint, Align::Left);
            return;
        }
        let s = self.scale;
        let font = Font((10.0 * s).round() as i32, Weight::Semibold, Face::Mono);
        let (high, pad) = ((17.0 * s).round(), (6.0 * s).round());
        let wide = (c.text.width(font, text) as f32 + 2.0 * pad).min(r.w - pad).round();
        let (x, y) = (r.x.round(), (r.y + (r.h - high) / 2.0).round());
        let k = self.motion.at(Thing::Tags, 1.0);
        let there = wide * soft((k / WIPED).min(1.0));
        c.shape_of(&[(x, y), (x + there + pad, y), (x + there, y + high), (x, y + high)], self.look.tag);
        let written = ((k - LETTERS.0) / (LETTERS.1 - LETTERS.0)).clamp(0.0, 1.0);
        let inner = Rect::new(x + pad, y, wide - pad, high);
        if written >= 1.0 {
            c.text(font, text, inner, self.look.on_accent, Align::Left);
        } else if written > 0.0 {
            let n = (text.chars().count() as f32 * written).ceil() as usize;
            let part: String = text.chars().take(n).collect();
            let done = c.text(font, &part, inner, self.look.on_accent, Align::Left);
            c.fill(Rect::new(inner.x + done, y + 4.0 * s, 5.0 * s, high - 8.0 * s), self.look.on_accent);
        }
    }

    /// Something is written there, and `on` says that what is typed goes there.
    pub(super) fn ink_field(&self, c: &mut Canvas, r: Rect, on: bool) {
        if self.look.is_classic() {
            return self.hollow(c, r);
        }
        c.round(r, 7.0 * self.scale, self.look.card);
        c.outline(r, 7.0 * self.scale, if on { self.look.accent } else { self.look.frame });
    }

    /// How much of something there is: in one piece, or in several that lean.
    pub(super) fn amount(&self, c: &mut Canvas, r: Rect, part: f32, back: Color, color: Color) {
        if self.look.is_classic() {
            return self.blocks(c, r, part);
        }
        if !self.look.is_cyber() {
            c.round(r, r.h / 2.0, back);
            if part > 0.0 {
                c.round(Rect::new(r.x, r.y, (r.w * part).max(r.h), r.h), r.h / 2.0, color);
            }
            return;
        }
        let gap = (r.h / 2.0).round().max(2.0);
        let lean = (0.45 * r.h).min(4.0 * self.scale);
        let n = ((r.w + gap) / (2.6 * r.h + gap)).round().max(3.0);
        let wide = (r.w - lean - (n - 1.0) * gap) / n;
        let lit = if part <= 0.0 { 0.0 } else { (part * n - 0.02).ceil().clamp(1.0, n) };
        for i in 0..n as usize {
            let x = r.x + i as f32 * (wide + gap);
            c.shape_of(&[(x + lean, r.y), (x + lean + wide, r.y), (x + wide, r.bottom()), (x, r.bottom())], if (i as f32) < lit { color } else { rgb(43, 39, 38) });
        }
    }

    /// What is chosen in a list of pages.
    pub(super) fn chosen_mark(&self, c: &mut Canvas, r: Rect, radius: f32, short: f32) {
        let s = self.scale;
        if self.look.is_classic() {
            return c.fill(r, self.look.accent);
        }
        c.round(r, radius * s, self.look.accent.alpha(0.22));
        c.round(Rect::new(r.x, r.y + short * s, 3.0 * s, r.h - 2.0 * short * s), 1.5 * s, self.look.bright);
    }

    /// A button's ground: what color, the line around it, and what is written on it.
    fn paint_button(&self, c: &mut Canvas, r: Rect, hit: Hit, strong: bool, off: bool) -> Color {
        let (s, warm) = (self.scale, self.warm(hit));
        let (back, line, front) = match (strong, off) {
            (_, true) if self.look.is_cyber() => (self.look.panel, self.look.line, self.look.faint),
            (true, _) if self.look.is_cyber() => (mix(self.look.accent, WHITE, 0.25 * warm), self.look.accent, self.look.on_accent),
            (_, true) => (self.look.panel.alpha(0.4), self.look.line, self.look.faint),
            (true, _) => (self.look.accent.alpha(0.28 + 0.14 * warm), self.look.accent.alpha(0.6), self.look.glow),
            _ if self.look.is_cyber() => (self.look.panel, mix(self.look.frame, self.look.accent, warm), self.look.text),
            _ => (mix(self.look.panel, self.look.border, warm), self.look.frame, self.look.text),
        };
        c.round(r, 7.0 * s, back);
        c.outline(r, 7.0 * s, line);
        if self.look.is_cyber() && !off {
            self.paint_marks(c, r, hit, warm, if strong { self.look.on_accent } else { self.look.accent });
        }
        front
    }

    /// Four small corners come nearer under the mouse, light goes over it, and it flashes under a click.
    fn paint_marks(&self, c: &mut Canvas, r: Rect, hit: Hit, warm: f32, color: Color) {
        let s = self.scale;
        self.marks.borrow_mut().insert(hit);
        if warm > 0.0 && r.h >= 22.0 * s {
            let (long, thick) = ((5.0 * s).round(), (1.5 * s).max(1.0));
            let at = r.inset((8.0 - 5.0 * warm) * s, (8.0 - 5.0 * warm) * s);
            for (x, y, h, v) in [(at.x, at.y, 1.0, 1.0), (at.right(), at.y, -1.0, 1.0), (at.x, at.bottom(), 1.0, -1.0), (at.right(), at.bottom(), -1.0, -1.0)] {
                let part = |w: f32, t: f32| Rect::new(if h > 0.0 { x } else { x - w }, if v > 0.0 { y } else { y - t }, w, t);
                c.fill(part(long, thick), color.alpha(0.8 * warm));
                c.fill(part(thick, long), color.alpha(0.8 * warm));
            }
        }
        let band = self.motion.at(Thing::Band(hit), 1.0);
        if band < 1.0 {
            let (wide, lean) = (r.h * 0.9, r.h * 0.4);
            let x = r.x - wide - lean + (r.w + 2.0 * wide + lean) * band;
            let edge = |x: f32| x.clamp(r.x, r.right());
            c.shape_of(&[(edge(x + lean), r.y), (edge(x + lean + wide), r.y), (edge(x + wide), r.bottom()), (edge(x), r.bottom())], color.alpha(0.25 - 0.15 * band));
        }
        let flash = self.motion.at(Thing::Flash(hit), 1.0);
        if flash < 1.0 {
            c.round(r, 7.0 * s, WHITE.alpha(0.35 * (1.0 - flash)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn button(&self, c: &mut Canvas, r: Rect, icon: Option<Icon>, text: &str, hit: Hit, strong: bool, off: bool) {
        let (s, old) = (self.scale, self.look.is_classic());
        let r = if off || old { r } else { self.pushed(r, hit) };
        let (r, front) = if old { (self.plate_of(c, r, self.pressed == hit && !off, false, strong && !off), self.look.text) } else { (r, self.paint_button(c, r, hit, strong, off)) };
        let font = self.font(13.5, if old { Weight::Regular } else { Weight::Semibold });
        let gap = if icon.is_some() { 20.0 * s } else { 0.0 };
        let wide = c.text.width(font, text) as f32 + gap;
        let x = r.x + ((r.w - wide) / 2.0).max(4.0 * s);
        if let Some(icon) = icon {
            let front = if old && off { self.look.empty } else { front };
            c.sign(icon, Rect::new(x, r.y, 13.0 * s, r.h), 12.0 * s, front);
        }
        self.label(c, font, text, Rect::new(x + gap, r.y, r.right() - x - gap - 2.0 * s, r.h), front, Align::Left, old && off);
    }

    /// A button gets a little smaller under a click.
    pub(super) fn pushed(&self, r: Rect, hit: Hit) -> Rect {
        let by = 1.5 * self.pressed(hit) * self.scale;
        r.inset(by, by)
    }

    pub(super) fn icon_button(&self, c: &mut Canvas, r: Rect, icon: Icon, hit: Hit, off: bool) {
        if self.look.is_classic() {
            return self.old_tool(c, r, icon, 15.0, hit, false, off);
        }
        let r = self.pushed(r, hit);
        self.paint_button(c, r, hit, false, false);
        c.icon(icon, r, 15.0 * self.scale, if off { self.look.faint } else { self.look.text });
    }

    /// A dark plate with a cyan edge, and two corners on it: what stands for a page or a missing cover.
    pub(super) fn paint_plate(&self, c: &mut Canvas, r: Rect, radius: f32, light: f32) {
        c.round(r, radius, mix(self.look.panel, WHITE, 0.4 * light));
        let line = (r.w * 0.016).max(1.0).round();
        for i in 0..line as usize {
            let i = i as f32;
            c.outline(r.inset(i, i), radius - i, self.look.frame);
        }
        if r.w >= 36.0 * self.scale {
            let (long, thick) = ((r.w * 0.16).round(), (r.w * 0.03).max(1.5 * self.scale).round());
            let at = r.inset((r.w * 0.08).round(), (r.w * 0.08).round());
            c.fill(Rect::new(at.right() - long, at.y, long, thick), self.look.accent);
            c.fill(Rect::new(at.right() - thick, at.y, thick, long), self.look.accent);
            c.fill(Rect::new(at.x, at.bottom() - thick, long, thick), self.look.accent);
            c.fill(Rect::new(at.x, at.bottom() - long, thick, long), self.look.accent);
        }
    }

    /// A line with a trail goes down over what has just come.
    pub(super) fn paint_scan(&self, c: &mut Canvas, thing: Thing, r: Rect) {
        let s = self.scale;
        if !self.look.is_cyber() || !self.motion.moves(thing) || r.w < 40.0 * s || r.h < 40.0 * s {
            return;
        }
        let y = (r.y + r.h * self.motion.at(thing, 1.0)).round();
        let clip = std::mem::replace(&mut c.clip, r);
        let trail = (24.0 * s).round();
        for i in 0..trail as usize {
            c.fill(Rect::new(r.x, y - trail + i as f32, r.w, 1.0), self.look.accent.alpha(0.27 * i as f32 / trail));
        }
        c.fill(Rect::new(r.x, y, r.w, (2.0 * s).round()), self.look.accent.alpha(0.92));
        c.clip = clip;
    }

    /// When the window opens: four corners fly from its middle to where they belong.
    pub(super) fn paint_start(&self, c: &mut Canvas, r: Rect) {
        if !self.look.is_cyber() || !self.motion.moves(Thing::Start) {
            return;
        }
        let (s, k) = (self.scale, self.motion.at(Thing::Start, 1.0));
        let (out, shows) = (soft((k / 0.35).min(1.0)), 1.0 - ((k - 0.6) / 0.4).max(0.0));
        let (w, h) = (r.w * out, r.h * out);
        let at = Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h).inset(6.0 * s * out, 6.0 * s * out);
        let (long, thick, color) = (26.0 * s, 3.0 * s, self.look.tag.alpha(shows));
        for (x, y, h, v) in [(at.x, at.y, 0.0, 0.0), (at.right(), at.y, 1.0, 0.0), (at.x, at.bottom(), 0.0, 1.0), (at.right(), at.bottom(), 1.0, 1.0)] {
            c.fill(Rect::new(x - long * h, y - thick * v, long, thick), color);
            c.fill(Rect::new(x - thick * h, y - long * v, thick, long), color);
        }
    }
}
