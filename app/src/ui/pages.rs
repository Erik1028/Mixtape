//! Pages that are no lists: "Home", with what came last and is heard most, and "Listening", with how much was heard.

use super::grid::{GAP, LINES};
use super::*;
use crate::days;

/// What "Home" is made of, from the top to the bottom.
pub(super) enum Part {
    /// Covers beside each other; as many as there is room for.
    Shelf(Shelf),
    /// Short lists of songs: beside each other, if there is room.
    Lists(Vec<Best>),
}

pub(super) struct Shelf {
    name: String,
    /// The iPod that they are on, or this computer.
    on: Option<usize>,
    albums: Vec<Group>,
}

pub(super) struct Best {
    name: String,
    songs: Vec<Arc<Track>>,
    /// Beside each song: how often it was heard, or when.
    said: Vec<String>,
}

pub(super) struct Heard {
    plays: u64,
    figures: Vec<(&'static str, String)>,
    cards: Vec<Card>,
    note: &'static str,
}

struct Card {
    name: String,
    bars: Vec<Bar>,
}

struct Bar {
    name: String,
    n: u64,
    goes: Goes,
}

enum Goes {
    Album(String),
    Artist(String),
    Song(Arc<Track>),
    /// Songs with so many stars; there is no list of them.
    Stars(u8),
}

/// Where a click leads to.
enum Leads {
    To(Option<usize>, View),
    /// These songs play, and this one is the first.
    Play(Vec<Arc<Track>>, usize),
    Nowhere,
}

/// Something that has its place on such a page. The numbers say which one it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    /// The name of a shelf, or of a list.
    Name(usize, usize),
    Tile(usize, usize),
    Song(usize, usize, usize),
    Figure(usize),
    Card(usize),
    Bar(usize, usize),
    Note,
    /// On an iPod's own page: what is said of it, what can be done, and the button for that.
    Fact(usize),
    Row(usize),
    Do(usize),
}

/// So many songs of each kind.
const BEST: usize = 6;
const TOP: usize = 8;
/// So many albums at most; that many fit beside each other only on a very wide screen.
const MANY: usize = 14;
/// With fewer albums there is nothing to rediscover.
const ENOUGH: usize = 12;
const SONG: f32 = 40.0;
const BAR: f32 = 28.0;

/// "12,345", and in Hungarian "12 345".
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut all = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            all.push(either(',', '\u{a0}'));
        }
        all.push(c);
    }
    all
}

/// "2 d 5 h", "5 h 12 min", "12 min".
fn long(seconds: f64) -> String {
    match (seconds / 60.0).round() as u64 {
        m if m < 60 => say!("{} min", m),
        m if m < 24 * 60 => say!("{} h {} min", m / 60, m % 60),
        m => say!("{} d {} h", m / 1440, m / 60 % 24),
    }
}

/// Another order for each day, whatever the library was sorted by.
fn drawn(day: i64, key: &str) -> u64 {
    day.to_le_bytes().iter().chain(key.as_bytes()).fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)).rotate_left(29).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// Those that were heard, the first before the others.
fn best(tracks: &[Arc<Track>], many: usize, order: impl Fn(&Track) -> (i64, i64)) -> Vec<Arc<Track>> {
    let mut all: Vec<&Arc<Track>> = tracks.iter().filter(|t| order(t).0 > 0 && !t.gone).collect();
    all.sort_by_cached_key(|t| std::cmp::Reverse(order(t)));
    all.into_iter().take(many).cloned().collect()
}

fn most(t: &Track) -> (i64, i64) {
    (t.plays as i64, t.last)
}

impl Ui {
    /// What is shown is no list.
    pub(super) fn is_page(&self) -> bool {
        matches!(self.view, View::Home | View::Heard | View::Device)
    }

