//! The settings' page "Appearance": the background and the accent. A click changes the whole window at once.

use super::*;
use crate::look::{ACCENTS, BACKGROUNDS, hex};

pub(super) struct Looks {
    /// The names over the two rows.
    titles: [Rect; 2],
    pub grounds: [Rect; 6],
    pub accents: [Rect; 8],
    /// All colors side by side, for one of one's own.
    pub hues: Rect,
}

/// As bright and as strong as those with a name.
fn of_hue(hue: f32) -> Color {
    grid::hsv(hue, 0.74, 0.96)
}

impl Ui {
    /// Another background and accent, by their names. What was made of the old ones is made anew.
    pub fn set_look(&mut self, background: &str, accent: &str) {
        self.colors = [background.into(), accent.into()];
        let look = Look::new(background, accent);
        if look.accent != self.look.accent {
            (self.logo, self.logo_picture) = (strip::logo(look.accent), None);
            self.thumbs.borrow_mut().tiles.clear();
        }
        if let Some(stage) = &mut self.stage {
            stage.forget_back();
        }
        self.look = look.tinted(self.cover.as_ref());
        self.recolor_flow();
    }

    pub(super) fn looks(&self, body: Rect) -> Looks {
        let s = |v: f32| (v * self.scale).round();
        let title = |y: f32| Rect::new(body.x, body.y + s(y), body.w, s(22.0));
        let wide = ((body.w - 5.0 * s(10.0)) / 6.0).floor();
        let grounds = std::array::from_fn(|i| Rect::new(body.x + i as f32 * (wide + s(10.0)), body.y + s(30.0), wide, s(54.0)));
        let accents: [Rect; 8] = std::array::from_fn(|i| Rect::new(body.x + s(3.0) + i as f32 * s(37.0), body.y + s(158.0), s(24.0), s(24.0)));
        let left = accents[7].right() + s(22.0);
        Looks { titles: [title(0.0), title(124.0)], grounds, accents, hues: Rect::new(left, accents[0].y, body.right() - s(4.0) - left, s(24.0)) }
    }

    pub(super) fn looks_hit(&self, body: Rect, p: (f32, f32)) -> Option<Hit> {
        let l = self.looks(body);
        let near = |r: &Rect| r.inset(-5.0 * self.scale, -5.0 * self.scale).has(p);
        let ground = l.grounds.iter().position(|r| Rect::new(r.x, r.y, r.w, r.h + 22.0 * self.scale).has(p)).map(|i| Hit::Ground(i as u8));
        ground.or_else(|| l.accents.iter().position(near).map(|i| Hit::Accent(i as u8))).or_else(|| near(&l.hues).then_some(Hit::Hues))
    }

    pub(super) fn click_looks(&mut self, hit: Hit, acts: &mut Vec<Act>) {
        let [background, accent] = self.colors.clone();
        match hit {
            Hit::Ground(i) => self.set_look(BACKGROUNDS[i as usize].0, &accent),
            Hit::Accent(i) => self.set_look(&background, ACCENTS[i as usize].0),
            _ => return,
        }
        acts.push(Act::Look);
    }

    pub(super) fn drag_hue(&mut self, x: f32, acts: &mut Vec<Act>) {
        let line = self.looks(self.sheet().body).hues;
        let color = of_hue(((x - line.x) / line.w).clamp(0.0, 1.0) * 359.0);
        self.set_look(&self.colors[0].clone(), &hex(color));
        acts.push(Act::Look);
    }

