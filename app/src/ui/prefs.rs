//! The settings: a few pages over the window. What is changed there counts at once.

use super::*;
use crate::discord::State;
use crate::draw::Icon::{Info, Keys, Palette};
use crate::phone::{PORT, SCAN};
use crate::look::BLACK;
use crate::words::is_hungarian;
use qrcodegen::{QrCode, QrCodeEcc};

pub(super) const PAGES: [(&str, Icon); 7] = [("Music", Icon::Note), ("Appearance", Palette), ("iPod", Icon::Ipod), ("Internet", Icon::Globe), ("Phone", Icon::Phone), ("Keys", Keys), ("About", Info)];
const MUSIC: u8 = 0;
pub(super) const LOOKS: u8 = 1;
const IPOD: u8 = 2;
pub(super) const NET: u8 = 3;
pub(super) const PHONE: u8 = 4;
pub(super) const HELP: u8 = 5;
pub(super) const ABOUT: u8 = 6;

const KEYS: [(&str, &str); 14] = [
    ("Space", "Play or pause"),
    ("← →", "5 seconds back or on"),
    ("Ctrl + ← →", "The song before, the next one"),
    ("↑ ↓", "Choose in the list"),
    ("Enter", "Play it, or open it"),
    ("Esc", "Back, or close what is open"),
    ("Letters", "Search"),
    ("Ctrl + F", "Search, too"),
    ("F2", "Edit info, or rename"),
    ("Delete\u{4}key", "Out of the playlist, or off the iPod"),
    ("Shift + F10", "The menu of the right button"),
    ("Double click", "On the top: the whole screen"),
    ("The wheel", "On the loudspeaker: louder"),
    ("Media keys", "Work everywhere"),
];

/// One thing that can be set, or be read there.
struct Pref {
    name: String,
    note: String,
    warns: bool,
    does: Does,
}

#[derive(Clone, Copy)]
enum Does {
    Nothing,
    Button(Hit, &'static str),
    Switch(Hit),
    /// English or Hungarian.
    Language,
}

type Button = (Hit, Rect);

/// So high is what a phone needs: the picture for its camera, the address and the code.
const CARD: f32 = 208.0;

pub(super) struct Sheet {
    all: Rect,
    pub close: Rect,
    pages: [Rect; 7],
    /// Right of the pages' names, under the title.
    pub body: Rect,
}

fn pref(name: impl Into<String>, note: impl Into<String>, does: Does) -> Pref {
    Pref { name: name.into(), note: note.into(), warns: false, does }
}

impl Ui {
    pub(super) fn sheet(&self) -> Sheet {
        let s = |v: f32| (v * self.scale).round();
        let (w, h) = (s(780.0).min(self.size.0 - s(40.0)), s(440.0).min(self.size.1 - s(24.0)));
        let all = Rect::new(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), w, h);
        let pages = std::array::from_fn(|i| Rect::new(all.x + s(12.0), all.y + s(58.0) + i as f32 * s(36.0), s(168.0), s(32.0)));
        let left = all.x + s(192.0) + s(24.0);
        let body = Rect::new(left, all.y + s(58.0), all.right() - s(24.0) - left, all.h - s(70.0));
        let close = if self.look.is_classic() { self.close_box(all) } else { Rect::new(all.right() - s(46.0), all.y + s(12.0), s(34.0), s(34.0)) };
        Sheet { all, close, pages, body }
    }

