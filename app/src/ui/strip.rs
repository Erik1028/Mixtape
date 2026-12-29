//! The strip at the top: the buttons, the song, and what opens everything else.

use super::*;

/// In this size the lines of the window's buttons are 2.2 wide, and what they are around is 11.
const WINDOW: f32 = 25.143;

/// The bars over the picture of a song that plays: how fast each sways, and from where.
const SWAY: [(f32, f32); 4] = [(1.0, 0.0), (1.35, 1.7), (0.85, 3.3), (1.15, 5.0)];

/// The logo. The green around its cassette becomes the accent; the cassette stays as it is.
pub(super) fn logo(accent: Color) -> RgbaImage {
    /// The green, in degrees.
    const GREEN: f32 = 141.0;
    let mut logo = image::load_from_memory(include_bytes!("../../assets/icon.png")).expect("the icon").to_rgba8();
    let ours = hue(accent.0, accent.1, accent.2);
    for p in logo.pixels_mut() {
        let [r, g, b, _] = p.0;
        let (most, least) = (r.max(g).max(b) as f32, r.min(g).min(b) as f32);
        let hue = hue(r, g, b);
        if most - least > 0.3 * most && (70.0..=185.0).contains(&hue) {
            // A little of its own shading stays.
            let hue = (ours + (hue - GREEN) * 0.6).rem_euclid(360.0) / 60.0;
            let middle = least + (most - least) * (1.0 - (hue % 2.0 - 1.0).abs());
            let (r, g, b) = match hue as u8 {
                0 => (most, middle, least),
                1 => (middle, most, least),
                2 => (least, most, middle),
                3 => (least, middle, most),
                4 => (middle, least, most),
                _ => (most, least, middle),
            };
            [p.0[0], p.0[1], p.0[2]] = [r as u8, g as u8, b as u8];
        }
    }
    logo
}

/// In degrees.
pub(super) fn hue(r: u8, g: u8, b: u8) -> f32 {
    let (r, g, b) = (r as f32, g as f32, b as f32);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = (most - least).max(0.001);
    let sixths = if most == r { (g - b) / d } else if most == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (sixths * 60.0).rem_euclid(360.0)
}

/// Where things are on it.
pub(super) struct Strip {
    pub all: Rect,
    pub logo: Rect,
    /// There is room for the name.
    pub word: bool,
    pub buttons: [(Hit, Rect); 5],
    pub deck: Rect,
    pub art: Rect,
    pub seek: Rect,
    /// Cover Flow, to a playlist, lyrics, queue, wand, equalizer, loudspeaker, settings.
    pub tools: Vec<(Hit, Rect)>,
    /// The stars of the song that plays, if it can have some.
    pub stars: Option<Rect>,
    pub volume: Option<Rect>,
    pub window: Vec<(Hit, Rect)>,
}

/// The picture of the song.
pub(super) const ART: f32 = 40.0;
/// How big the five buttons for the music are, and what is left free after each.
pub(super) const BUTTONS: [(Hit, f32, f32); 5] = [(Hit::Shuffle, 26.0, 8.0), (Hit::Previous, 30.0, 6.0), (Hit::Play, 36.0, 6.0), (Hit::Next, 30.0, 8.0), (Hit::Repeat, 26.0, 0.0)];
/// How big a tool is, what is between two of them, and how wide the line for the volume is.
pub(super) const TOOL: (f32, f32) = (24.0, 8.0);
pub(super) const LINE: f32 = 84.0;
/// One star, and how far they are from what is before them.
const STARS: (f32, f32) = (17.0, 15.0);
/// How wide the song's card is at least, if everything is in one row, and at most.
const CARD: (f32, f32) = (300.0, 520.0);
/// What is free at both sides of the card.
const ASIDE: f32 = 22.0;
/// How far the two rows are from the middle, if there are two.
const ROW: f32 = 13.0;

impl Strip {
    #[allow(clippy::too_many_arguments)]
    pub fn new(ui: &Ui, all: Rect, logo: Rect, word: bool, buttons: [(Hit, Rect); 5], deck: Rect, tools: Vec<(Hit, Rect)>, volume: Option<Rect>, window: Vec<(Hit, Rect)>) -> Strip {
        let s = |v: f32| (v * ui.scale).round();
        let art = Rect::new(deck.x + s(7.0), deck.y + s(7.0), s(ART), s(ART));
        let seek = Rect::new(deck.x + s(59.0), deck.bottom() - s(12.0), deck.w - s(73.0), s(13.0));
        Strip { all, logo, word, buttons, deck, art, seek, tools, stars: None, volume, window }
    }

    pub fn tool(&self, hit: Hit) -> Rect {
        self.tools.iter().find(|t| t.0 == hit).map(|t| t.1).unwrap_or_default()
    }
}