    pub(super) fn make_home(&self) -> Vec<Part> {
        let (now, here) = (days::now(), &self.here.tracks);
        let today = days::day(now);
        let full = |i: &usize| !self.ipods[*i].1.tracks.is_empty();
        let on = self.ipods.iter().position(|(i, _)| i.root == self.chosen).filter(full).or_else(|| (0..self.ipods.len()).find(full));
        let albums = |tracks: &[Arc<Track>]| {
            let mut all: Vec<Group> = groups(tracks, true).into_iter().filter(|g| !g.key.is_empty()).collect();
            all.sort_by_key(|g| std::cmp::Reverse(g.added));
            all
        };
        let mut parts = vec![];
        let there = on.map(|i| (self.ipods[i].0.name.clone(), &self.ipods[i].1.tracks));
        let mut theirs = there.as_ref().map_or(vec![], |(_, tracks)| albums(tracks));
        let mut ours = albums(here);
        // What was forgotten: of where there is more to forget, but nothing that was heard lately or stands at the top.
        let (from, all) = if theirs.len() > ours.len() { (on, &mut theirs) } else { (None, &mut ours) };
        let mut old = vec![];
        if all.len() >= ENOUGH {
            let tracks = from.map_or(here, |i| &self.ipods[i].1.tracks);
            let lately: HashSet<String> = tracks.iter().filter(|t| t.last > now - 14 * 86_400).map(|t| album_key(t)).collect();
            old = all.iter().skip(BEST).filter(|g| !lately.contains(&g.key)).cloned().collect();
            old.sort_by_cached_key(|g| drawn(today, &g.key));
            old.truncate(MANY);
        }
        theirs.truncate(MANY);
        ours.truncate(MANY);

        let counted = |name: String, tracks: &[Arc<Track>]| {
            let songs = best(tracks, BEST, most);
            // Of songs that were heard once each, those heard last say more.
            songs.first().filter(|t| t.plays > 1).is_some().then(|| Best { name, said: songs.iter().map(|t| grouped(t.plays as u64)).collect(), songs })
        };
        let lately = |tracks: &[Arc<Track>]| {
            let songs = best(tracks, BEST, |t| (t.last, 0));
            (!songs.is_empty()).then(|| Best { name: t("Recently played").into(), said: songs.iter().map(|t| days::said(days::day(t.last), today)).collect(), songs })
        };
        let ours_best = counted(if there.is_some() { t("Most played here").into() } else { t("Most played").into() }, here);
        let theirs_best = there.as_ref().and_then(|(name, tracks)| counted(say!("Most played on {}", name), tracks));
        let lists: Vec<Best> = match (theirs_best, ours_best) {
            (Some(a), Some(b)) => vec![a, b],
            (Some(a), None) => [lately(here), Some(a)].into_iter().flatten().collect(),
            (None, b) => [lately(here), b].into_iter().flatten().collect(),
        };

        if let Some((name, _)) = there.as_ref().filter(|_| !theirs.is_empty()) {
            parts.push(Part::Shelf(Shelf { name: say!("New on {}", name), on, albums: theirs }));
        } else if !ours.is_empty() {
            parts.push(Part::Shelf(Shelf { name: t("New on this computer").into(), on: None, albums: std::mem::take(&mut ours) }));
        }
        if !lists.is_empty() {
            parts.push(Part::Lists(lists));
        }
        if !ours.is_empty() {
            parts.push(Part::Shelf(Shelf { name: t("New on this computer").into(), on: None, albums: ours }));
        }
        if old.len() >= 3 {
            parts.push(Part::Shelf(Shelf { name: t("Rediscover").into(), on: from, albums: old }));
        }
        parts
    }