    fn prefs_on(&self, page: u8) -> Vec<Pref> {
        match page {
            MUSIC => {
                let folder = self.folders.first();
                let [songs, albums, artists] = self.here.counts;
                let read = match self.scanning {
                    Some((n, of)) if of > 0 => say!("Reading, {} of {}…", n, of),
                    Some(_) => t("Reading…").into(),
                    None => format!("{}, {}, {}", count(songs, "song"), count(albums, "album"), count(artists, "artist")),
                };
                let path = folder.map_or(t("None yet. Everything in it is shown, folders in it too.").into(), |f| f.display().to_string());
                let path = match self.folders.len() {
                    0 | 1 => path,
                    n => say!("{}  and {} more", path, n - 1),
                };
                vec![
                    pref(if self.folders.len() > 1 { t("Music folders") } else { t("Music folder") }, path, Does::Button(Hit::Folder, if folder.is_some() { t("Change…") } else { t("Choose…") })),
                    pref(t("Songs"), read, if folder.is_some() { Does::Button(Hit::Rescan, t("Read again")) } else { Does::Nothing }),
                    pref(t("Covers in the lists"), t("Off: lower rows, so more of them fit into the window."), Does::Switch(Hit::Covers)),
                    pref(t("Language"), t("English or Hungarian."), Does::Language),
                ]
            }
            NET => {
                let d = &self.discord;
                let (note, warns) = match self.discord_is {
                    _ if d.id.is_empty() => (t("Make a free application at discord.com/developers and put its number here. Its name is what Discord shows.").into(), d.on),
                    State::Refused if d.on => (say!("{}: Discord doesn't know this number.", d.id), true),
                    State::Connected if d.on => (say!("{}. Connected to Discord.", d.id), false),
                    State::Looking if d.on => (say!("{}. Discord isn't running now.", d.id), false),
                    _ => (d.id.clone(), false),
                };
                vec![
                    pref(t("Lyrics"), t("For songs that have none of their own. The artist, the title and the length go to lrclib.net, nothing else."), Does::Switch(Hit::WordsOn)),
                    pref(t("Missing covers"), t("Apple's music search and the Cover Art Archive are asked, with the artist and the album. What isn't clearly the same isn't used."), Does::Switch(Hit::FindCovers)),
                    pref(t("Show on Discord"), t("The song that plays, its artist and how far it is, to those who see your profile."), Does::Switch(Hit::OnDiscord)),
                    Pref { warns, ..pref(t("Discord application"), note, Does::Button(Hit::DiscordId, if d.id.is_empty() { t("Enter…") } else { t("Change…") })) },
                    pref(t("The cover on Discord"), t("Discord shows only pictures from the internet: so it is looked for as the missing ones are."), Does::Switch(Hit::DiscordCover)),
                ]
            }
            IPOD => {
                let ipod = |(i, _): &(Arc<Ipod>, Shelf)| {
                    let what = format!("{}  ·  {}", about(i), count(i.songs.len().max(i.files.len()), "song"));
                    let why = i.trouble.as_ref().or(i.refuses.as_ref());
                    Pref { warns: why.is_some(), ..pref(i.name.clone(), why.cloned().unwrap_or(what), Does::Nothing) }
                };
                let mut all: Vec<_> = self.ipods.iter().take(2).map(ipod).collect();
                if all.is_empty() {
                    all.push(pref(t("No iPod is connected"), t("When one is, it is at the left, under the library."), Does::Nothing));
                }
                let (note, button) = match &self.converter {
                    Some(file) => (file.display().to_string(), t("Change…")),
                    None => (t("Not found. Without it, songs that an iPod can't play, like FLAC, can't be copied to it.").into(), t("Choose…")),
                };
                all.push(pref(t("Lyrics onto the iPod"), t("Songs bring those along that are on this computer. To read them there, press its middle button."), Does::Switch(Hit::TakesWords)));
                all.push(pref(t("Sharp videos"), t("640 × 480 for the iPod, not 320 × 240. They take up twice the room."), Does::Switch(Hit::Sharp)));
                all.push(Pref { warns: self.converter.is_none(), ..pref(t("Converter (ffmpeg)"), note, Does::Button(Hit::Converter, button)) });
                all
            }
            PHONE => {
                let who = if cfg!(windows) {
                    t("Over the same Wi-Fi. Only a phone that you pair can connect, and it can only read. If Windows asks about its firewall, “Private networks” is enough.")
                } else {
                    t("Over the same Wi-Fi. Only a phone that you pair can connect, and it can only read. If this computer has a firewall, port 8780 has to be open.")
                };
                let mut all = vec![pref(t("Mixtape for iPhone may copy songs from here"), who, Does::Switch(Hit::OnPhone))];
                if self.phone.on {
                    if self.phone_at.is_none() {
                        all.push(Pref { warns: true, ..pref(t("No network"), t("This computer has to be on the same network as the phone, by Wi-Fi or by cable. Then open this page again."), Does::Nothing) });
                    }
                    all.push(pref(t("New link"), t("Another key and code. Phones that are paired now have to pair again."), Does::Button(Hit::NewLink, t("Make…"))));
                }
                all
            }
            ABOUT => vec![
                pref(t("Settings and playlists"), self.data.display().to_string(), Does::Button(Hit::Data, t("Show"))),
                pref(t("From the internet"), t("The lyrics are from lrclib.net, the covers from Apple's music search and the Cover Art Archive."), Does::Nothing),
            ],
            _ => vec![],
        }
    }