    pub(super) fn paint_looks(&self, c: &mut Canvas, body: Rect) {
        let (s, l) = (self.scale, self.looks(body));
        let (name, small) = (self.font(14.5, Weight::Semibold), self.font(13.0, Weight::Regular));
        for (r, text) in l.titles.into_iter().zip([t("Background"), t("Accent color")]) {
            c.text(name, text, r, self.look.text, Align::Left);
        }
        for (i, (r, (name, _))) in l.grounds.into_iter().zip(BACKGROUNDS).enumerate() {
            let (is, warm) = (self.look.card == Look::new(name, "").card, self.warm(Hit::Ground(i as u8)));
            let ring = if is { self.look.bright } else { mix(self.look.edge, self.look.empty, warm) };
            let out = if is { 3.0 * s } else { s };
            c.round(r.inset(-out, -out), 8.0 * s + out, ring);
            if is {
                c.round(r.inset(-1.5 * s, -1.5 * s), 9.5 * s, self.look.card);
            }
            // The window in small: the strip, the rail, and the card with a few songs.
            let there = Look::new(name, &self.colors[1]);
            c.round(r, 8.0 * s, there.bottom);
            let (top, rail) = (r.y + 11.0 * s, r.x + (r.w * 0.27).round());
            c.round(Rect::new(r.x + 5.0 * s, top, rail - r.x - 7.0 * s, r.bottom() - 5.0 * s - top), 3.0 * s, there.rail);
            let card = Rect::new(rail, top, r.right() - 5.0 * s - rail, r.bottom() - 5.0 * s - top);
            c.round(card, 3.0 * s, there.card);
            for (n, (long, color)) in [(0.5, there.accent), (0.8, there.border), (0.66, there.border), (0.74, there.border)].into_iter().enumerate() {
                c.round(Rect::new(card.x + 5.0 * s, card.y + (6.0 + 8.0 * n as f32) * s, (card.w - 10.0 * s) * long, 3.0 * s), 1.5 * s, color);
            }
            c.text(small, t(name), Rect::new(r.x - 4.0 * s, r.bottom() + 5.0 * s, r.w + 8.0 * s, 18.0 * s), mix(self.look.subtle, self.look.text, if is { 1.0 } else { warm }), Align::Centre);
        }
        let chosen = ACCENTS.iter().position(|a| a.0.eq_ignore_ascii_case(&self.colors[1]));
        let dot = |c: &mut Canvas, x: f32, y: f32, color: Color, is: bool, warm: f32| {
            let out = if is { 4.5 } else { 3.0 * warm };
            if out > 0.0 {
                c.circle(x, y, (12.0 + out) * s, mix(color, WHITE, if is { 0.4 } else { 0.18 }));
                c.circle(x, y, (12.0 + out - 1.8) * s, self.look.card);
            }
            c.circle(x, y, 12.0 * s, color);
        };
        for (i, (r, (_, color))) in l.accents.into_iter().zip(ACCENTS).enumerate() {
            dot(c, r.x + r.w / 2.0, r.y + r.h / 2.0, color, chosen == Some(i), self.warm(Hit::Accent(i as u8)));
        }
        let (h, r) = (10.0 * s, l.hues);
        let bar = Rect::new(r.x, (r.y + (r.h - h) / 2.0).round(), r.w, h.round());
        let n = bar.w as usize;
        for i in 0..n {
            // Round at both ends.
            let from_end = (i.min(n - 1 - i) as f32 + 0.5).min(h / 2.0);
            let half = (h * from_end - from_end * from_end).max(0.0).sqrt();
            c.fill(Rect::new(bar.x + i as f32, bar.y + bar.h / 2.0 - half, 1.0, 2.0 * half), of_hue(i as f32 / n as f32 * 359.0));
        }
        if chosen.is_none() {
            let color = self.look.accent;
            let x = bar.x + strip::hue(color.0, color.1, color.2) / 359.0 * bar.w;
            c.circle(x, bar.y + bar.h / 2.0, 11.0 * s, WHITE);
            c.circle(x, bar.y + bar.h / 2.0, 8.5 * s, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_chosen() {
        let mut ui = Ui::new(1.0, (860.0, 480.0), (1, false));
        ui.open_prefs();
        ui.prefs = Some(prefs::LOOKS);
        let l = ui.looks(ui.sheet().body);
        assert!(l.hues.w > 150.0 && l.hues.bottom() < ui.sheet().body.bottom());
        let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (mut acts, logo) = (vec![], ui.logo.clone());
        ui.mouse_down(middle(l.grounds[3]), false, &mut acts);
        ui.mouse_up(middle(l.grounds[3]), &mut acts);
        assert!(matches!(acts[..], [Act::Look]) && ui.colors == ["Mocha", "Blue"] && ui.look.card == rgb(36, 29, 25) && ui.logo == logo);
        ui.mouse_down(middle(l.accents[6]), false, &mut acts);
        ui.mouse_up(middle(l.accents[6]), &mut acts);
        assert!(ui.colors == ["Mocha", "Orange"] && ui.look.on_accent == rgb(12, 16, 18) && ui.logo != logo);
        // Along all colors, and past the end.
        ui.mouse_down((l.hues.x, middle(l.hues).1), false, &mut acts);
        assert_eq!(ui.colors[1], "#F54040");
        ui.mouse_moved((l.hues.x + l.hues.w / 3.0, 0.0), &mut acts);
        let green = ui.look.accent;
        assert!(green.1 > 240 && green.0 < 80 && green.2 < 80);
        ui.mouse_moved((5000.0, 0.0), &mut acts);
        ui.mouse_up((5000.0, 0.0), &mut acts);
        assert!(ui.look.accent.0 > 240 && ui.prefs == Some(prefs::LOOKS) && ui.held == Hit::None && acts.len() == 5);
        // The cover's color comes into the bars, but not into anything else.
        ui.set_look("Carbon", "Blue");
        ui.set_cover(Some(RgbaImage::from_pixel(8, 8, image::Rgba([200, 60, 30, 255]))));
        assert!(ui.look.tint.0 > ui.look.tint.2 && ui.look.accent == rgb(42, 130, 246));
        ui.set_cover(Some(RgbaImage::from_pixel(8, 8, image::Rgba([90, 90, 90, 255]))));
        assert!(ui.look.tint == ui.look.accent);
        ui.set_cover(None);
        assert!(ui.look.tint == ui.look.accent);
    }
}