    pub(super) fn make_heard(&self) -> Heard {
        let tracks = &self.shelf().tracks;
        let plays: u64 = tracks.iter().map(|t| t.plays as u64).sum();
        let played = tracks.iter().filter(|t| t.plays > 0).count();
        let seconds: f64 = tracks.iter().map(|t| t.plays as f64 * t.seconds).sum();
        let figures = vec![(t("Plays"), grouped(plays)), (t("Listening time"), long(seconds)), (t("Songs played"), format!("{} / {}", grouped(played as u64), grouped(tracks.len() as u64))), (t("Never played"), grouped((tracks.len() - played) as u64))];
        let top = |albums: bool| {
            let mut all: BTreeMap<String, Bar> = BTreeMap::new();
            for t in tracks.iter().filter(|t| t.plays > 0) {
                let (name, key) = if albums { (&t.album, album_key(t)) } else { (&t.album_artist, fold(&t.album_artist)) };
                if !name.is_empty() {
                    let goes = if albums { Goes::Album(key.clone()) } else { Goes::Artist(key.clone()) };
                    all.entry(key).or_insert_with(|| Bar { name: name.clone(), n: 0, goes }).n += t.plays as u64;
                }
            }
            let mut all: Vec<Bar> = all.into_values().collect();
            all.sort_by_key(|b| std::cmp::Reverse(b.n));
            all.truncate(TOP);
            all
        };
        let songs = best(tracks, TOP, most).into_iter().map(|t| Bar { name: t.title.clone(), n: t.plays as u64, goes: Goes::Song(t) }).collect();
        let rated = tracks.iter().filter(|t| t.stars > 0).count();
        let stars: Vec<Bar> = (1..=5).rev().map(|n| Bar { name: String::new(), n: tracks.iter().filter(|t| t.stars == n).count() as u64, goes: Goes::Stars(n) }).collect();
        let without = tracks.len() - rated;
        let mut cards = vec![(t("Top artists").to_string(), top(false)), (t("Most played").into(), songs), (t("Top albums").into(), top(true))];
        if rated > 0 {
            cards.push((if without > 0 { say!("Stars  ·  {} without", grouped(without as u64)) } else { t("Stars").into() }, stars));
        }
        let note = if self.on.is_some() { t("Counted by the iPod itself.") } else { t("A song counts once half of it was heard, or four minutes. What an iPod has played is on its own page.") };
        Heard { plays, figures, cards: cards.into_iter().filter(|c| !c.1.is_empty()).map(|(name, bars)| Card { name, bars }).collect(), note }
    }

    /// Nothing on it yet.
    pub(super) fn is_bare(&self) -> bool {
        match &self.rows {
            Rows::Home(parts) => parts.is_empty(),
            Rows::Heard(heard) => heard.plays == 0 && heard.cards.is_empty(),
            Rows::Device(_) => false,
            rows => rows.len() == 0,
        }
    }

    // ---- where things are ----

    /// All that is on the page, at its place now; and how high the whole page is.
    pub(super) fn laid_out(&self, list: Rect) -> (Vec<(Spot, Rect)>, f32) {
        let mut spots = vec![];
        let top = (list.y - self.scroll).round();
        let end = match &self.rows {
            Rows::Home(parts) => self.home_spots(parts, list, top, &mut spots),
            Rows::Heard(heard) if !self.is_bare() => self.heard_spots(heard, list, top, &mut spots),
            Rows::Device(page) => self.device_spots(page, list, top, &mut spots),
            _ => top,
        };
        (spots, end - top)
    }