    /// Where the things of a page are, and their buttons.
    fn pref_places(&self, page: u8, body: Rect) -> Vec<(Pref, Rect, Option<Button>)> {
        let s = |v: f32| (v * self.scale).round();
        // Over them is who made this.
        let top = body.y + if page == ABOUT { s(96.0) } else { 0.0 };
        let place = |(i, p): (usize, Pref)| {
            // Between the switch and the new link is what a phone needs.
            let card = if page == PHONE && i > 0 && self.phone_at.is_some() { s(CARD) } else { 0.0 };
            let r = Rect::new(body.x, top + card + i as f32 * s(68.0), body.w, s(68.0));
            let button = match p.does {
                Does::Nothing => None,
                Does::Button(hit, _) => Some((hit, Rect::new(r.right() - s(104.0), r.y + s(17.0), s(104.0), s(32.0)))),
                Does::Language => Some((Hit::Language(0), Rect::new(r.right() - s(144.0), r.y + s(18.0), s(144.0), s(30.0)))),
                Does::Switch(hit) => Some((hit, Rect::new(r.right() - s(42.0), r.y + s(22.0), s(42.0), s(23.0)))),
            };
            (p, r, button)
        };
        self.prefs_on(page).into_iter().enumerate().map(place).filter(|(_, r, _)| r.bottom() <= body.bottom() + 1.0).collect()
    }

    pub(super) fn open_prefs(&mut self) {
        self.flyout = None;
        self.typing = false;
        self.prefs = Some(0);
    }

    /// What a phone needs can be seen.
    pub fn has_phone_page(&self) -> bool {
        self.prefs == Some(PHONE) && self.phone.on
    }

    /// None if the mouse is beside it.
    pub(super) fn prefs_hit(&self, page: u8, p: (f32, f32)) -> Option<Hit> {
        let at = self.sheet();
        let near = |r: &Rect| r.inset(-8.0 * self.scale, -6.0 * self.scale).has(p);
        at.all.has(p).then(|| {
            if at.close.has(p) {
                return Hit::PrefsClose;
            }
            if page == LOOKS && let Some(hit) = self.looks_hit(at.body, p) {
                return hit;
            }
            let other = at.pages.iter().position(|r| r.has(p)).map(|i| Hit::PrefsPage(i as u8));
            other.or_else(|| self.pref_places(page, at.body).into_iter().find_map(|(.., b)| b.filter(|(_, r)| near(r)).map(|(hit, r)| if let Hit::Language(_) = hit { Hit::Language((p.0 >= r.x + r.w / 2.0) as u8) } else { hit }))).unwrap_or(Hit::Prefs)
        })
    }

    pub(super) fn click_prefs(&mut self, hit: Hit, acts: &mut Vec<Act>) {
        match hit {
            Hit::PrefsPage(i) => self.prefs = Some(i),
            Hit::Folder => {
                let button = self.pref_places(MUSIC, self.sheet().body).into_iter().find_map(|(.., b)| b.filter(|b| b.0 == Hit::Folder));
                self.click_folder(button.map(|b| b.1).unwrap_or_default(), false, acts);
            }
            Hit::Rescan if self.scanning.is_none() => acts.push(Act::Rescan),
            Hit::Converter => acts.push(Act::Converter),
            Hit::Data => acts.push(Act::Data),
            Hit::Language(i) => acts.push(Act::Language(if i == 1 { "hu" } else { "en" })),
            Hit::Covers => {
                let first = self.scroll / self.row_height();
                self.tall = !self.tall;
                if !self.is_grid() {
                    self.scroll = (first * self.row_height()).min(self.most_scroll());
                    self.target = self.scroll;
                }
                acts.push(Act::Look);
            }
            Hit::WordsOn => {
                self.online = !self.online;
                acts.push(Act::Online);
            }
            Hit::FindCovers | Hit::OnDiscord | Hit::DiscordCover | Hit::Sharp | Hit::TakesWords => {
                let what = match hit {
                    Hit::FindCovers => &mut self.finds_covers,
                    Hit::Sharp => &mut self.sharp,
                    Hit::TakesWords => &mut self.takes_words,
                    Hit::OnDiscord => &mut self.discord.on,
                    _ => &mut self.discord.cover,
                };
                *what = !*what;
                acts.push(Act::Internet);
                if hit == Hit::OnDiscord && self.discord.on && self.discord.id.is_empty() {
                    self.ask_discord();
                }
            }
            Hit::DiscordId => self.ask_discord(),
            Hit::OnPhone => {
                self.phone.on = !self.phone.on;
                acts.push(Act::Phone);
            }
            Hit::NewLink => self.ask_link(),
            Hit::Ground(_) | Hit::Accent(_) | Hit::Style(_) | Hit::Coarse => self.click_looks(hit, acts),
            Hit::PrefsClose | Hit::None => self.prefs = None,
            _ => {}
        }
    }

