//! What opens under a button of the strip: the equalizer, the wand with what else is done to the sound, and the queue.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flyout {
    Sound,
    Wand,
    Queue,
}

pub(super) const PRESETS: [(&str, [f32; 10]); 6] = [
    ("Flat", [0.0; 10]),
    ("Bass", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 4.0, 5.0, 6.0]),
    ("Vocal", [-2.0, -1.0, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    ("Rock", [4.0, 3.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0, 4.0]),
    ("Pop", [-1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -1.0, -1.0, -2.0]),
];

/// Minutes until it goes to sleep; 0 is never.
pub const SLEEPS: [u32; 5] = [0, 15, 30, 60, 90];

pub(super) struct Equalizer {
    pub eq: Rect,
    pub presets: [Rect; 6],
    /// Each band's whole column, and between which heights its knob moves.
    pub bands: [Rect; 10],
    pub top: f32,
    pub bottom: f32,
}

pub(super) struct Wand {
    pub fade: Rect,
    pub seconds: Rect,
    pub even: Rect,
    pub mono: Rect,
    pub sleep: [Rect; 5],
}

impl Ui {
    pub(super) fn button_of(flyout: Flyout) -> Hit {
        match flyout {
            Flyout::Sound => Hit::Sound,
            Flyout::Wand => Hit::Wand,
            Flyout::Queue => Hit::Queue,
        }
    }

    /// Where it is: under its button, as far to the right as it fits.
    pub(super) fn panel(&self, flyout: Flyout) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        let button = self.strip().tool(Ui::button_of(flyout));
        let (w, h) = self.panel_size(flyout);
        // The small window becomes as high as it takes.
        let top = self.above();
        let h = if self.mini { h } else { h.min(self.size.1 - top - s(16.0)) };
        Rect::new((button.right() + s(60.0)).min(self.size.0 - s(14.0)) - w, top + if self.mini { 0.0 } else { s(2.0) }, w, h)
    }

    pub(super) fn panel_size(&self, flyout: Flyout) -> (f32, f32) {
        let s = |v: f32| (v * self.scale).round();
        match flyout {
            Flyout::Sound => (s(404.0), s(270.0)),
            Flyout::Wand => (s(372.0), s(262.0)),
            Flyout::Queue => (s(304.0), s(self.queue_height().clamp(168.0, if self.mini { 420.0 } else { 560.0 }))),
        }
    }

    pub(super) fn equalizer(&self) -> Equalizer {
        let s = |v: f32| (v * self.scale).round();
        let all = self.panel(Flyout::Sound);
        let (left, wide) = (all.x + s(18.0), all.w - s(36.0));
        let part = |i: usize, n: usize| ((wide * i as f32 / n as f32).round(), (wide * (i + 1) as f32 / n as f32).round());
        let presets = std::array::from_fn(|i| {
            let (a, b) = part(i, 6);
            Rect::new(left + a, all.y + s(50.0), b - a, s(28.0))
        });
        let bands = std::array::from_fn(|i| {
            let (a, b) = part(i, 10);
            Rect::new(left + a, all.y + s(88.0), b - a, s(164.0))
        });
        Equalizer { eq: Rect::new(all.right() - s(58.0), all.y + s(16.0), s(40.0), s(22.0)), presets, bands, top: all.y + s(102.0), bottom: all.y + s(222.0) }
    }

    pub(super) fn wand(&self) -> Wand {
        let s = |v: f32| (v * self.scale).round();
        let all = self.panel(Flyout::Wand);
        let switch = |y: f32| Rect::new(all.right() - s(18.0) - s(40.0), all.y + s(y), s(40.0), s(22.0));
        let (left, wide) = (all.x + s(18.0), all.w - s(36.0));
        let sleep = std::array::from_fn(|i| Rect::new(left + (wide * i as f32 / 5.0).round(), all.y + s(196.0), (wide / 5.0).round(), s(30.0)));
        Wand { fade: switch(52.0), seconds: Rect::new(all.x + s(112.0), all.y + s(51.0), s(130.0), s(24.0)), even: switch(88.0), mono: switch(124.0), sleep }
    }

    /// None if the mouse is beside it.
    pub(super) fn flyout_hit(&self, flyout: Flyout, p: (f32, f32)) -> Option<Hit> {
        let s = self.scale;
        let panel = self.panel(flyout);
        if !panel.has(p) {
            return None;
        }
        let near = |r: Rect| r.inset(-8.0 * s, -6.0 * s).has(p);
        let one_of = |all: &[Rect]| all.iter().position(|r| r.has(p)).map(|i| i as u8);
        Some(match flyout {
            Flyout::Queue => self.queue_hit(panel, p),
            Flyout::Sound => {
                let l = self.equalizer();
                if near(l.eq) { Hit::EqOn } else { one_of(&l.presets).map(Hit::Preset).or(one_of(&l.bands).map(Hit::Band)).unwrap_or(Hit::Panel) }
            }
            Flyout::Wand => {
                let l = self.wand();
                match () {
                    () if near(l.fade) => Hit::FadeOn,
                    () if near(l.seconds) => Hit::FadeSeconds,
                    () if near(l.even) => Hit::EvenOn,
                    () if near(l.mono) => Hit::MonoOn,
                    () => one_of(&l.sleep).map_or(Hit::Panel, Hit::Sleep),
                }
            }
        })
    }

    /// What can be switched on and off, and whether it is.
    pub(super) fn switches(&self) -> [(Hit, bool); 13] {
        [(Hit::Coarse, self.look.coarse), (Hit::Covers, self.tall), (Hit::EqOn, self.sound.eq), (Hit::FadeOn, self.sound.fade), (Hit::EvenOn, self.sound.even), (Hit::MonoOn, self.sound.mono), (Hit::WordsOn, self.online), (Hit::FindCovers, self.finds_covers), (Hit::OnDiscord, self.discord.on), (Hit::DiscordCover, self.discord.cover), (Hit::Sharp, self.sharp), (Hit::TakesWords, self.takes_words), (Hit::OnPhone, self.phone.on)]
    }

    pub(super) fn switch(&self, c: &mut Canvas, r: Rect, hit: Hit) {
        let on = self.switches().contains(&(hit, true));
        self.paint_switch(c, r, self.motion.at(Thing::Switch(hit), on as u8 as f32), self.warm(hit));
    }

    /// So far to the right is its knob.
    pub(super) fn paint_switch(&self, c: &mut Canvas, r: Rect, k: f32, warm: f32) {
        if self.look.is_classic() {
            return self.tick_box(c, r, k > 0.5);
        }
        let color = |on: Color, lit: Color| mix(on, lit, warm);
        if self.look.is_cyber() {
            // It is filled from the left, and the knob is square.
            let s = self.scale;
            c.round(r, 5.0 * s, color(self.look.hover, self.look.edge));
            let side = r.h - 8.0 * s;
            let x = r.x + 4.0 * s + (r.w - 8.0 * s - side) * k;
            let clip = c.clip;
            c.clip = Rect::new(r.x, r.y, (r.w * k).clamp(0.0, r.w), r.h).common(&clip);
            c.round(r, 5.0 * s, color(self.look.accent, self.look.bright));
            c.clip = clip;
            c.outline(r, 5.0 * s, color(self.look.frame, self.look.accent));
            c.fill(Rect::new(x, r.y + 4.0 * s, side, side), mix(self.look.subtle, self.look.on_accent, k.clamp(0.0, 1.0)));
            return;
        }
        c.round(r, r.h / 2.0, mix(color(self.look.edge, self.look.thumb), color(self.look.accent, self.look.bright), k.clamp(0.0, 1.0)));
        c.circle(r.x + r.h / 2.0 + (r.w - r.h) * k, r.y + r.h / 2.0, r.h / 2.0 - 3.0 * self.scale, rgb(255, 255, 255));
    }

    /// Several to choose from, side by side.
    pub(super) fn choice(&self, c: &mut Canvas, all: &[Rect], names: &[&str], chosen: Option<usize>, hit: fn(u8) -> Hit) {
        let s = self.scale;
        let (Some(first), Some(last)) = (all.first(), all.last()) else { return };
        if self.look.is_classic() {
            for (i, (name, r)) in names.iter().zip(all).enumerate() {
                let high = r.h.min(24.0 * s).round();
                let r = Rect::new(r.x, (r.y + (r.h - high) / 2.0).round(), r.w, high);
                let at = self.plate_of(c, r, self.pressed == hit(i as u8), chosen == Some(i), false);
                c.text(self.font(13.0, Weight::Regular), name, at, self.look.text, Align::Centre);
            }
            return;
        }
        let row = Rect::new(first.x, first.y, last.right() - first.x, first.h);
        c.round(row, 7.0 * s, self.look.card);
        c.outline(row, 7.0 * s, self.look.border);
        for (i, (name, r)) in names.iter().zip(all).enumerate() {
            let (is, warm) = (chosen == Some(i), self.warm(hit(i as u8)));
            if is || warm > 0.0 {
                c.round(r.inset(2.0 * s, 2.0 * s), 5.5 * s, if is { self.look.accent.alpha(if self.look.is_cyber() { 1.0 } else { 0.55 }) } else { self.look.hover.alpha(warm) });
            }
            c.text(self.font(13.0, Weight::Regular), name, *r, if is && self.look.is_cyber() { self.look.on_accent } else if is { self.look.text } else { self.look.subtle }, Align::Centre);
        }
    }

    pub(super) fn paint_flyout(&self, c: &mut Canvas) {
        let Some(flyout) = self.flyout else { return };
        let (s, all) = (self.scale, self.panel(flyout));
        let k = self.motion.at(Thing::Flyout, 1.0);
        c.veiled(all.inset(-13.0 * s, -13.0 * s), k, 8.0 * (1.0 - k) * s, |c| {
            self.paint_shadow(c, all, 10.0);
            self.floating(c, all, 10.0, self.look.menu, self.look.edge);
            match flyout {
                Flyout::Sound => self.paint_equalizer(c),
                Flyout::Wand => self.paint_wand(c),
                Flyout::Queue => self.paint_queue(c, all),
            }
            self.paint_scan(c, Thing::Flyout, all);
        });
    }

    fn paint_equalizer(&self, c: &mut Canvas) {
        let (s, l, sound) = (self.scale, self.equalizer(), &self.sound);
        let (big, small) = (self.font(16.0, Weight::Semibold), self.font(12.0, Weight::Regular));
        let left = l.presets[0].x;
        let row = Rect::new(left, l.presets[0].y, l.presets[5].right() - left, l.presets[0].h);
        c.text(big, t("Equalizer"), Rect::new(left, l.eq.y - 4.0 * s, 200.0 * s, l.eq.h + 8.0 * s), self.look.text, Align::Left);
        self.switch(c, l.eq, Hit::EqOn);
        let chosen = PRESETS.iter().position(|(_, bands)| sound.eq && bands.iter().zip(&sound.bands).all(|(a, b)| (a - b).abs() < 0.3));
        self.choice(c, &l.presets, &PRESETS.map(|p| t(p.0)), chosen, Hit::Preset);
        let middle = ((l.top + l.bottom) / 2.0).round();
        c.fill(Rect::new(left, middle, row.w, 1.0), self.look.edge);
        for (i, r) in l.bands.iter().enumerate() {
            let x = (r.x + r.w / 2.0).round();
            let db = sound.bands[i];
            let y = l.bottom - (db + 12.0) / 24.0 * (l.bottom - l.top);
            let hit = Hit::Band(i as u8);
            let on = self.held == hit || self.held == Hit::None && self.hover == hit;
            if self.look.is_classic() {
                self.old_upright(c, x, (l.top, l.bottom), y);
            } else {
                let w = (3.0 * s).round();
                c.round(Rect::new(x - (w / 2.0).floor(), l.top, w, l.bottom - l.top), w / 2.0, self.look.field);
                let color = if sound.eq { self.look.accent } else { self.look.faint };
                c.round(Rect::new(x - (w / 2.0).floor(), y.min(middle), w, (y - middle).abs().max(1.0)), w / 2.0, color);
                c.circle(x + 0.5, y, (6.0 + self.warm(hit)) * s, if sound.eq { rgb(255, 255, 255) } else { self.look.subtle });
            }
            let name = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"][i];
            let label = if on { format!("{db:+}").replace("+0", "0") } else { name.into() };
            c.text(small, &label, Rect::new(r.x, l.bottom + 9.0 * s, r.w, 18.0 * s), if on { self.look.text } else { self.look.subtle }, Align::Centre);
        }
    }

    fn paint_wand(&self, c: &mut Canvas) {
        let (s, l, sound) = (self.scale, self.wand(), &self.sound);
        let (plain, small) = (self.font(14.0, Weight::Regular), self.font(12.5, Weight::Regular));
        let left = l.sleep[0].x;
        let beside = |r: Rect, w: f32| Rect::new(left, r.y - 4.0 * s, w * s, r.h + 8.0 * s);
        c.text(self.font(16.0, Weight::Semibold), t("Sound"), Rect::new(left, l.fade.y - 38.0 * s, 200.0 * s, 26.0 * s), self.look.text, Align::Left);
        c.text(plain, t("Crossfade"), beside(l.fade, 90.0), self.look.text, Align::Left);
        self.slider(c, l.seconds, (sound.fade_seconds - 1.0) / 11.0, 5.0 + self.warm(Hit::FadeSeconds), self.look.accent);
        let seconds = Rect::new(l.seconds.right() + 12.0 * s, l.seconds.y, 42.0 * s, l.seconds.h);
        c.text(self.font(13.0, Weight::Regular), &say!("{} s", sound.fade_seconds), seconds, self.look.subtle, Align::Left);
        self.switch(c, l.fade, Hit::FadeOn);
        c.text(plain, t("Play all songs equally loud"), beside(l.even, 280.0), self.look.text, Align::Left);
        self.switch(c, l.even, Hit::EvenOn);
        c.text(plain, t("The same in both ears (mono)"), beside(l.mono, 280.0), self.look.text, Align::Left);
        self.switch(c, l.mono, Hit::MonoOn);
        c.fill(Rect::new(left, l.mono.bottom() + 13.0 * s, l.mono.right() - left, 1.0), self.look.line);
        let title = Rect::new(left, l.sleep[0].y - 28.0 * s, 160.0 * s, 22.0 * s);
        c.text(plain, t("Sleep timer"), title, self.look.text, Align::Left);
        let chosen = self.sleeps.map_or(0, |(minutes, _)| SLEEPS.iter().position(|m| *m == minutes).unwrap_or(0));
        self.choice(c, &l.sleep, &[t("Off"), t("15 min"), t("30 min"), t("60 min"), t("90 min")], Some(chosen), Hit::Sleep);
        if let Some((_, until)) = self.sleeps {
            let left = until.saturating_duration_since(self.motion.clock).as_secs();
            let text = if left > 90 { say!("Pauses in {} minutes", left.div_ceil(60)) } else { say!("Pauses in {} seconds", left) };
            c.text(small, &text, Rect::new(title.x, l.sleep[0].bottom() + 6.0 * s, 300.0 * s, 20.0 * s), self.look.subtle, Align::Left);
        }
    }
}