    fn home_spots(&self, parts: &[Part], list: Rect, top: f32, spots: &mut Vec<(Spot, Rect)>) -> f32 {
        let s = |v: f32| (v * self.scale).round();
        let g = self.grid(list);
        let (x, across) = (list.x + g.left, g.cover + s(GAP));
        let wide = g.columns as f32 * across - s(GAP);
        let mut y = top + s(8.0);
        for (i, part) in parts.iter().enumerate() {
            match part {
                Part::Shelf(shelf) => {
                    spots.push((Spot::Name(i, 0), Rect::new(x, y, wide, s(24.0))));
                    y += s(28.0);
                    let tile = |n: usize| (Spot::Tile(i, n), Rect::new(x + n as f32 * across, y, g.cover, g.cover + s(LINES)));
                    spots.extend((0..shelf.albums.len().min(g.columns)).map(tile));
                    y += g.cover + s(LINES) + s(16.0);
                }
                Part::Lists(lists) => {
                    let gap = s(32.0);
                    let beside = lists.len() > 1 && wide >= s(560.0);
                    let w = if beside { ((wide - gap) / 2.0).floor() } else { wide };
                    let mut low = y;
                    for (n, best) in lists.iter().enumerate() {
                        let (x, y) = if beside { (x + n as f32 * (w + gap), y) } else { (x, low) };
                        spots.push((Spot::Name(i, n), Rect::new(x, y, w, s(24.0))));
                        spots.extend((0..best.songs.len()).map(|k| (Spot::Song(i, n, k), Rect::new(x, y + s(28.0) + k as f32 * s(SONG), w, s(SONG)))));
                        low = low.max(y + s(28.0) + best.songs.len() as f32 * s(SONG) + s(22.0));
                    }
                    y = low;
                }
            }
        }
        y
    }

    fn heard_spots(&self, heard: &Heard, list: Rect, top: f32, spots: &mut Vec<(Spot, Rect)>) -> f32 {
        let s = |v: f32| (v * self.scale).round();
        let (x, wide, gap) = (list.x + s(6.0), list.w - s(12.0), s(14.0));
        let mut y = top + s(14.0);
        let across = if wide >= s(620.0) { 4 } else { 2 };
        let w = ((wide - (across - 1) as f32 * gap) / across as f32).floor();
        for i in 0..heard.figures.len() {
            spots.push((Spot::Figure(i), Rect::new(x + (i % across) as f32 * (w + gap), y + (i / across) as f32 * (s(78.0) + gap), w, s(78.0))));
        }
        y += heard.figures.len().div_ceil(across) as f32 * (s(78.0) + gap);
        let across = if wide >= s(560.0) { 2 } else { 1 };
        let w = ((wide - (across - 1) as f32 * gap) / across as f32).floor();
        for (row, cards) in heard.cards.chunks(across).enumerate() {
            let high = |c: &Card| s(40.0) + c.bars.len() as f32 * s(BAR) + s(10.0);
            // Those beside each other are equally high.
            let h = cards.iter().map(high).fold(0.0, f32::max);
            for (k, card) in cards.iter().enumerate() {
                let (i, r) = (row * across + k, Rect::new(x + k as f32 * (w + gap), y, w, h));
                spots.push((Spot::Card(i), r));
                spots.extend((0..card.bars.len()).map(|n| (Spot::Bar(i, n), Rect::new(r.x + s(8.0), r.y + s(40.0) + n as f32 * s(BAR), r.w - s(16.0), s(BAR)))));
            }
            y += h + gap;
        }
        spots.push((Spot::Note, Rect::new(x, y, wide, s(24.0))));
        y + s(34.0)
    }

    /// What can be clicked there.
    pub(super) fn spot_at(&self, list: Rect, p: (f32, f32)) -> Option<usize> {
        if !list.has(p) {
            return None;
        }
        let does = |spot: &Spot| match (spot, &self.rows) {
            (Spot::Tile(..) | Spot::Song(..), _) => true,
            (Spot::Do(i), _) => self.does(*i).is_some(),
            (Spot::Bar(i, n), Rows::Heard(heard)) => !matches!(heard.cards[*i].bars[*n].goes, Goes::Stars(_)),
            _ => false,
        };
        self.laid_out(list).0.iter().position(|(spot, r)| r.has(p) && does(spot))
    }

    // ---- the mouse ----