    pub(super) fn prefs_key(&mut self, page: u8, key: Key, acts: &mut Vec<Act>) {
        let n = PAGES.len() as u8;
        match key {
            Key::Escape | Key::Backspace => self.prefs = None,
            Key::Down => self.prefs = Some((page + 1).min(n - 1)),
            Key::Up => self.prefs = Some(page.saturating_sub(1)),
            Key::Tab => self.prefs = Some(if self.shift { page + n - 1 } else { page + 1 } % n),
            Key::Space => self.play_or_pause(acts),
            _ => {}
        }
    }

    /// Where the name of a page is.
    pub(super) fn page_spot(&self, page: u8) -> Rect {
        self.sheet().pages[page as usize]
    }

    pub(super) fn paint_prefs(&mut self, c: &mut Canvas) {
        let Some(page) = self.prefs else { return };
        let (s, at) = (self.scale, self.sheet());
        let k = self.motion.at(Thing::Dialog, 1.0);
        self.dim(c, 0.55 * k);
        c.veiled(at.all.inset(-13.0 * s, -13.0 * s), k, 10.0 * (1.0 - k) * s, |c| {
            if self.look.is_classic() {
                return self.paint_old_prefs(c, page, &at);
            }
            self.paint_shadow(c, at.all, 12.0);
            c.round(at.all, 12.0 * s, self.look.card);
            // The pages' names stand on something darker.
            let wide = at.pages[0].right() + 12.0 * s - at.all.x;
            c.round(Rect::new(at.all.x, at.all.y, wide, at.all.h), 12.0 * s, self.look.rail);
            c.fill(Rect::new(at.all.x + wide - 12.0 * s, at.all.y, 12.0 * s, at.all.h), self.look.rail);
            if self.look.is_cyber() { self.frame(c, at.all, 12.0) } else { c.outline(at.all, 12.0 * s, self.look.edge) }
            c.text(self.font(18.0, Weight::Semibold), t("Settings"), Rect::new(at.pages[0].x + 10.0 * s, at.all.y + 14.0 * s, 150.0 * s, 30.0 * s), self.look.text, Align::Left);
            let r = at.pages[page as usize];
            let y = self.motion.at(Thing::Sheet, r.y);
            self.chosen_mark(c, Rect::new(r.x, y, r.w, r.h), 7.0, 7.0);
            for (i, ((name, icon), r)) in PAGES.into_iter().zip(at.pages).enumerate() {
                let (is, warm) = (i as u8 == page, self.warm(Hit::PrefsPage(i as u8)));
                if !is && warm > 0.0 {
                    c.round(r, 7.0 * s, self.look.hover.alpha(warm));
                }
                c.icon(icon, Rect::new(r.x + 10.0 * s, r.y, 20.0 * s, r.h), 15.0 * s, if is { self.look.bright } else { self.look.subtle });
                c.text(self.font(14.0, Weight::Regular), t(name), Rect::new(r.x + 40.0 * s, r.y, r.w - 44.0 * s, r.h), if is { self.look.text } else { mix(self.look.subtle, self.look.text, warm) }, Align::Left);
            }
            let warm = self.warm(Hit::PrefsClose);
            c.round(at.close, 7.0 * s, self.look.hover.alpha(warm));
            c.icon(Icon::Close, at.close, 14.0 * s, mix(self.look.subtle, self.look.text, warm));
            c.text(self.font(18.0, Weight::Semibold), t(PAGES[page as usize].0), Rect::new(at.body.x, at.all.y + 14.0 * s, 300.0 * s, 30.0 * s), self.look.text, Align::Left);
            let k = self.motion.at(Thing::Body, 1.0);
            c.veiled(at.body.inset(-4.0 * s, 0.0), k, 8.0 * (1.0 - k) * s, |c| self.paint_page(c, page, at.body));
            self.paint_scan(c, Thing::Dialog, at.all);
        });
    }

