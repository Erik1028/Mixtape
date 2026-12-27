//! Albums and artists as cards with their covers; and the small picture of a page in its head.

use super::*;
use crate::draw::{fitted, tile};

pub(super) const GAP: f32 = 16.0;
/// Under a cover, for its two lines.
pub(super) const LINES: f32 = 42.0;
/// So wide a cover would like to be. They are made a little smaller or bigger, to fill the row.
const WIDE: f32 = 132.0;
/// Around all cards: the one under the mouse gets bigger.
const SIDE: f32 = 6.0;
const ABOVE: f32 = 14.0;
const BELOW: f32 = 22.0;

/// The cover of a card that was opened, on its way to the head of the page.
pub(super) struct Fly {
    song: Arc<Track>,
    from: Rect,
}

/// Which card is at the top, and how far it is above it, as a part of a row; for the grid of this shape.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Top {
    shape: (usize, f32),
    scroll: f32,
    first: usize,
    part: f32,
}

pub(super) struct Grid {
    pub columns: usize,
    pub cover: f32,
    pub left: f32,
    above: f32,
    /// From one card to the next, and to the one under it.
    across: f32,
    pub down: f32,
    gap: f32,
}

/// What is shown for a name without a cover: its first letters, and always the same one of many colors.
fn letters(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().filter(|w| w.starts_with(char::is_alphanumeric)).collect();
    let bare = name.trim_start_matches(|c: char| !c.is_alphanumeric());
    match &words[..] {
        [] if !bare.is_empty() => bare.chars().next().into_iter().flat_map(char::to_uppercase).collect(),
        [number] if number.chars().all(|c| c.is_ascii_digit()) => number.chars().take(2).collect(),
        all => all.iter().take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect(),
    }
}

pub(super) fn color_of(name: &str) -> u32 {
    let n = name.encode_utf16().fold(17u32, |n, c| n.wrapping_mul(31).wrapping_add(c as u32));
    (n & 0x7FFF_FFFF) % 120
}

