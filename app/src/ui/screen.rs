//! A video that plays, over the window or over the whole screen. The strip is as always; over a whole screen it comes
//! when the mouse is moved.

use super::*;
use crate::reel::Shown;

/// So long after the last move of the mouse there is nothing but the picture.
const RESTS: Duration = Duration::from_millis(2500);

pub(super) struct Screen {
    shown: Shown,
    full: bool,
    stirred: Instant,
    /// The buttons were there the last time somebody asked.
    had: bool,
}

impl Ui {
    pub fn open_screen(&mut self) {
        let full = self.is_full();
        self.screen = Some(Screen { shown: Shown::Nothing, full, stirred: Instant::now(), had: true });
        (self.flyout, self.typing, self.hover) = (None, false, Hit::None);
        self.close_viewer();
    }

    /// True if there was one.
    pub fn close_screen(&mut self) -> bool {
        let was = self.screen.take().is_some();
        if was {
            self.hover = Hit::None;
        }
        was
    }

    pub fn has_screen(&self) -> bool {
        self.screen.is_some()
    }

    /// It is as large as the whole screen.
    pub fn is_full(&self) -> bool {
        self.screen.as_ref().is_some_and(|s| s.full)
    }

    pub fn show_picture(&mut self, shown: Shown) {
        if let Some(screen) = &mut self.screen {
            screen.shown = shown;
        }
    }

    pub fn turn_full(&mut self, full: bool) {
        if let Some(screen) = &mut self.screen {
            (screen.full, screen.stirred) = (full, Instant::now());
        }
    }

    /// Somebody is there.
    pub(super) fn stir(&mut self) {
        if let Some(screen) = &mut self.screen {
            screen.stirred = Instant::now();
        }
    }

    /// There is more to be seen than the picture.
    pub fn has_controls(&self) -> bool {
        let Some(screen) = &self.screen else { return true };
        !self.now.playing || screen.stirred.elapsed() < RESTS || self.flyout.is_some() || self.menu.is_some() || self.is_asking() || Ui::is_on_strip(self.hover) || matches!(self.hover, Hit::ScreenFull | Hit::ScreenClose)
    }

    /// They have come or gone since this was asked the last time.
    pub fn controls_change(&mut self) -> bool {
        let has = self.has_controls();
        self.screen.as_mut().is_some_and(|s| std::mem::replace(&mut s.had, has) != has)
    }

    /// The strip can be seen.
    pub fn has_strip(&self) -> bool {
        !self.is_full() || self.has_controls()
    }

    /// Something is over the picture, or on its way there or away: then all of it has to be painted anew.
    pub fn is_over_screen(&self) -> bool {
        self.is_covered() || self.flyout.is_some() || self.message.is_some() || self.has_controls() || [Thing::Flyout, Thing::Message, Thing::Menu, Thing::Dialog, Thing::Tip].into_iter().any(|t| self.motion.moves(t))
    }

    /// All of it; the button that closes it, and the one that makes it large.
    fn screen_places(&self) -> (Rect, Rect, Rect) {
        let s = |v: f32| (v * self.scale).round();
        let above = self.above();
        let top = if self.is_full() { 0.0 } else { above };
        let all = Rect::new(0.0, top, self.size.0, self.size.1 - top);
        let button = |y: f32| Rect::new(all.right() - s(48.0), y, s(36.0), s(36.0));
        (all, button(above + s(12.0)), button(all.bottom() - s(48.0)))
    }

    pub(super) fn screen_hit(&self, p: (f32, f32)) -> Hit {
        let (_, close, full) = self.screen_places();
        if close.has(p) { Hit::ScreenClose } else if full.has(p) { Hit::ScreenFull } else { Hit::Screen }
    }

    pub(super) fn click_screen(&mut self, hit: Hit, double: bool, acts: &mut Vec<Act>) {
        match hit {
            Hit::ScreenClose => drop(self.close_screen()),
            Hit::ScreenFull => self.turn_full(!self.is_full()),
            // The first half of a double click has paused it, or the other way round.
            _ => {
                acts.push(Act::Toggle);
                if double {
                    self.turn_full(!self.is_full());
                }
            }
        }
    }