    fn paint_old_prefs(&self, c: &mut Canvas, page: u8, at: &Sheet) {
        let s = self.scale;
        self.floating(c, at.all, 0.0, self.look.card, self.look.edge);
        self.titled(c, at.all, t("Settings"), Some(Hit::PrefsClose));
        let (first, last) = (at.pages[0], at.pages[PAGES.len() - 1]);
        let list = Rect::new(first.x - 2.0 * s, at.all.y + 34.0 * s, first.w + 4.0 * s, (at.all.bottom() - 12.0 * s).max(last.bottom()) - at.all.y - 34.0 * s);
        self.hollow(c, list);
        for (i, ((name, icon), r)) in PAGES.into_iter().zip(at.pages).enumerate() {
            let is = i as u8 == page;
            if is {
                c.round(Rect::new(list.x + 2.0 * s, r.y + 3.0 * s, list.w - 4.0 * s, r.h - 6.0 * s), 0.0, self.look.accent);
            }
            let color = if is { WHITE } else { self.look.text };
            let place = Rect::new(r.x + 8.0 * s, r.y, 20.0 * s, r.h);
            if is { c.sign(icon, place, 14.0 * s, color) } else { c.icon(icon, place, 15.0 * s, color) }
            c.text(self.font(13.0, Weight::Regular), t(name), Rect::new(r.x + 38.0 * s, r.y, r.w - 42.0 * s, r.h), color, Align::Left);
        }
        c.text(self.font(18.0, Weight::Semibold), t(PAGES[page as usize].0), Rect::new(at.body.x, at.all.y + 26.0 * s, 300.0 * s, 26.0 * s), self.look.text, Align::Left);
        self.paint_page(c, page, at.body);
    }

    fn paint_link(&self, c: &mut Canvas, r: Rect, at: std::net::Ipv4Addr) {
        let s = self.scale;
        c.fill(Rect::new(r.x, r.y, r.w, 1.0), self.look.line);
        let r = r.inset(0.0, 12.0 * s);
        let mut wide = 0.0;
        if let Ok(code) = QrCode::encode_text(&self.phone.link.text(at), QrCodeEcc::Medium) {
            // Around it has to be so much white. Its squares are whole pixels, or a camera sees it badly.
            let (n, white) = (code.size(), 4);
            let one = (r.h / (n + 2 * white) as f32).floor().max(1.0);
            let all = one * (n + 2 * white) as f32;
            let left = (r.right() - all).round();
            c.round(Rect::new(left, r.y.round(), all, all), if self.look.is_classic() { 0.0 } else { 8.0 * s }, WHITE);
            for y in 0..n {
                let mut x = 0;
                while x < n {
                    let from = x;
                    while code.get_module(x, y) {
                        x += 1;
                    }
                    if x > from {
                        c.fill(Rect::new(left + (from + white) as f32 * one, r.y.round() + (y + white) as f32 * one, (x - from) as f32 * one, one), BLACK);
                    }
                    x += 1;
                }
            }
            wide = all + 24.0 * s;
        }
        let (small, w) = (self.font(13.0, Weight::Regular), r.w - wide);
        let hint = match &self.phone_trouble {
            Some(why) => say!("The port {} can't be opened, another program may use it: {}", PORT, why),
            None => say!("In Mixtape on the iPhone: {}. Or type the address and the code there.", SCAN),
        };
        let mut y = r.y;
        for line in stage::wrap(c, small, &hint, w - 12.0 * s).into_iter().take(4) {
            c.text(small, &line, Rect::new(r.x, y, w, 18.0 * s), if self.phone_trouble.is_some() { self.look.warn } else { self.look.subtle }, Align::Left);
            y += 18.0 * s;
        }
        y += 12.0 * s;
        let code = &self.phone.link.code;
        let code = format!("{} {}", code.get(..3).unwrap_or_default(), code.get(3..).unwrap_or_default());
        let used = if self.phone_used { t("Code (used: open this page again)") } else { t("Code") };
        for (name, what, size) in [(t("Address"), format!("{at}:{PORT}"), 17.0), (used, code, 24.0)] {
            c.text(small, name, Rect::new(r.x, y, w, 18.0 * s), self.look.subtle, Align::Left);
            c.text(self.font(size, Weight::Semibold), &what, Rect::new(r.x, y + 17.0 * s, w, size * 1.4 * s), self.look.text, Align::Left);
            y += (17.0 + size * 1.4 + 8.0) * s;
        }
    }

