//! The small window: the strip alone, over all other windows. What opens under a button makes it higher for as long.

use super::strip::{BUTTONS, LINE, TOOL};
use super::*;

/// Its width at first, and how narrow and how wide it can be made.
pub const WIDE: f32 = 680.0;
pub const WIDTHS: (f32, f32) = (640.0, 980.0);

impl Ui {
    pub fn set_mini(&mut self, mini: bool) {
        self.close_menu();
        (self.mini, self.flyout) = (mini, None);
        (self.hover, self.held, self.pressed, self.seeking) = (Hit::None, Hit::None, Hit::None, None);
        self.motion.rest();
        self.leaving = None;
    }

    /// As high as it has to be now.
    pub fn mini_height(&self) -> f32 {
        let s = |v: f32| (v * self.scale).round();
        s(STRIP) + self.flyout.map_or(0.0, |f| self.panel_size(f).1 + s(14.0))
    }

    pub(super) fn mini_strip(&self) -> Strip {
        let s = |v: f32| (v * self.scale).round();
        let all = Rect::new(0.0, 0.0, self.size.0, s(STRIP));
        let middle = all.h / 2.0;
        let at = |x: f32, w: f32, h: f32| Rect::new(s(x), (middle - s(h) / 2.0).round(), s(w), s(h));
        let mut x = 14.0;
        let mut buttons = BUTTONS.map(|(hit, d, gap)| {
            let r = at(x, d, d);
            x += d + gap;
            (hit, r)
        });
        let wide = all.w / self.scale;
        let mut to = wide - 12.0 - TOOL.0;
        let close = at(to, TOOL.0, TOOL.0);
        to -= 10.0;
        let volume = (wide >= 780.0).then(|| {
            to -= LINE + 10.0;
            at(to + 10.0, LINE, 24.0)
        });
        let mut tools = vec![(Hit::Mute, at(to - 20.0, 20.0, 22.0))];
        to -= 20.0 + 12.0;
        for hit in [Hit::Sound, Hit::Wand, Hit::Queue] {
            to -= TOOL.0;
            tools.push((hit, at(to, TOOL.0, TOOL.0)));
            to -= TOOL.1;
        }
        tools.reverse();
        if self.look.is_classic() {
            buttons[1..4].iter_mut().for_each(|(_, r)| *r = r.inset(s(2.0), s(2.0)));
        }
        let (left, right) = (x + 16.0, to - 8.0);
        let deck = at(left, right - left, 54.0);
        Strip::new(self, all, Rect::default(), false, buttons, deck, tools, volume, vec![(Hit::Close, close)])
    }

    pub(super) fn mini_hit(&self, p: (f32, f32)) -> Hit {
        match self.flyout.and_then(|f| self.flyout_hit(f, p)) {
            Some(hit) => hit,
            None if p.1 < self.strip().all.h => self.strip_hit(p),
            None => Hit::None,
        }
    }

    pub(super) fn mini_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        let louder = |by: f32| Act::Volume((self.now.volume + by).clamp(0.0, 1.0));
        match key {
            Key::Escape if self.flyout.is_some() => self.flyout = None,
            Key::Escape => acts.push(Act::Mini),
            Key::Space => self.play_or_pause(acts),
            Key::Left => acts.push(Act::Step(false)),
            Key::Right => acts.push(Act::Step(true)),
            Key::Up => acts.push(louder(0.06)),
            Key::Down => acts.push(louder(-0.06)),
            _ => {}
        }
    }

    pub(super) fn paint_mini(&mut self, c: &mut Canvas) {
        c.shade(c.whole(), self.look.ground(self.scale));
        self.paint_strip(c);
        self.paint_flyout(c);
    }
}

#[cfg(test)]
mod tests;