    fn leads_to(&self, spot: Spot) -> Leads {
        match (spot, &self.rows) {
            (Spot::Tile(i, n), Rows::Home(parts)) if let Part::Shelf(shelf) = &parts[i] => Leads::To(shelf.on, View::Album(shelf.albums[n].key.clone())),
            (Spot::Song(i, n, k), Rows::Home(parts)) if let Part::Lists(lists) = &parts[i] => Leads::Play(lists[n].songs.clone(), k),
            (Spot::Bar(i, n), Rows::Heard(heard)) => match &heard.cards[i].bars[n].goes {
                Goes::Album(key) => Leads::To(self.on, View::Album(key.clone())),
                Goes::Artist(key) => Leads::To(self.on, View::Artist(key.clone())),
                Goes::Song(_) => Leads::Play(heard.cards[i].bars.iter().filter_map(|b| if let Goes::Song(t) = &b.goes { Some(t.clone()) } else { None }).collect(), n),
                Goes::Stars(_) => Leads::Nowhere,
            },
            _ => Leads::Nowhere,
        }
    }

    pub(super) fn click_spot(&mut self, i: usize, acts: &mut Vec<Act>) {
        let list = self.places().list;
        let Some((spot, r)) = self.laid_out(list).0.get(i).copied() else { return };
        if let Spot::Do(i) = spot {
            return self.does(i).into_iter().for_each(|does| self.do_care(does, acts));
        }
        match self.leads_to(spot) {
            Leads::To(on, view) => {
                let fly = match (spot, &self.rows) {
                    (Spot::Tile(i, n), Rows::Home(parts)) if let Part::Shelf(shelf) = &parts[i] => shelf.albums[n].art.as_ref().and_then(|t| self.flight(t, r)),
                    _ => None,
                };
                let (scroll, from) = (self.scroll, (self.on, self.view.clone()));
                self.turn_to(on, view, false);
                (self.came_from, self.opened_on, self.flies) = (scroll, Some(from), fly);
            }
            Leads::Play(songs, k) => acts.push(Act::Play(songs, k)),
            Leads::Nowhere => {}
        }
    }

    /// The songs that the right button is for.
    pub(super) fn songs_of_spot(&self, i: usize) -> Vec<Arc<Track>> {
        let Some((spot, _)) = self.laid_out(self.places().list).0.get(i).copied() else { return vec![] };
        match self.leads_to(spot) {
            Leads::To(on, view) => self.songs_on(on, &view),
            Leads::Play(songs, k) => songs.into_iter().skip(k).take(1).collect(),
            Leads::Nowhere => vec![],
        }
    }

    // ---- the look ----

    pub(super) fn paint_laid_out(&self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        let (room, over) = (Rect::new(l.card.x, l.list.y, l.card.w, l.list.h), (300.0 * s).round());
        let spots = self.laid_out(l.list).0;
        c.inside(room, over, |c| {
            // What begins above or ends below is painted whole, and what is around the page stays as it was.
            c.clip = Rect::new(room.x, room.y - over, room.w, room.h + 2.0 * over).common(&c.whole());
            let lifted = |i: usize| self.warm(Hit::Spot(i as u16)) > 0.0;
            let seen = |r: &Rect| r.bottom() > room.y - 10.0 * s && r.y < room.bottom() + 10.0 * s;
            for up in [false, true] {
                for (i, (spot, r)) in spots.iter().enumerate().filter(|(i, (_, r))| seen(r) && lifted(*i) == up) {
                    self.paint_spot(c, *spot, *r, Hit::Spot(i as u16));
                }
            }
        });
    }