impl Ui {
    /// If there is room, everything is in one row. Else shuffle and repeat are over each other, and the tools in two
    /// rows: nothing is left out, down to the smallest window.
    pub(super) fn strip(&self) -> Strip {
        if self.mini {
            return self.mini_strip();
        }
        let s = |v: f32| (v * self.scale).round();
        let old = self.look.is_classic();
        let all = if old { self.old_strip() } else { Rect::new(0.0, 0.0, self.size.0, s(STRIP)) };
        let middle = all.y + all.h / 2.0;
        // So much is left when all else has its place and the card is as narrow as it may be.
        let left = if old { 10.0 } else { 152.0 };
        let right = all.w / self.scale - if old { 68.0 } else { 234.0 };
        let (music, tools) = (BUTTONS.iter().map(|b| b.1 + b.2).sum::<f32>(), 4.0 * (TOOL.0 + TOOL.1) + 12.0 + 20.0 + 10.0 + LINE);
        let single = right - left - music - tools - 2.0 * ASIDE >= CARD.0;
        let row = if single { 0.0 } else { ROW };
        let word = !old && (single || right - left - 144.0 - 120.0 - 2.0 * ASIDE >= CARD.0);
        let left = if old || word { left } else { 66.0 };

        // The middle of a thing's row, where it begins, and how big it is.
        let at = |row: f32, x: f32, w: f32, h: f32| Rect::new(all.x + s(x), (middle + s(row) - s(h) / 2.0).round(), s(w), s(h));
        let close = all.right() - s(14.0) - s(38.0);
        let window = [(Hit::Mini, 3.0), (Hit::Minimize, 2.0), (Hit::Maximize, 1.0), (Hit::Close, 0.0)].map(|(hit, n)| (hit, Rect { x: close - n * s(38.0), ..at(-row, 0.0, 38.0, 26.0) })).to_vec();
        let window = if old { self.title_buttons() } else { window };
        let gear = if old { all.right() - s(6.0) - s(34.0) } else { window[0].1.x - s(4.0) - s(34.0) };
        let gear = Rect { x: gear, ..at(if old { 0.0 } else { -row }, 0.0, 34.0, 26.0) };
        let logo = if old { Rect::new(s(6.0), s(5.0), s(16.0), s(16.0)) } else { Rect::new(s(24.0), 0.0, s(if word { 116.0 } else { 20.0 }), all.h) };

        // The music.
        let mut x = left;
        let mut buttons = BUTTONS.map(|(hit, d, gap)| {
            let r = at(0.0, x, d, d);
            if single || !matches!(hit, Hit::Shuffle | Hit::Repeat) {
                x += d + gap;
            }
            (hit, r)
        });
        if !single {
            x += 2.0;
            (buttons[0].1, buttons[4].1) = (at(-row, x, 26.0, 25.0), at(row, x, 26.0, 25.0));
            x += 26.0;
        }

        // The tools, from the right.
        let volume = Some(at(-row, right - LINE, LINE, 24.0));
        let mut to = right - LINE - 10.0 - 20.0;
        let mut tools = vec![(Hit::Settings, gear), (Hit::Mute, at(-row, to, 20.0, 22.0))];
        to = if single { to - 12.0 } else { right };
        for hit in [Hit::Sound, Hit::Wand, Hit::Queue, Hit::Lyrics] {
            to -= TOOL.0;
            tools.push((hit, at(row, to, TOOL.0, TOOL.0)));
            to -= TOOL.1;
        }

        // What is for the song that plays: at the end of the tools, or under the window's buttons.
        let (listed, rated) = (self.now.track.as_ref().is_some_and(|t| self.is_listed(t)), self.can_rate_playing());
        let wide = TOOL.0 + if listed { TOOL.1 + TOOL.0 } else { 0.0 } + if rated { STARS.1 + 5.0 * STARS.0 } else { 0.0 };
        let from = if single { to - wide } else { all.w / self.scale - 10.0 - wide };
        let fits = if single { from - TOOL.1 - 2.0 * ASIDE - x >= CARD.0 } else { !old };
        let mut stars = None;
        if fits {
            if listed {
                tools.push((Hit::AddPlaying, at(row, from + TOOL.0 + TOOL.1, TOOL.0, TOOL.0)));
            }
            tools.push((Hit::Flows, at(row, from, TOOL.0, TOOL.0)));
            stars = rated.then(|| at(row, from + wide - 5.0 * STARS.0, 5.0 * STARS.0, 20.0));
            if single {
                to = from - 14.0;
            }
        }
        // From the left to the right, as they are seen.
        tools.reverse();
        if old {
            // There is always something between two of its buttons.
            buttons[1..4].iter_mut().for_each(|(_, r)| *r = r.inset(s(2.0), s(2.0)));
        }
        if !single {
            to = right - 128.0;
        }
        let (from, to) = (x + ASIDE, to - ASIDE);
        let wide = (to - from).min(CARD.1);
        let deck = at(0.0, from + (to - from - wide) / 2.0, wide, 54.0);
        Strip { stars, ..Strip::new(self, all, logo, word, buttons, deck, tools, volume, window) }
    }

