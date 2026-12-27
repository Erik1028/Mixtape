//! The small window: the strip alone, over all other windows. What opens under a button makes it higher for as long.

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
        let square = |x: f32, d: f32| Rect::new(x, (middle - s(d) / 2.0).round(), s(d), s(d));
        let mut x = s(14.0);
        let buttons = transport(|d| {
            let r = square(x, d);
            x += r.w + s(3.0);
            r
        });
        let close = square(all.w - s(12.0) - s(32.0), 32.0);
        let mut right = close.x - s(2.0);
        let mut volume = None;
        let mut tools: Vec<_> = [Hit::Mute, Hit::Sound, Hit::Wand, Hit::Queue].into_iter().map(|hit| {
            if hit == Hit::Mute && all.w >= s(780.0) {
                volume = Some(Rect::new(right - s(88.0), middle - s(12.0), s(84.0), s(24.0)));
                right -= s(94.0);
            }
            right -= s(32.0);
            let r = square(right, 32.0);
            right -= s(1.0);
            (hit, r)
        }).collect();
        tools.reverse();
        let (left, right) = (x + s(11.0), right - s(11.0));
        let deck = Rect::new(left, s(11.0), right - left, all.h - s(22.0));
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
        c.shade(c.whole(), self.look.top, self.look.bottom);
        self.paint_strip(c);
        self.paint_flyout(c);
    }
}

#[cfg(test)]
mod tests;