    fn paint_spot(&self, c: &mut Canvas, spot: Spot, r: Rect, hit: Hit) {
        let s = self.scale;
        let name = |c: &mut Canvas, name: &str, r: Rect| {
            // The old look has no capitals, and would take those of an iPod's name for ours.
            if self.look.is_classic() { self.caption(c, name, r) } else { self.caption(c, &name.to_uppercase(), r) };
        };
        match (spot, &self.rows) {
            (_, Rows::Device(page)) => self.paint_device(c, page, spot, r, hit),
            (Spot::Name(i, n), Rows::Home(parts)) => match &parts[i] {
                Part::Shelf(shelf) => name(c, &shelf.name, r),
                Part::Lists(lists) => name(c, &lists[n].name, r),
            },
            (Spot::Tile(i, n), Rows::Home(parts)) if let Part::Shelf(shelf) = &parts[i] => {
                let g = &shelf.albums[n];
                self.paint_card(c, hit, false, g, &g.second, r);
            }
            (Spot::Song(i, n, k), Rows::Home(parts)) if let Part::Lists(lists) = &parts[i] => self.paint_song(c, &lists[n].songs[k], &lists[n].said[k], k > 0, r, hit),
            (Spot::Figure(i), Rows::Heard(heard)) => {
                let (what, value) = &heard.figures[i];
                if self.look.is_classic() { self.board(c, r, what) } else { c.round(r, 10.0 * s, self.look.panel) }
                let mut size = 28.0;
                while size > 16.0 && c.text.width(self.font(size, Weight::Semibold), value) as f32 > r.w - 28.0 * s {
                    size -= 2.0;
                }
                let color = if i == 0 { self.look.bright } else { self.look.text };
                if self.look.is_classic() {
                    c.text(self.font(size, Weight::Semibold), value, Rect::new(r.x + 14.0 * s, r.y + 22.0 * s, r.w - 24.0 * s, 40.0 * s), color, Align::Left);
                    return;
                }
                if self.look.is_cyber() {
                    self.caption(c, &what.to_uppercase(), Rect::new(r.x + 14.0 * s, r.y + 9.0 * s, r.w - 24.0 * s, 22.0 * s));
                    let value = counted(value, self.motion.at(Thing::Grow, 1.0));
                    c.text(self.font(size, Weight::Semibold), &value, Rect::new(r.x + 14.0 * s, r.y + 32.0 * s, r.w - 24.0 * s, 40.0 * s), color, Align::Left);
                    return;
                }
                c.text(self.font(size, Weight::Semibold), value, Rect::new(r.x + 14.0 * s, r.y + 9.0 * s, r.w - 24.0 * s, 38.0 * s), color, Align::Left);
                c.text(self.font(12.5, Weight::Regular), what, Rect::new(r.x + 14.0 * s, r.bottom() - 30.0 * s, r.w - 24.0 * s, 18.0 * s), self.look.subtle, Align::Left);
            }
            (Spot::Card(i), Rows::Heard(heard)) => {
                self.board(c, r, &heard.cards[i].name.to_uppercase());
            }
            (Spot::Bar(i, n), Rows::Heard(heard)) => self.paint_bar_of(c, &heard.cards[i], n, r, hit),
            (Spot::Note, Rows::Heard(heard)) => {
                c.text(self.font(12.5, Weight::Regular), heard.note, r, self.look.faint, Align::Left);
            }
            _ => {}
        }
    }