    /// Is it in a list that playlists are made of? What only lies in an iPod's folder isn't.
    pub(super) fn is_listed(&self, t: &Track) -> bool {
        t.more.is_some() || self.home_of(t).is_none()
    }

    pub(super) fn can_rate_playing(&self) -> bool {
        self.now.track.as_ref().is_some_and(|t| self.home_of(t).is_none_or(|i| t.more.is_some() && self.why_not(&self.ipods[i].0.root).is_none()))
    }

    pub(super) fn strip_hit(&self, p: (f32, f32)) -> Hit {
        let (l, s) = (self.strip(), self.scale);
        if let Some((hit, _)) = l.buttons.iter().chain(&l.window).chain(&l.tools).find(|(_, r)| r.has(p)) {
            return *hit;
        }
        // One needn't hit them that well: what is between two belongs to one of them.
        if let Some((hit, _)) = l.tools.iter().find(|(_, r)| r.inset(-4.0 * s, -1.0 * s).has(p)) {
            return *hit;
        }
        if let Some(r) = l.stars.filter(|r| r.has(p)) {
            return Hit::Stars(((p.0 - r.x) / r.w * 5.0).clamp(0.0, 4.0) as u8 + 1);
        }
        match () {
            () if let Some(i) = self.top_at(p) => Hit::Top(i),
            () if self.links[0].has(p) => Hit::ToArtist,
            () if self.links[1].has(p) => Hit::ToAlbum,
            () if self.links[2].has(p) => Hit::Time,
            () if l.seek.inset(-4.0 * s, -3.0 * s).has(p) && self.now.track.is_some() => Hit::Seek,
            () if l.volume.is_some_and(|r| r.inset(-5.0 * s, 0.0).has(p)) => Hit::Volume,
            () if l.art.has(p) && self.now.track.is_some() => Hit::Art,
            () => Hit::Strip,
        }
    }