    pub(super) fn screen_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        self.stir();
        match key {
            Key::Escape if self.is_full() => self.turn_full(false),
            Key::Escape | Key::Backspace => drop(self.close_screen()),
            Key::Enter | Key::Full => self.turn_full(!self.is_full()),
            Key::Space => acts.push(Act::Toggle),
            Key::Left => acts.push(Act::Seek((self.now.at - 5.0).max(0.0))),
            Key::Right => acts.push(Act::Seek(self.now.at + 5.0)),
            Key::PageUp => acts.push(Act::Seek((self.now.at - 60.0).max(0.0))),
            Key::PageDown => acts.push(Act::Seek(self.now.at + 60.0)),
            Key::Home => acts.push(Act::Seek(0.0)),
            Key::Up => acts.push(Act::Volume((self.now.volume + 0.05).min(1.0))),
            Key::Down => acts.push(Act::Volume((self.now.volume - 0.05).max(0.0))),
            _ => {}
        }
    }

    pub(super) fn paint_screen(&mut self, c: &mut Canvas) {
        self.paint_picture(c);
        let (all, close, full) = self.screen_places();
        let s = self.scale;
        if matches!(self.screen, Some(Screen { shown: Shown::Broken, .. })) {
            let why = match self.converter {
                _ if cfg!(windows) => t("Windows can't show the picture of this video"),
                None => t("ffmpeg is needed for the picture of a video"),
                Some(_) => t("The picture of this video can't be shown"),
            };
            let (font, small) = (self.font(15.0, Weight::Semibold), self.font(13.5, Weight::Regular));
            let line = |y: f32, h: f32| Rect::new(all.x + 20.0 * s, (all.y + all.h / 2.0 + y * s).round(), all.w - 40.0 * s, h * s);
            c.text(font, why, line(-26.0, 24.0), WHITE.alpha(0.9), Align::Centre);
            c.text(small, t("It may be heard all the same."), line(2.0, 22.0), WHITE.alpha(0.6), Align::Centre);
        }
        if !self.has_controls() {
            return;
        }
        let old = self.look.is_classic();
        for (r, icon, hit) in [(close, Icon::Close, Hit::ScreenClose), (full, if self.is_full() { Icon::Smaller } else { Icon::Larger }, Hit::ScreenFull)] {
            let warm = self.warm(hit);
            c.round(self.pushed(r, hit), if old { 0.0 } else { 9.0 * s }, mix(rgb(30, 30, 34), rgb(80, 80, 88), warm).alpha(0.75));
            c.icon(icon, r, 14.0 * s, WHITE.alpha(0.75 + 0.25 * warm));
        }
        if self.is_full() {
            self.paint_strip(c);
        }
    }

    /// Only the moving picture, and what is beside it. Where that was.
    pub fn paint_picture(&self, c: &mut Canvas) -> Rect {
        let (all, ..) = self.screen_places();
        let picture = match &self.screen {
            Some(Screen { shown: Shown::Frame(frame), .. }) => {
                let wide = (all.h * frame.shape).min(all.w);
                let (w, h) = (wide.round().max(1.0), (wide / frame.shape).min(all.h).round().max(1.0));
                let r = Rect::new((all.x + (all.w - w) / 2.0).floor(), (all.y + (all.h - h) / 2.0).floor(), w, h);
                c.moving(frame, r);
                r
            }
            _ => Rect::new(all.x, all.y, all.w, 0.0),
        };
        const BLACK: Color = rgb(0, 0, 0);
        c.fill(Rect::new(all.x, all.y, all.w, picture.y - all.y), BLACK);
        c.fill(Rect::new(all.x, picture.bottom(), all.w, all.bottom() - picture.bottom()), BLACK);
        c.fill(Rect::new(all.x, picture.y, picture.x - all.x, picture.h), BLACK);
        c.fill(Rect::new(picture.right(), picture.y, all.right() - picture.right(), picture.h), BLACK);
        all
    }
}

#[cfg(test)]
mod tests;
