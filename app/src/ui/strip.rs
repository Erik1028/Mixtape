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
    /// Lyrics, queue, wand, equalizer, loudspeaker, settings, small window; or as many of them as there are.
    pub tools: Vec<(Hit, Rect)>,
    pub volume: Option<Rect>,
    pub window: Vec<(Hit, Rect)>,
}

/// The five buttons for the music, by how big they are.
pub(super) fn transport(mut place: impl FnMut(f32) -> Rect) -> [(Hit, Rect); 5] {
    [(Hit::Shuffle, 32.0), (Hit::Previous, 34.0), (Hit::Play, 40.0), (Hit::Next, 34.0), (Hit::Repeat, 32.0)].map(|(hit, d)| (hit, place(d)))
}

impl Strip {
    #[allow(clippy::too_many_arguments)]
    pub fn new(ui: &Ui, all: Rect, logo: Rect, word: bool, buttons: [(Hit, Rect); 5], deck: Rect, tools: Vec<(Hit, Rect)>, volume: Option<Rect>, window: Vec<(Hit, Rect)>) -> Strip {
        let s = |v: f32| (v * ui.scale).round();
        let art = Rect::new(deck.x + s(6.0), deck.y + s(6.0), s(44.0), s(44.0));
        let seek = Rect::new(deck.x + s(62.0), deck.bottom() - s(15.0), deck.w - s(76.0), s(14.0));
        Strip { all, logo, word, buttons, deck, art, seek, tools, volume, window }
    }

    pub fn tool(&self, hit: Hit) -> Rect {
        self.tools.iter().find(|t| t.0 == hit).map(|t| t.1).unwrap_or_default()
    }
}

impl Ui {
    pub(super) fn strip(&self) -> Strip {
        if self.mini {
            return self.mini_strip();
        }
        let s = |v: f32| (v * self.scale).round();
        let old = self.look.is_classic();
        let all = if old { self.old_strip() } else { Rect::new(0.0, 0.0, self.size.0, s(STRIP)) };
        let middle = all.y + all.h / 2.0;
        let square = |x: f32, d: f32| Rect::new(x, (middle - s(d) / 2.0).round(), s(d), s(d));
        let close = all.w - s(14.0) - s(38.0);
        let window = [(Hit::Mini, 3.0), (Hit::Minimize, 2.0), (Hit::Maximize, 1.0), (Hit::Close, 0.0)].map(|(hit, n)| (hit, Rect::new(close - n * s(38.0), (middle - s(26.0) / 2.0).round(), s(38.0), s(26.0)))).to_vec();
        let window = if old { self.title_buttons() } else { window };
        // The song needs its room most; then the volume, then the name.
        let (word, volume) = match () {
            () if all.w >= s(1060.0) => (true, true),
            () if all.w >= s(980.0) => (false, true),
            () => (false, false),
        };
        let (word, logo) = if old { (false, Rect::new(s(6.0), s(5.0), s(16.0), s(16.0))) } else { (word, Rect::new(s(24.0), 0.0, s(if word { 116.0 } else { 22.0 }), all.h)) };
        let mut x = if old { all.x + s(6.0) } else { logo.right() + s(12.0) };
        let mut buttons = transport(|d| {
            let r = square(x, d);
            x += r.w + s(3.0);
            r
        });
        let mut right = if old { all.right() - s(6.0) } else { window[0].1.x - s(4.0) };
        let mut slider = None;
        let mut tools = [Hit::Settings, Hit::Mute, Hit::Sound, Hit::Wand, Hit::Queue, Hit::Flows, Hit::Lyrics].into_iter().filter(|hit| *hit != Hit::Flows || all.w >= s(1160.0)).map(|hit| {
            if hit == Hit::Mute {
                right -= s(8.0);
                if volume {
                    slider = Some(Rect::new(right - s(84.0), middle - s(12.0), s(84.0), s(24.0)));
                    right -= s(90.0);
                }
            }
            let wide = if hit == Hit::Settings && !old { 34.0 } else { 32.0 };
            right -= s(wide);
            let r = if wide == 34.0 { Rect::new(right, window[0].1.y, s(wide), window[0].1.h) } else { square(right, wide) };
            right -= s(1.0);
            (hit, r)
        }).collect::<Vec<_>>();
        tools.reverse();
        if old {
            // There is always something between two buttons.
            buttons.iter_mut().chain(&mut tools).for_each(|(_, r)| *r = r.inset(s(3.0), s(3.0)));
        }
        let (left, right) = (x + s(13.0), right - s(13.0));
        let wide = (right - left).min(s(620.0));
        let deck = if old { s(5.0) } else { s(11.0) };
        let deck = Rect::new(((left + right - wide) / 2.0).round(), all.y + deck, wide, all.h - 2.0 * deck);
        Strip::new(self, all, logo, word, buttons, deck, tools, slider, window)
    }