    /// What a button is for, if its picture alone doesn't say it.
    pub(super) fn tip_text(&self) -> Option<&'static str> {
        // In the small window there is no room for it.
        if self.held != Hit::None || self.menu.is_some() || self.mini {
            return None;
        }
        Some(match self.hover {
            Hit::Shuffle => if self.now.shuffle { t("Shuffle is on") } else { t("Shuffle") },
            Hit::Previous => t("Previous song"),
            Hit::Play => if self.now.playing { t("Pause") } else { t("Play") },
            Hit::Next => t("Next song"),
            Hit::Repeat => match self.now.repeat { Repeat::Off => t("Repeat"), Repeat::All => t("Repeats the list"), Repeat::One => t("Repeats this song") },
            Hit::Lyrics => t("Lyrics"),
            Hit::Art => if self.has_stage() { t("Close the lyrics") } else { t("Lyrics") },
            Hit::Flows | Hit::OpenFlow => if self.has_flow() { "Close Cover Flow" } else { "Cover Flow" },
            Hit::FlowClose => t("Close"),
            Hit::Queue => t("Up next"),
            Hit::AddPlaying => t("Add to playlist"),
            Hit::Wand => t("Crossfade, mono, sleep timer"),
            Hit::Sound => t("Equalizer"),
            Hit::Mute => if self.now.muted { t("Sound on") } else { t("Mute") },
            Hit::Settings => t("Settings"),
            Hit::Mini => t("Mini player"),
            Hit::Eject => t("Eject"),
            Hit::ToArtist => t("Go to artist"),
            Hit::ToAlbum => t("Go to album"),
            Hit::Time => if self.left { t("Show how long it is") } else { t("Show how much is left") },
            Hit::Rules => t("The rules of this playlist"),
            Hit::Look => if self.cards { t("As a list") } else { t("As covers") },
            Hit::Shift(0) => t("The words come sooner"),
            Hit::Shift(1) => t("As they were"),
            Hit::Shift(_) => t("The words come later"),
            Hit::StageMore => t("More"),
            Hit::ToHere if self.places().to_here.is_some_and(|r| r.w < 50.0 * self.scale) => t("Copy to this computer"),
            _ => return None,
        })
    }

    pub(super) fn paint_tip(&self, c: &mut Canvas) {
        let Some(text) = self.tip_text().filter(|_| self.is_tipped()) else { return };
        let (s, l, strip) = (self.scale, self.places(), self.strip());
        let button = match self.hover {
            Hit::Art => strip.art,
            Hit::ToArtist => self.links[0],
            Hit::ToAlbum => self.links[1],
            Hit::Time => self.links[2],
            Hit::Shift(_) | Hit::StageMore => self.stage_spot(self.hover),
            Hit::Eject => l.third.map(|t| t.1).unwrap_or_default(),
            Hit::ToHere => l.to_here.unwrap_or_default(),
            Hit::Look => l.look.unwrap_or_default(),
            Hit::OpenFlow => l.flow.unwrap_or_default(),
            Hit::FlowClose => self.flow_close(),
            Hit::Rules => l.rules.unwrap_or_default(),
            hit => strip.buttons.iter().chain(&strip.tools).chain(&strip.window).find(|b| b.0 == hit).map(|b| b.1).unwrap_or_default(),
        };
        if button.w <= 0.0 {
            return;
        }
        let font = self.font(12.5, Weight::Regular);
        let wide = c.text.width(font, text) as f32 + 20.0 * s;
        let x = (button.x + (button.w - wide) / 2.0).clamp(6.0 * s, (self.size.0 - wide - 6.0 * s).max(6.0 * s));
        let r = Rect::new(x.round(), (button.bottom() + 7.0 * s).round(), wide.round(), (27.0 * s).round());
        let k = self.motion.at(Thing::Tip, 1.0);
        if self.look.is_classic() {
            c.fill(r, rgb(255, 255, 225));
            c.outline(r, 0.0, self.look.text);
            c.text(font, text, r, self.look.text, Align::Centre);
            return;
        }
        c.veiled(r, k, 0.0, |c| {
            c.round(r, 6.0 * s, self.look.field);
            c.outline(r, 6.0 * s, if self.look.is_cyber() { self.look.frame } else { self.look.thumb });
            if self.look.is_cyber() {
                c.fill(Rect::new(r.x, r.y + 6.0 * s, (2.0 * s).round(), r.h - 6.0 * s), self.look.accent);
            }
            c.text(font, text, r, self.look.text, Align::Centre);
        });
    }

    /// What is behind a button when it is open, or when the mouse is on it.
    fn chip(&self, c: &mut Canvas, hit: Hit, r: Rect, open: bool) {
        let (s, warm, pressed) = (self.scale, self.warm(hit), self.pressed(hit));
        let r = r.inset(pressed * s, pressed * s);
        // The two round ones beside the big button.
        let radius = if matches!(hit, Hit::Previous | Hit::Next) && !self.look.is_cyber() { r.w / 2.0 } else { 8.0 * s };
        if open {
            c.round(r, radius, self.look.accent.alpha(0.18 + 0.08 * warm));
        } else if warm > 0.0 && hit != Hit::Mute {
            c.round(r, radius, self.look.hover.alpha(warm));
        }
    }

    /// The picture of a tool. Each is made for a field of 24 by 24, the loudspeaker for one of 20 by 22.
    fn sign_of(&self, c: &mut Canvas, hit: Hit, r: Rect, color: Color, lit: Color) {
        let k = self.scale * (1.0 - 0.1 * self.pressed(hit));
        let (w, h) = if hit == Hit::Mute { (20.0, 22.0) } else { (TOOL.0, TOOL.0) };
        let (x, y) = (r.x + (r.w - w * k) / 2.0, r.y + (r.h - h * k) / 2.0);
        let p = |(px, py): (f32, f32)| (x + px * k, y + py * k);
        let line = |c: &mut Canvas, points: &[(f32, f32)], wide: f32, color| c.line(&points.iter().map(|q| p(*q)).collect::<Vec<_>>(), wide * k, color);
        let spark = |c: &mut Canvas, (x, y): (f32, f32), far: f32, near: f32, color| {
            c.shape_of(&[(0.0, -far), (near, -near), (far, 0.0), (near, near), (0.0, far), (-near, near), (-far, 0.0), (-near, -near)].map(|(a, b)| p((x + a, y + b))), color);
        };
        match hit {
            Hit::Lyrics => {
                c.ring_of(Rect::new(p((4.0, 0.0)).0, p((0.0, 4.0)).1, 16.0 * k, 12.0 * k), 4.0 * k, 1.5 * k, color);
                // What hangs at it covers its edge there.
                c.shape_of(&[p((8.4, 15.2)), p((7.0, 19.0)), p((11.6, 15.2))], self.look.card);
                line(c, &[(8.0, 16.0), (7.0, 19.0), (12.0, 16.0)], 1.5, color);
                line(c, &[(7.0, 8.0), (15.0, 8.0)], 1.6, lit);
                line(c, &[(7.0, 11.0), (17.0, 11.0)], 1.4, color);
            }
            Hit::Queue => [(8.0, 18.0), (12.0, 18.0), (16.0, 12.0)].into_iter().for_each(|(y, to)| line(c, &[(6.0, y), (to, y)], 2.0, color)),
            Hit::AddPlaying => {
                [8.0, 12.0, 16.0].into_iter().for_each(|y| line(c, &[(5.0, y), (11.0, y)], 2.0, color));
                line(c, &[(16.0, 12.0), (16.0, 20.0)], 2.0, color);
                line(c, &[(12.0, 16.0), (20.0, 16.0)], 2.0, color);
            }
            Hit::Wand => {
                line(c, &[(6.5, 17.5), (13.3, 10.2)], 2.4, color);
                spark(c, (15.5, 8.0), 4.6, 1.5, color);
                spark(c, (8.5, 6.5), 2.4, 0.8, color.alpha(0.67));
            }
            Hit::Sound => {
                for (x, y) in [(7.0, 13.0), (12.0, 9.0), (17.0, 15.0)] {
                    line(c, &[(x, 6.0), (x, 18.0)], 2.0, color);
                    let (x, y) = p((x, y));
                    c.circle(x, y, 2.6 * k, color);
                }
            }
            Hit::Mute => {
                c.shape_of(&[(0.0, 8.0), (5.0, 8.0), (10.0, 4.0), (10.0, 18.0), (5.0, 14.0), (0.0, 14.0)].map(p), color);
                if self.now.muted || self.now.volume == 0.0 {
                    line(c, &[(13.0, 6.0), (19.0, 16.0)], 1.6, color);
                    line(c, &[(19.0, 6.0), (13.0, 16.0)], 1.6, color);
                } else {
                    // Parts of two ovals, higher than wide.
                    for (middle, wide, high, most) in [(13.0, 4.0, 5.0, 55.0f32), (15.0, 6.0, 8.0, 50.0)] {
                        let points: Vec<_> = (-8..=8).map(|i| (i as f32 / 8.0 * most).to_radians()).map(|a| (middle + wide * a.cos(), 11.0 + high * a.sin())).collect();
                        line(c, &points, 1.6, color);
                    }
                }
            }
            Hit::Flows => c.icon(Icon::Flow, r, 25.0 * k, color),
            _ => c.icon(Icon::Gear, r, 16.0 * k, color),
        }
    }

    /// The five stars of the song that plays; under the mouse those that it could have.
    pub(super) fn paint_rated(&self, c: &mut Canvas, r: Rect) {
        let Some(track) = &self.now.track else { return };
        let (s, n) = (self.scale, self.stars_of(track));
        let over = if let Hit::Stars(n) = self.hover { n } else { 0 };
        let old = self.look.is_classic();
        let one = r.w / 5.0;
        // A line between the two buttons and what the song is worth.
        let line = Rect::new((r.x - 7.0 * s).round(), r.y + 3.0 * s, s.round().max(1.0), r.h - 6.0 * s);
        c.fill(line, if old { self.look.faint } else { WHITE.alpha(0.12) });
        for k in 0..5u8 {
            let cell = Rect::new(r.x + k as f32 * one, r.y, one, r.h);
            let on = if over > 0 { over > k } else { n > k };
            if old {
                c.icon(Icon::Star, cell, 11.0 * s, if on { self.look.accent } else { mix(self.look.card, self.look.edge, 0.5) });
                continue;
            }
            let points: [(f32, f32); 10] = std::array::from_fn(|i| {
                let (angle, far) = (i as f32 * std::f32::consts::PI / 5.0, if i % 2 == 0 { 6.6 } else { 2.8 } * s);
                (cell.x + one / 2.0 + far * angle.sin(), cell.y + r.h / 2.0 - far * angle.cos())
            });
            if on {
                c.shape_of(&points, if over > 0 { self.look.bright } else { self.look.accent });
            } else {
                let around: Vec<_> = points.iter().chain(&points[..2]).copied().collect();
                c.line(&around, 1.3 * s, self.look.faint.alpha(if over > 0 { 0.6 } else { 0.45 }));
            }
        }
    }

    /// It is painted alone when only the time has moved.
    pub fn paint_strip(&mut self, c: &mut Canvas) {
        if self.look.is_classic() {
            return self.paint_old_strip(c);
        }
        let l = self.strip();
        let s = self.scale;
        c.shape = self.look.shape();
        c.shade(l.all, self.look.ground(self.scale));
        if self.logo_picture.is_none() {
            self.logo_picture = picture(&self.logo, (20.0 * s).round() as u32, Shape::Round, 0.0);
        }
        if let Some(logo) = self.logo_picture.as_ref().filter(|_| !self.mini) {
            c.image(logo, l.logo.x, (l.all.h - logo.height() as f32) / 2.0, 1.0);
        }
        if l.word {
            c.text(self.font(20.0, Weight::Semibold), "Mixtape", Rect::new(l.logo.x + 32.0 * s, 0.0, l.logo.w - 32.0 * s, l.all.h), self.look.text, Align::Left);
        }
        for (hit, r) in l.buttons {
            let (icon, size, on) = match hit {
                Hit::Shuffle => (Icon::Shuffle, 15.0, self.now.shuffle),
                Hit::Previous => (Icon::Previous, 16.0, false),
                Hit::Play => {
                    self.paint_play(c, hit, r);
                    continue;
                }
                Hit::Next => (Icon::Next, 16.0, false),
                _ => (if self.now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, 15.0, self.now.repeat != Repeat::Off),
            };
            self.chip(c, hit, r, false);
            let color = if on { self.look.accent } else { mix(self.look.subtle, self.look.text, self.warm(hit)) };
            c.icon(icon, r, size * (1.0 - 0.1 * self.pressed(hit)) * s, color);
        }
        self.paint_deck(c, &l);
        for (hit, r) in l.tools {
            let (open, on) = self.tool_is(hit);
            self.chip(c, hit, r, open);
            let warm = self.warm(hit);
            let color = match () {
                () if open => self.look.bright,
                () if hit == Hit::Mute && on => self.look.faint,
                () if on => self.look.accent,
                () if hit == Hit::Settings => mix(rgb(205, 210, 214), self.look.text, warm),
                () => mix(self.look.subtle, self.look.text, warm),
            };
            self.sign_of(c, hit, r, color, mix(mix(color, self.look.accent, 0.6), self.look.accent, warm));
        }
        if let Some(r) = l.stars {
            self.paint_rated(c, r);
        }
        if let Some(r) = l.volume {
            self.slider(c, r, if self.now.muted { 0.0 } else { self.now.volume }, 5.0 + self.warm(Hit::Volume) * 1.5, self.look.accent);
        }
        for (hit, r) in l.window {
            let warm = self.warm(hit);
            let color = rgb(218, 222, 226);
            let (icon, back, color) = match hit {
                Hit::Mini => (Icon::Mini, WHITE.alpha(0.14 * warm), color),
                Hit::Minimize => (Icon::Minimize, WHITE.alpha(0.14 * warm), color),
                Hit::Maximize => (if self.maximized { Icon::Restore } else { Icon::Maximize }, WHITE.alpha(0.14 * warm), color),
                _ => (Icon::Shut, rgb(232, 17, 35).alpha(warm), mix(color, WHITE, warm)),
            };
            if warm > 0.0 {
                let less = if self.mini { 4.0 } else { 2.5 };
                c.round(r.inset(less * s, less * s), 7.0 * s, back);
            }
            c.sign(icon, r, WINDOW * if self.mini { 0.91 } else { 1.0 } * s, color);
        }
    }

    /// Is what it opens open, and does what is behind it do something?
    pub(super) fn tool_is(&self, hit: Hit) -> (bool, bool) {
        let sound = &self.sound;
        match hit {
            Hit::Lyrics => (self.has_stage(), false),
            Hit::Flows => (self.has_flow(), false),
            Hit::Queue => (self.flyout == Some(Flyout::Queue) || self.has_side(), !self.waiting.is_empty()),
            Hit::Wand => (self.flyout == Some(Flyout::Wand), sound.fade || sound.even || sound.mono || self.sleeps.is_some()),
            Hit::Sound => (self.flyout == Some(Flyout::Sound), sound.eq),
            Hit::Mute => (false, self.now.muted || self.now.volume == 0.0),
            Hit::Settings => (self.prefs.is_some(), false),
            _ => (false, false),
        }
    }

    /// The big round button: one picture goes while the other comes.
    pub(super) fn paint_play(&self, c: &mut Canvas, hit: Hit, r: Rect) {
        let (s, warm, pressed) = (self.scale, self.warm(hit), self.pressed(hit));
        if self.look.is_cyber() {
            let color = if self.now.track.is_some() { self.look.tag } else { self.look.hover };
            c.round(r.inset(pressed * 1.5 * s, pressed * 1.5 * s), 9.0 * s, mix(color, WHITE, 0.25 * warm));
        } else {
            c.circle(r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 2.0 - pressed * 1.5 * s, mix(self.look.accent, self.look.bright, warm));
        }
        let sign = if self.look.is_cyber() && self.now.track.is_none() { self.look.subtle } else { self.look.on_accent };
        let k = self.motion.at(Thing::Plays, self.now.playing as u8 as f32);
        let (x, y, big) = (r.x + r.w / 2.0, r.y + r.h / 2.0, (1.0 - 0.1 * pressed) * s);
        if k < 1.0 {
            // A triangle's middle is not the middle of its box.
            let z = big * (1.0 - 0.3 * k);
            c.shape_of(&[(-5.0, -6.5), (8.0, 0.0), (-5.0, 6.5)].map(|(a, b)| (x + a * z, y + b * z)), sign.alpha(1.0 - k));
        }
        if k > 0.0 {
            let z = big * (0.7 + 0.3 * k);
            for left in [-5.25, 1.75] {
                c.shape_of(&[(left, -6.5), (left + 3.5, -6.5), (left + 3.5, 6.5), (left, 6.5)].map(|(a, b)| (x + a * z, y + b * z)), sign.alpha(k));
            }
        }
    }

    pub(super) fn paint_deck(&mut self, c: &mut Canvas, l: &Strip) {
        let (s, d) = (self.scale, l.deck);
        let old = self.look.is_classic();
        if old {
            self.hollow(c, d);
        } else {
            c.round(d, 9.0 * s, self.look.deck);
            c.outline(d, 9.0 * s, self.look.border);
        }
        self.paint_art(c);
        self.links = Default::default();
        // In the small window there is no other place for a message.
        if let Some((message, since)) = self.message.as_ref().filter(|_| self.mini) {
            let (font, k) = (self.font(12.5, Weight::Regular), self.message_shows(*since));
            let mut lines = stage::wrap(c, font, message, l.seek.w);
            if lines.len() > 2 {
                let rest = lines.split_off(1).join(" ");
                lines.push(rest);
            }
            let top = d.y + (d.h - lines.len() as f32 * 18.0 * s) / 2.0;
            for (i, line) in lines.iter().enumerate() {
                c.text(font, line, Rect::new(l.seek.x, top + i as f32 * 18.0 * s, l.seek.w, 18.0 * s), self.look.text.alpha(k), Align::Left);
            }
            return;
        }
        let (title, second) = match &self.now.track {
            Some(t) => (t.title.as_str(), [t.artist.as_str(), t.album.as_str()]),
            None => (t("Nothing playing"), [t("Pick a song to start"), ""]),
        };
        let is_link = self.now.track.is_some() && !self.mini;
        let mut links = [Rect::default(); 3];
        let at = self.seeking.unwrap_or(self.now.at);
        let small = self.font(12.0, Weight::Regular);
        let mut wide = 0.0;
        if old {
            let r = self.clock_box(d);
            self.paint_clock(c, r, at);
            (links[2], wide) = (r, r.w + 4.0 * s);
        } else if self.now.track.is_some() && d.w >= 230.0 * s {
            // Where it is, and under that how long it is or how much is left.
            let end = if self.left { format!("-{}", clock((self.now.seconds - at).max(0.0))) } else { clock(self.now.seconds) };
            let font = self.font(11.0, Weight::Regular);
            let r = Rect::new(d.right() - 74.0 * s, d.y + 8.0 * s, 60.0 * s, 17.0 * s);
            let first = c.text(font, &clock(at), r, self.look.subtle, Align::Right);
            let r = Rect::new(r.x, d.y + 25.0 * s, r.w, 15.0 * s);
            let second = c.text(font, &end, r, mix(self.look.faint, self.look.text, self.warm(Hit::Time)), Align::Right);
            wide = first.max(second).max(26.0 * s);
            links[2] = Rect::new(r.right() - wide, d.y + 8.0 * s, wide, 32.0 * s);
            wide += 8.0 * s;
        }
        // The letters begin a little further in than the line under them.
        let x = l.seek.x + 3.0 * s;
        let k = self.motion.at(Thing::Title, 1.0);
        let rise = 7.0 * (1.0 - k) * s;
        let line = Rect::new(x, d.y + 7.0 * s + rise, l.seek.right() - wide - x, 19.0 * s);
        if self.look.is_cyber() && k < 1.0 {
            // As on a screen that loses its hold for a moment: red at one side, cyan at the other.
            let step = (k * 6.0) as usize;
            let aside = [3.0, -2.0, 2.0, -1.0, 1.0, 0.0][step.min(5)] * s;
            for (by, color) in [(aside, self.look.bad), (-aside, self.look.accent)] {
                c.text(self.font(14.0, Weight::Semibold), title, Rect::new(line.x + by, line.y - rise, line.w, line.h), color.alpha(0.55), Align::Left);
            }
        }
        c.text(self.font(14.0, Weight::Semibold), title, line, self.look.text.alpha(k), Align::Left);
        let mut at_x = x;
        for (i, (text, hit)) in second.into_iter().zip([Hit::ToArtist, Hit::ToAlbum]).enumerate().filter(|(_, (text, _))| !text.is_empty()) {
            let line = Rect::new(at_x, d.y + 24.0 * s + rise, l.seek.right() - wide - at_x, 17.0 * s);
            if line.w < 24.0 * s {
                break;
            }
            let warm = self.warm(hit);
            let done = c.text(small, text, line, mix(self.look.subtle, self.look.text, warm).alpha(k), Align::Left);
            links[i] = Rect::new(at_x, d.y + 25.0 * s, done, 16.0 * s);
            if warm > 0.0 {
                c.fill(Rect::new(at_x, (line.y + 15.0 * s).round(), done, s.round().max(1.0)), self.look.text.alpha(0.6 * warm * k));
            }
            at_x += done;
            if i == 0 && !second[1].is_empty() {
                // Three letters of an album say less than none.
                if l.seek.right() - wide - at_x < 58.0 * s {
                    break;
                }
                at_x += c.text(small, if old { "  ·  " } else { "  •  " }, Rect::new(at_x, line.y, (l.seek.right() - wide - at_x).max(0.0), line.h), self.look.subtle.alpha(k), Align::Left);
            }
        }
        if is_link {
            self.links = links;
        }
        let part = if self.now.seconds > 0.0 { (at / self.now.seconds).clamp(0.0, 1.0) as f32 } else { 0.0 };
        if old {
            return self.old_slider(c, l.seek, part, self.now.track.is_some());
        }
        self.slider(c, l.seek, part, 5.0 * self.warm(Hit::Seek), self.look.tint);
    }

    /// The song's picture, with bars that move with the music. Painted alone when only they have moved. Where it is.
    pub fn paint_art(&mut self, c: &mut Canvas) -> Rect {
        c.shape = self.look.shape();
        self.make_pictures();
        let (s, r) = (self.scale, self.strip().art);
        c.fill(r, self.look.deck);
        let k = self.motion.at(Thing::Cover, 1.0);
        for (pictures, k) in [(&self.old_pictures, 1.0 - k), (&self.pictures, k)] {
            match pictures {
                _ if k <= 0.0 => {}
                Some((small, _)) => c.image(small, r.x, r.y, k),
                None if self.look.is_classic() => self.no_cover(c, r),
                None => {
                    c.round(r, 5.0 * s, self.look.panel.alpha(k));
                    c.icon(Icon::Note, r, 22.0 * s, self.look.faint.alpha(k));
                }
            }
        }
        self.deeper(c, r);
        let shows = self.motion.at(Thing::Plays, self.now.playing as u8 as f32);
        if shows > 0.0 && !self.motion.calm && self.now.track.is_some() {
            self.paint_bars(c, r, 5.0, shows);
        }
        r
    }

    fn paint_bars(&self, c: &mut Canvas, r: Rect, radius: f32, k: f32) {
        let s = self.scale;
        // It gets darker towards the lower edge, or white bars on a white picture wouldn't be seen.
        let (dark, radius) = ((24.0 * s).round(), radius * s);
        for i in 0..dark as usize {
            let up = dark - 1.0 - i as f32;
            let round = if up < radius { radius - (radius * radius - (radius - up).powi(2)).max(0.0).sqrt() } else { 0.0 };
            c.fill(Rect::new(r.x + round, r.bottom() - dark + i as f32, r.w - 2.0 * round, 1.0), rgb(0, 0, 0).alpha(0.5 * k * i as f32 / dark));
        }
        let (wide, gap) = ((3.0 * s).round(), (2.0 * s).round());
        let (left, low) = (r.right() - (6.0 * s).round() - 4.0 * wide - 3.0 * gap, r.bottom() - (6.0 * s).round());
        for (i, ((speed, from), bar)) in SWAY.iter().zip(self.bars).enumerate() {
            let sways = 0.18 + 0.14 * (0.5 + 0.5 * (self.phase * speed + from).sin());
            let high = (16.0 * s * sways.max(bar).clamp(0.12, 1.0)).max(1.0);
            c.round(Rect::new(left + i as f32 * (wide + gap), low - high, wide, high), 1.0 * s, mix(self.look.tint, WHITE, 0.12).alpha(k));
        }
    }

    /// The music as it is now, from low to high, and the time since the last time.
    pub fn hear(&mut self, bars: [f32; 4], passed: Duration) {
        let steps = (passed.as_secs_f32() / 0.03).clamp(0.2, 4.0);
        self.phase = (self.phase + 0.22 * steps) % (1000.0 * std::f32::consts::TAU);
        for (at, to) in self.bars.iter_mut().zip(bars) {
            // Quickly up, slowly down.
            let part: f32 = if to > *at { 0.5 } else { 0.16 };
            *at += (to - *at) * (1.0 - (1.0 - part).powf(steps));
        }
    }

    pub(super) fn slider(&self, c: &mut Canvas, r: Rect, part: f32, knob: f32, color: Color) {
        let s = self.scale;
        if self.look.is_classic() {
            return self.old_slider(c, r, part, true);
        }
        let h = (3.0 * s).round();
        let line = Rect::new(r.x, (r.y + (r.h - h) / 2.0).round(), r.w, h);
        c.round(line, h / 2.0, self.look.groove);
        c.round(Rect::new(line.x, line.y, r.w * part, h), h / 2.0, color);
        if knob > 0.3 {
            c.circle(line.x + r.w * part, line.y + h / 2.0, knob * s, rgb(255, 255, 255));
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