    /// A song in a short list, with its small cover.
    fn paint_song(&self, c: &mut Canvas, song: &Arc<Track>, said: &str, line: bool, r: Rect, hit: Hit) {
        let (s, warm) = (self.scale, self.warm(hit));
        if warm > 0.0 {
            c.round(Rect::new(r.x - 6.0 * s, r.y, r.w + 12.0 * s, r.h), 7.0 * s, self.look.hover.alpha(warm));
        }
        if line {
            c.fill(Rect::new(r.x, r.y, r.w, 1.0), self.look.line.alpha(0.6));
        }
        let size = (28.0 * s).round();
        let art = Rect::new(r.x, (r.y + (r.h - size) / 2.0).round(), size, size);
        self.paint_thumb(c, song, art, 5.0);
        let plays = self.now.track.as_ref().is_some_and(|t| t.path == song.path);
        let figure = self.font(13.0, Weight::Semibold);
        let wide = c.text.width(figure, said) as f32;
        c.text(figure, said, Rect::new(r.right() - wide - 2.0 * s, r.y, wide + 2.0 * s, r.h), if said.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '\u{a0}') { self.look.bright } else { self.look.subtle }, Align::Left);
        let x = art.right() + 10.0 * s;
        let room = r.right() - wide - 14.0 * s - x;
        c.text(self.font(13.5, Weight::Semibold), &song.title, Rect::new(x, r.y + 3.0 * s, room, 18.0 * s), if plays { self.look.bright } else { self.look.text }, Align::Left);
        c.text(self.font(12.0, Weight::Regular), &song.artist, Rect::new(x, r.y + 20.0 * s, room, 16.0 * s), self.look.subtle, Align::Left);
    }

    fn paint_bar_of(&self, c: &mut Canvas, card: &Card, n: usize, r: Rect, hit: Hit) {
        let (s, warm, bar) = (self.scale, self.warm(hit), &card.bars[n]);
        if warm > 0.0 {
            c.round(r, 7.0 * s, mix(self.look.panel, self.look.border, 0.7).alpha(warm));
        }
        let inner = r.inset(8.0 * s, 0.0);
        let wide = (inner.w * 0.44).clamp(80.0 * s, 260.0 * s);
        if let Goes::Stars(stars) = bar.goes {
            for k in 0..stars {
                c.icon(Icon::Star, Rect::new(inner.x + k as f32 * STAR * s, r.y, STAR * s, r.h), 12.5 * s, self.look.bright);
            }
        } else {
            c.text(self.font(13.5, Weight::Semibold), &bar.name, Rect::new(inner.x, r.y, wide, r.h), mix(self.look.subtle, self.look.text, 0.4 + 0.6 * warm), Align::Left);
        }
        let font = self.font(12.5, Weight::Semibold);
        let most = card.bars.iter().map(|b| b.n).max().unwrap_or(1).max(1);
        // As much room for each number as the longest needs.
        let figure = (c.text.width(font, &grouped(most)) as f32 + 4.0 * s).max(28.0 * s);
        c.text(font, &grouped(bar.n), Rect::new(inner.right() - figure, r.y, figure, r.h), mix(self.look.faint, self.look.text, warm), Align::Right);
        let x = inner.x + wide + 12.0 * s;
        let all = Rect::new(x, r.y + (r.h - 8.0 * s) / 2.0, inner.right() - figure - 8.0 * s - x, 8.0 * s);
        if all.w > 16.0 * s {
            let grown = soft(((self.motion.at(Thing::Grow, 1.0) - n as f32 * 0.05) / 0.6).clamp(0.0, 1.0));
            let part = grown * bar.n as f32 / most as f32;
            let color = if self.look.is_cyber() { mix(self.look.tag, self.look.accent, warm) } else { mix(self.look.accent, self.look.bright, warm) };
            self.amount(c, all, if part * all.w < 4.0 * s { 0.0 } else { part }, mix(self.look.panel, rgb(0, 0, 0), 0.35), color);
        }
    }

    /// The line under the title.
    pub(super) fn page_line(&self) -> String {
        if let Rows::Heard(heard) = &self.rows {
            return if heard.plays == 1 { t("1 play on this computer").into() } else { say!("{} plays on this computer", grouped(heard.plays)) };
        }
        let ipod = |(i, _): &(Arc<Ipod>, super::Shelf)| i.space.map_or(i.name.clone(), |(free, _)| say!("{}, {} free", i.name, bytes(free)));
        std::iter::once(say!("{} on this computer", count(self.here.tracks.len(), "song"))).chain(self.ipods.iter().take(2).map(ipod)).collect::<Vec<_>>().join("  ·  ")
    }
}

/// The number at the beginning of a figure on its way up from nothing, in twelve steps.
fn counted(value: &str, k: f32) -> String {
    let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
    match digits.parse::<u32>() {
        Ok(n) if k < 1.0 => format!("{}{}", (n as f64 * soft((k * 12.0).floor() / 12.0) as f64).round(), &value[digits.len()..]),
        _ => value.into(),
    }
}

#[cfg(test)]
mod tests;