/// Hue in degrees.
pub(super) fn hsv(hue: f32, strong: f32, light: f32) -> Color {
    let part = |n: f32| {
        let k = (n + hue.rem_euclid(360.0) / 60.0) % 6.0;
        ((light - light * strong * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    rgb(part(5.0), part(3.0), part(1.0))
}

/// The two colors of such a tile, from the upper left to the lower right.
pub(super) fn colors(accent: Color, which: u32) -> (Color, Color) {
    let hue = strip::hue(accent.0, accent.1, accent.2) - 60.0 + which as f32;
    (hsv(hue, 0.40, 0.44), hsv(hue + 18.0, 0.46, 0.30))
}

/// What stands for a page: an album, or its artist, by its key and name; and a song that has the cover.
struct Face<'a>(Option<&'a Arc<Track>>, String, &'a str);

impl Ui {
    /// The page shows cards.
    pub(super) fn is_grid(&self) -> bool {
        self.cards && self.can_be_grid() || self.view == View::Photos
    }

    pub(super) fn can_be_grid(&self) -> bool {
        matches!(self.view, View::Albums | View::Artists)
    }

    pub(super) fn grid(&self, list: Rect) -> Grid {
        let s = |v: f32| (v * self.scale).round();
        let photos = self.view == View::Photos;
        let (gap, room) = (s(if photos { photos::GAP } else { GAP }), list.w - 2.0 * s(SIDE));
        let columns = ((room + gap) / ((WIDE + GAP) * self.scale)).round().max(1.0);
        let cover = ((room - (columns - 1.0) * gap) / columns).floor().max(s(64.0));
        let wide = columns * cover + (columns - 1.0) * gap;
        Grid { columns: columns as usize, cover, left: ((list.w - wide) / 2.0).floor().max(0.0), above: s(ABOVE), across: cover + gap, down: cover + if photos { 0.0 } else { s(LINES) } + gap, gap }
    }

    /// Of all cards together.
    pub(super) fn grid_height(&self, list: Rect) -> f32 {
        let g = self.grid(list);
        g.above + self.rows.len().div_ceil(g.columns) as f32 * g.down + (BELOW * self.scale).round() - g.gap
    }

    /// A card with its two lines.
    pub(super) fn card(&self, list: Rect, i: usize) -> Rect {
        let g = self.grid(list);
        let (row, column) = ((i / g.columns) as f32, (i % g.columns) as f32);
        Rect::new(list.x + g.left + column * g.across, (list.y + g.above + row * g.down - self.scroll).round(), g.cover, g.down - g.gap)
    }

    pub(super) fn card_at(&self, list: Rect, p: (f32, f32)) -> Option<usize> {
        let g = self.grid(list);
        let row = ((p.1 - list.y - g.above + self.scroll) / g.down).floor();
        let column = ((p.0 - list.x - g.left) / g.across).floor();
        if row < 0.0 || column < 0.0 || column >= g.columns as f32 {
            return None;
        }
        let i = row as usize * g.columns + column as usize;
        (i < self.rows.len() && self.card(list, i).has(p)).then_some(i)
    }

    /// The arrows: to the card beside it, above it or under it.
    pub(super) fn walk_cards(&mut self, key: Key) {
        let (columns, n) = (self.grid(self.places().list).columns, self.rows.len());
        let Some(i) = self.selected.filter(|i| *i < n) else { return self.select(0) };
        let to = match key {
            Key::Left => i.saturating_sub(1),
            Key::Right => (i + 1).min(n - 1),
            Key::Up => i.checked_sub(columns).unwrap_or(i),
            _ if i / columns == (n - 1) / columns => i,
            _ => (i + columns).min(n - 1),
        };
        self.select(to as isize - i as isize);
    }

    /// Another width makes other rows of cards: the first one that is seen stays the first. True if it was so.
    pub(super) fn keep_place(&mut self) -> bool {
        if !self.is_grid() {
            self.top = None;
            return false;
        }
        let g = self.grid(self.places().list);
        let shape = (g.columns, g.down);
        match self.top {
            Some(top) if top.shape != shape => {
                if top.scroll == self.scroll && top.scroll > g.above {
                    self.scroll = (g.above + ((top.first / g.columns) as f32 + top.part) * g.down).clamp(0.0, self.most_scroll());
                    self.target = self.scroll;
                }
                // The first one stays known: there and back again is the same place.
                self.top = Some(Top { shape, scroll: self.scroll, ..top });
                true
            }
            Some(top) if top.scroll == self.scroll => false,
            _ => {
                let rows = ((self.scroll - g.above) / g.down).max(0.0);
                self.top = Some(Top { shape, scroll: self.scroll, first: rows as usize * g.columns, part: rows.fract() });
                false
            }
        }
    }

    /// Cards for rows, or the other way: what is at the top stays about there.
    pub(super) fn change_look(&mut self, acts: &mut Vec<Act>) {
        let list = self.places().list;
        let first = self.seen(list).start;
        self.cards = !self.cards;
        self.scroll = 0.0;
        let list = self.places().list;
        let top = self.spot(list, first).y - list.y - if self.is_grid() { (ABOVE * self.scale).round() } else { 0.0 };
        self.scroll = top.clamp(0.0, self.most_scroll());
        self.target = self.scroll;
        acts.push(Act::Look);
    }

    fn cover_of(&self, card: Rect) -> Rect {
        Rect::new(card.x, card.y, card.w, card.w)
    }

    pub(super) fn paint_cards(&self, c: &mut Canvas, l: &Places) {
        let Rows::Groups(groups) = &self.rows else { return self.paint_photos(c, l) };
        // The one under the mouse lies over those beside it.
        let lifted = |i: &usize| self.warm(Hit::Row(*i)) > 0.0;
        let all: Vec<usize> = self.seen(l.list).collect();
        for i in all.iter().copied().filter(|i| !lifted(i)).chain(all.iter().copied().filter(lifted)) {
            let g = &groups[i];
            let second = match self.view {
                View::Artists => format!("{}  ·  {}", g.second, count(g.songs, "song")),
                _ if g.key.is_empty() => count(g.songs, "song"),
                _ if g.year == 0 => g.second.clone(),
                _ if g.second.is_empty() => g.year.to_string(),
                _ => format!("{}  ·  {}", g.second, g.year),
            };
            let marked = self.selected == Some(i) && (self.keyed || self.menu.is_some());
            self.paint_card(c, Hit::Row(i), marked, g, &second, self.card(l.list, i));
        }
    }

    pub(super) fn paint_card(&self, c: &mut Canvas, hit: Hit, marked: bool, g: &Group, second: &str, card: Rect) {
        let s = self.scale;
        let (r, lift) = (self.cover_of(card), self.warm(hit));
        let old = self.look.is_classic();
        if marked && !old {
            c.round(card.inset(-6.0 * s, -6.0 * s), 10.0 * s, self.look.accent.alpha(0.30));
        }
        let by = (5.0 * lift * s).round();
        let r = r.inset(-by, -by);
        let radius = r.w * 0.12;
        if lift > 0.0 {
            for i in [3.0, 2.0, 1.0] {
                let i: f32 = i * s;
                c.round(Rect::new(r.x - i, r.y + i + s, r.w + 2.0 * i, r.h + i), radius + i, rgb(0, 0, 0).alpha(0.07 * lift));
            }
        }
        let light = 0.14 * lift;
        self.paint_cover(c, g.art.as_ref(), r, radius, light, |c| {
            self.paint_tile(c, color_of(&g.key), r, radius, light);
            self.paint_letters(c, if g.key.is_empty() { "" } else { &g.name }, r, card.w);
        });
        self.deeper(c, r);
        let y = card.y + card.w;
        let (font, name) = (self.font(13.0, Weight::Semibold), Rect::new(card.x, y + 6.0 * s, card.w, 18.0 * s));
        if marked && old {
            let wide = (c.text.width(font, &g.name) as f32 + 4.0 * s).min(name.w + 2.0 * s);
            c.round(Rect::new(name.x - 2.0 * s, name.y + s, wide, name.h - 2.0 * s), 0.0, self.look.accent);
        }
        c.text(font, &g.name, name, if marked && old { WHITE } else { self.look.text }, Align::Left);
        c.text(self.font(12.0, Weight::Regular), second, Rect::new(card.x, y + 24.0 * s, card.w, 16.0 * s), self.look.subtle, Align::Left);
    }

    /// The cards go softly under the head.
    pub(super) fn paint_fade(&self, c: &mut Canvas, l: &Places) {
        if self.look.is_classic() {
            return;
        }
        let (high, k) = ((28.0 * self.scale).round(), (self.scroll / (24.0 * self.scale)).min(1.0));
        if k > 0.0 {
            for i in 0..high as usize {
                c.fill(Rect::new(l.card.x, l.list.y + i as f32, l.card.w, 1.0), self.look.card.alpha(0.92 * k * (1.0 - i as f32 / high)));
            }
        }
    }

    /// The first letters of a name on its tile, or a note.
    pub(super) fn paint_letters(&self, c: &mut Canvas, name: &str, r: Rect, wide: f32) {
        // There a missing cover is a disc, whatever its name is.
        if self.look.is_classic() {
            return;
        }
        let letters = letters(name);
        if letters.is_empty() {
            c.icon(Icon::Note, r, r.w * 0.5, if self.look.is_cyber() { self.look.accent.alpha(0.6) } else { WHITE.alpha(0.3) });
        } else if self.look.is_cyber() {
            c.text(self.font(wide / self.scale * 0.32, Weight::Semibold), &letters, r, self.look.accent.alpha(0.88), Align::Centre);
        } else {
            c.text(self.font(wide / self.scale * 0.4, Weight::Semibold), &letters, r, WHITE.alpha(0.55), Align::Centre);
        }
    }

    /// The covers that stand for this page: one, or four of different albums.
    fn faces(&self) -> Vec<Face<'_>> {
        match (&self.rows, &self.view) {
            (Rows::Songs(songs), View::Album(key)) => songs.first().map(|t| Face(Some(t), key.clone(), &t.album)).into_iter().collect(),
            (Rows::Songs(songs), View::Artist(key)) => songs.first().map(|t| Face(Some(t), key.clone(), &t.album_artist)).into_iter().collect(),
            (Rows::Songs(_), View::Playlist(_)) if let Some(drawn) = &self.pictured => vec![Face(Some(drawn), String::new(), "")],
            (Rows::Songs(songs), View::Playlist(_)) => {
                let mut seen = HashSet::new();
                let mut face = |t| Some(Face(Some(t), album_key(t), &t.album)).filter(|f| seen.insert(f.1.clone()));
                songs.iter().take(60).filter_map(&mut face).take(4).collect()
            }
            (Rows::Groups(groups), View::Albums | View::Artists) if self.on.is_none() => groups.iter().map(|g| Face(g.art.as_ref(), g.key.clone(), &g.name)).take(4).collect(),
            _ => vec![],
        }
    }

    /// They, in a square; false if there are none.
    pub(super) fn paint_faces(&self, c: &mut Canvas, r: Rect, radius: f32) -> bool {
        let faces = self.faces();
        let Some(Face(song, key, name)) = faces.first() else { return false };
        if faces.len() == 4 {
            if let Some(four) = self.four(&faces, r.w as u32, radius) {
                c.image(&four, r.x, r.y, 1.0);
            }
            self.deeper(c, r);
            return true;
        }
        self.paint_cover(c, *song, r, radius, 0.0, |c| {
            self.paint_tile(c, color_of(key), r, radius, 0.0);
            self.paint_letters(c, name, r, r.w);
        });
        self.deeper(c, r);
        true
    }

    /// It has just been opened: its cover goes along.
    pub(super) fn may_fly(&self, i: usize) -> Option<Fly> {
        let list = self.places().list;
        if let Rows::Groups(groups) = &self.rows && self.is_grid() && self.seen(list).contains(&i) {
            return self.flight(groups[i].art.as_ref()?, self.card(list, i));
        }
        None
    }

    /// From a card of this song.
    pub(super) fn flight(&self, song: &Arc<Track>, card: Rect) -> Option<Fly> {
        (!self.motion.calm && self.has_cover(song)).then(|| Fly { song: song.clone(), from: self.cover_of(card) })
    }

    pub(super) fn paint_fly(&self, c: &mut Canvas, l: &Places) {
        let Some(fly) = self.flies.as_ref().filter(|_| self.motion.moves(Thing::Fly)) else { return };
        let k = self.motion.at(Thing::Fly, 1.0);
        let between = |a: f32, b: f32| a + (b - a) * k;
        let (from, to) = (fly.from, l.art);
        let r = Rect::new(between(from.x, to.x).round(), between(from.y, to.y).round(), between(from.w, to.w).round(), between(from.w, to.w).round());
        let shows = 1.0 - ((k - 0.72) / 0.28).max(0.0);
        self.paint_shown(c, &fly.song, r, r.w * 0.12, shows);
    }

    /// A tile in one of the colors, for what has no cover.
    fn paint_tile(&self, c: &mut Canvas, which: u32, r: Rect, radius: f32, light: f32) {
        if self.look.is_cyber() {
            return self.paint_plate(c, r, radius, light);
        }
        if self.look.is_classic() {
            return self.no_cover(c, r);
        }
        let (from, to) = colors(self.look.accent, which);
        if light > 0.0 {
            if let Some(tile) = tile(r.w as u32, self.look.shape(), radius, from, to, light) {
                c.image_inside(&tile, r.x, r.y, 1.0);
            }
            return;
        }
        let mut t = self.thumbs.borrow_mut();
        let made = t.tiles.entry((which, r.w as u32)).or_insert_with(|| tile(r.w as u32, self.look.shape(), radius, from, to, 0.0));
        if let Some(tile) = made {
            c.image_inside(tile, r.x, r.y, 1.0);
        }
    }

    /// The same plate as a picture.
    pub(super) fn plate(&self, size: u32) -> Option<Pixmap> {
        let mut picture = Pixmap::new(size, size)?;
        let mut text = crate::text::Text::new();
        let r = Rect::new(0.0, 0.0, size as f32, size as f32);
        let mut c = Canvas::new(picture.data_mut(), size, size, &mut text)?;
        if self.look.is_classic() { self.no_cover(&mut c, r) } else { self.paint_plate(&mut c, r, 0.0, 0.0) }
        Some(picture)
    }

    /// Four covers beside and under each other.
    fn four(&self, faces: &[Face], size: u32, radius: f32) -> Option<Pixmap> {
        let part = size / 2;
        let mut all = Pixmap::new(size, size)?;
        for (i, Face(song, key, _)) in faces.iter().enumerate() {
            let (from, to) = colors(self.look.accent, color_of(key));
            let there = song.and_then(|t| self.with_cover(t, |p| fitted(p, size - part, Shape::Round, 0.0, 0.0))).flatten();
            let there = there.or_else(|| (self.look.style != Style::Modern).then(|| self.plate(size - part)).flatten());
            let one = there.or_else(|| tile(size - part, Shape::Round, 0.0, from, to, 0.0))?;
            let (x, y) = ((i % 2) as u32 * part, (i / 2) as u32 * part);
            all.draw_pixmap(x as i32, y as i32, one.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        }
        fitted(&all, size, self.look.shape(), radius, 0.0)
    }
}

#[cfg(test)]
mod tests;