    fn paint_page(&self, c: &mut Canvas, page: u8, body: Rect) {
        let s = self.scale;
        let (name, small) = (self.font(14.5, Weight::Semibold), self.font(13.0, Weight::Regular));
        if page == LOOKS {
            return self.paint_looks(c, body);
        }
        if page == HELP {
            for (i, (key, does)) in KEYS.into_iter().enumerate() {
                let (wide, high) = ((body.w / 2.0).round(), (body.h / 7.0).min(48.0 * s).floor());
                let r = Rect::new(body.x + (i / 7) as f32 * wide, body.y + (i % 7) as f32 * high, wide - 12.0 * s, high);
                c.text(name, t(key), Rect::new(r.x, r.y + r.h / 2.0 - 19.0 * s, r.w, 19.0 * s), self.look.text, Align::Left);
                c.text(small, t(does), Rect::new(r.x, r.y + r.h / 2.0, r.w, 18.0 * s), self.look.subtle, Align::Left);
            }
            return;
        }
        if page == ABOUT {
            if let Some(logo) = picture(&self.logo, (64.0 * s).round() as u32, Shape::Round, 0.0) {
                c.image(&logo, body.x, (body.y + 8.0 * s).round(), 1.0);
            }
            let x = body.x + 82.0 * s;
            c.text(self.font(22.0, Weight::Semibold), "Mixtape", Rect::new(x, body.y + 10.0 * s, body.right() - x, 32.0 * s), self.look.text, Align::Left);
            c.text(small, &say!("Version {}, written in Rust", env!("CARGO_PKG_VERSION")), Rect::new(x, body.y + 42.0 * s, body.right() - x, 22.0 * s), self.look.subtle, Align::Left);
        }
        if page == PHONE && self.phone.on && let Some(at) = self.phone_at {
            self.paint_link(c, Rect::new(body.x, body.y + 68.0 * s, body.w, (CARD * s).round()), at);
        }
        for (i, (p, r, button)) in self.pref_places(page, body).into_iter().enumerate() {
            if i > 0 || page == ABOUT {
                c.fill(Rect::new(r.x, r.y, r.w, 1.0), self.look.line);
            }
            let wide = button.map_or(r.right(), |b| b.1.x - 20.0 * s) - r.x;
            let mut lines = stage::wrap(c, small, &p.note, wide);
            // Of a long path its end says more.
            if let [path] = &mut lines[..] && path.contains(['\\', '/']) && c.text.width(small, path) as f32 > wide {
                let from = path.char_indices().map(|(i, _)| i).find(|i| c.text.width(small, &format!("…{}", &path[*i..])) as f32 <= wide);
                *path = format!("…{}", &path[from.unwrap_or(0)..]);
            }
            if lines.len() > 2 {
                let rest = lines.split_off(1).join(" ");
                lines.push(rest);
            }
            let top = r.y + (r.h - 20.0 * s - lines.len() as f32 * 17.0 * s) / 2.0;
            c.text(name, &p.name, Rect::new(r.x, top, wide, 20.0 * s), self.look.text, Align::Left);
            for (i, line) in lines.iter().enumerate() {
                c.text(small, line, Rect::new(r.x, top + 20.0 * s + i as f32 * 17.0 * s, wide, 17.0 * s), if p.warns { self.look.warn } else { self.look.subtle }, Align::Left);
            }
            match (p.does, button) {
                (Does::Button(hit, text), Some((_, r))) => self.button(c, r, None, text, hit, false, hit == Hit::Rescan && self.scanning.is_some()),
                (Does::Switch(hit), Some((_, r))) => self.switch(c, r, hit),
                (Does::Language, Some((_, r))) => {
                    let half = Rect::new(r.x, r.y, r.w / 2.0, r.h);
                    self.choice(c, &[half, Rect::new(r.x + half.w, r.y, half.w, r.h)], &["English", "Magyar"], Some(is_hungarian() as usize), Hit::Language);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