    pub(super) fn strip_hit(&self, p: (f32, f32)) -> Hit {
        let (l, s) = (self.strip(), self.scale);
        if let Some((hit, _)) = l.buttons.iter().chain(&l.window).chain(&l.tools).find(|(_, r)| r.has(p)) {
            return *hit;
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

    /// A button that is only a picture.
    fn tool(&self, c: &mut Canvas, hit: Hit, r: Rect, (icon, size, color, open): (Icon, f32, Color, bool)) {
        let (s, warm, pressed) = (self.scale, self.warm(hit), self.pressed(hit));
        let chip = r.inset(pressed * s, pressed * s);
        if open {
            c.round(chip, 8.0 * s, self.look.accent.alpha(0.18 + 0.08 * warm));
        } else if warm > 0.0 {
            c.round(chip, 8.0 * s, self.look.hover.alpha(warm));
        }
        let color = if open { self.look.bright } else if color == self.look.subtle { mix(self.look.subtle, self.look.text, warm) } else { color };
        c.icon(icon, r, size * (1.0 - 0.1 * pressed) * s, color);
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
            c.text(self.font(20.0, Weight::Semibold), "Mixtape", Rect::new(l.logo.x + 28.0 * s, 0.0, l.logo.w - 28.0 * s, l.all.h), self.look.text, Align::Left);
        }
        for (hit, r) in l.buttons {
            let (icon, on) = match hit {
                Hit::Shuffle => (Icon::Shuffle, Some(self.now.shuffle)),
                Hit::Previous => (Icon::Previous, None),
                Hit::Play => {
                    self.paint_play(c, hit, r);
                    continue;
                }
                Hit::Next => (Icon::Next, None),
                _ => (if self.now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, Some(self.now.repeat != Repeat::Off)),
            };
            self.tool(c, hit, r, (icon, 15.0, on.map_or(self.look.subtle, |on| if on { self.look.bright } else { self.look.faint }), false));
        }
        self.paint_deck(c, &l);
        let quiet = self.now.muted || self.now.volume == 0.0;
        for (hit, r) in l.tools {
            let lit = |on: bool| if on { self.look.bright } else { self.look.subtle };
            let look = match hit {
                Hit::Lyrics => (Icon::Lyrics, 17.0, self.look.subtle, self.has_stage()),
                Hit::Flows => (Icon::Flow, 17.0, self.look.subtle, self.has_flow()),
                Hit::Queue => (Icon::Queue, 16.0, lit(!self.waiting.is_empty()), self.flyout == Some(Flyout::Queue) || self.has_side()),
                Hit::Wand => (Icon::Wand, 16.0, lit(self.sound.fade || self.sound.even || self.sound.mono || self.sleeps.is_some()), self.flyout == Some(Flyout::Wand)),
                Hit::Sound => (Icon::Sound, 16.0, lit(self.sound.eq), self.flyout == Some(Flyout::Sound)),
                Hit::Mute => (if quiet { Icon::Muted } else { Icon::Speaker }, 17.0, if quiet { self.look.faint } else { self.look.subtle }, false),
                _ => (Icon::Gear, 16.0, mix(rgb(205, 210, 214), self.look.text, self.warm(hit)), self.prefs.is_some()),
            };
            self.tool(c, hit, r, look);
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
        // A triangle's middle is not the middle of its box.
        for (icon, k, r) in [(Icon::Play, 1.0 - k, Rect::new(r.x + 0.8 * s, r.y, r.w, r.h)), (Icon::Pause, k, r)] {
            if k > 0.0 {
                c.icon(icon, r, 16.0 * (0.7 + 0.3 * k) * (1.0 - 0.1 * pressed) * s, sign.alpha(k));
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
        let small = self.font(12.5, Weight::Regular);
        let mut wide = 0.0;
        if old {
            let r = self.clock_box(d);
            self.paint_clock(c, r, at);
            (links[2], wide) = (r, r.w + 4.0 * s);
        } else if self.now.track.is_some() {
            // In a narrow window the title needs the room more than the song's length does.
            let end = if self.left { format!("-{}", clock((self.now.seconds - at).max(0.0))) } else { clock(self.now.seconds) };
            let time = match () {
                () if d.w >= 250.0 * s => format!("{} / {end}", clock(at)),
                () if self.left => end,
                () => clock(at),
            };
            let r = Rect::new(d.right() - 124.0 * s, d.y + 5.0 * s, 110.0 * s, 20.0 * s);
            wide = c.text(small, &time, r, mix(self.look.subtle, self.look.text, self.warm(Hit::Time)), Align::Right);
            links[2] = Rect::new(r.right() - wide, r.y, wide, r.h);
            wide += 14.0 * s;
        }
        let x = l.seek.x;
        let k = self.motion.at(Thing::Title, 1.0);
        let rise = 7.0 * (1.0 - k) * s;
        let line = Rect::new(x, d.y + 5.0 * s + rise, l.seek.w - wide, 20.0 * s);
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
            let line = Rect::new(at_x, d.y + 23.0 * s + rise, l.seek.right() - at_x, 18.0 * s);
            if line.w < 24.0 * s {
                break;
            }
            let warm = self.warm(hit);
            let done = c.text(small, text, line, mix(self.look.subtle, self.look.text, warm).alpha(k), Align::Left);
            links[i] = Rect::new(at_x, d.y + 22.0 * s, done, 17.0 * s);
            if warm > 0.0 {
                c.fill(Rect::new(at_x, (line.y + 16.0 * s).round(), done, s.round().max(1.0)), self.look.text.alpha(0.6 * warm * k));
            }
            at_x += done;
            if i == 0 && !second[1].is_empty() {
                at_x += c.text(small, "  ·  ", Rect::new(at_x, line.y, (l.seek.right() - at_x).max(0.0), line.h), self.look.subtle.alpha(k), Align::Left);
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
