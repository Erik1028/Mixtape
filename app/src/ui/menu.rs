//! The menu of the right mouse button: for a song, an album, an artist, a playlist, the song that plays, and an iPod.

use super::*;

const WIDTH: f32 = 236.0;
const ITEM: f32 = 30.0;
const GAP: f32 = 9.0;
const EDGE: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pick {
    Open,
    Play,
    Shuffle,
    PlayNext,
    Queue,
    Album,
    Artist,
    Copy,
    Reveal,
    Eject,
}

struct Item {
    pick: Pick,
    text: String,
    on: bool,
    /// The first of a group: there is a line above it.
    line: bool,
}

/// What it was opened for. Rows may move while it is open.
enum About {
    Song(usize),
    Group(String),
    Playing,
    Ipod(PathBuf),
}

pub(super) struct Menu {
    at: (f32, f32),
    items: Vec<Item>,
    about: About,
    songs: Vec<Arc<Track>>,
}

impl Menu {
    fn new(at: (f32, f32), about: About, songs: Vec<Arc<Track>>) -> Menu {
        Menu { at, items: vec![], about, songs }
    }

    fn add(&mut self, pick: Pick, text: impl Into<String>, on: bool) {
        self.items.push(Item { pick, text: text.into(), on, line: false });
    }

    /// What is added from here on is a group of its own.
    fn group(&mut self, add: impl FnOnce(&mut Menu)) {
        let n = self.items.len();
        add(self);
        if let Some(first) = self.items.get_mut(n).filter(|_| n > 0) {
            first.line = true;
        }
    }
}

impl Ui {
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    /// True if there was one.
    pub fn close_menu(&mut self) -> bool {
        let was = self.menu.take().is_some();
        if was {
            self.hover = Hit::None;
        }
        was
    }

    /// The right button.
    pub fn mouse_right(&mut self, p: (f32, f32)) {
        if self.question.is_some() || self.held != Hit::None {
            return;
        }
        if self.menu.is_some() {
            if matches!(self.hit(p), Hit::Menu(_) | Hit::MenuEdge) {
                return;
            }
            self.menu = None;
        }
        if self.sounding {
            if self.panel().all.has(p) {
                return;
            }
            self.sounding = false;
        }
        match self.hit(p) {
            Hit::Row(i) => {
                self.selected = Some(i);
                self.open_menu(p, i);
            }
            Hit::Ipod(i) => {
                let mut menu = Menu::new(p, About::Ipod(self.ipods[i as usize].0.root.clone()), vec![]);
                menu.add(Pick::Open, "Open", true);
                menu.group(|m| m.add(Pick::Eject, "Eject", true));
                self.menu = Some(menu);
            }
            _ => {
                if let Some(track) = self.now.track.clone().filter(|_| self.places().deck.has(p)) {
                    let mut menu = Menu::new(p, About::Playing, vec![track]);
                    self.add_places(&mut menu);
                    self.menu = Some(menu);
                }
            }
        }
        self.hover = self.hit(p);
    }

    /// The same by a key, for the selected row.
    pub(super) fn menu_by_key(&mut self) {
        let Some(i) = self.selected.filter(|i| *i < self.rows.len()) else { return };
        self.bring_up(i);
        self.scroll = self.target;
        let l = self.places();
        self.open_menu((l.columns[0].x + 24.0 * self.scale, l.list.y + (i + 1) as f32 * self.row_height() - self.scroll), i);
        self.walk(1);
    }

    fn open_menu(&mut self, at: (f32, f32), row: usize) {
        let mut menu = match &self.rows {
            Rows::Songs(songs) => {
                let Some(track) = songs.get(row) else { return };
                let mut menu = Menu::new(at, About::Song(row), vec![track.clone()]);
                menu.add(Pick::Play, "Play", !track.gone);
                menu
            }
            Rows::Groups(groups) => {
                let Some(group) = groups.get(row) else { return };
                let songs = self.songs_in(&self.inside(&group.key)).into_iter().filter(|t| !t.gone).collect();
                let mut menu = Menu::new(at, About::Group(group.key.clone()), songs);
                menu.add(Pick::Open, "Open", true);
                let any = !menu.songs.is_empty();
                menu.group(|m| {
                    m.add(Pick::Play, "Play", any);
                    m.add(Pick::Shuffle, "Shuffle", any);
                });
                menu
            }
        };
        let any = menu.songs.iter().any(|t| !t.gone);
        menu.add(Pick::PlayNext, "Play next", any);
        menu.add(Pick::Queue, "Add to queue", any);
        if matches!(menu.about, About::Song(_)) {
            self.add_places(&mut menu);
        } else {
            menu.group(|m| self.add_copy(m));
        }
        self.menu = Some(menu);
    }

    /// Where one song can be found, and the iPod it can go to.
    fn add_places(&self, menu: &mut Menu) {
        let track = menu.songs[0].clone();
        let shelf = self.home_of(&track).map_or(&self.here, |i| &self.ipods[i].1);
        let there = |view: View, same: &dyn Fn(&Track) -> bool| (self.view != view || self.home_of(&track) != self.on) && shelf.tracks.iter().any(|t| same(t));
        menu.group(|m| {
            let (album, artist) = (album_key(&track), fold(&track.album_artist));
            if !track.album.is_empty() && there(View::Album(album.clone()), &|t| album_key(t) == album) {
                m.add(Pick::Album, "Go to album", true);
            }
            if !artist.is_empty() && there(View::Artist(artist.clone()), &|t| fold(&t.album_artist) == artist) {
                m.add(Pick::Artist, "Go to artist", true);
            }
        });
        menu.group(|m| {
            self.add_copy(m);
            m.add(Pick::Reveal, "Show in folder", !track.gone);
        });
    }

    fn add_copy(&self, menu: &mut Menu) {
        let Some(ipod) = self.takes_songs().filter(|_| menu.songs.iter().all(|t| self.home_of(t).is_none())) else { return };
        if !menu.songs.is_empty() && ipod.missing(&menu.songs).is_empty() {
            menu.add(Pick::Copy, format!("On “{}” already", ipod.name), false);
        } else {
            menu.add(Pick::Copy, format!("Copy to “{}”…", ipod.name), !menu.songs.is_empty());
        }
    }

    /// The iPod that a song is on.
    fn home_of(&self, track: &Track) -> Option<usize> {
        self.ipods.iter().position(|(i, _)| track.path.starts_with(&i.root))
    }

    /// All of it, and each item, the line above it not included.
    pub(super) fn menu_places(&self, menu: &Menu) -> (Rect, Vec<Rect>) {
        let s = |v: f32| (v * self.scale).round();
        let gaps = menu.items.iter().filter(|i| i.line).count();
        let (w, h) = (s(WIDTH), s(ITEM) * menu.items.len() as f32 + s(GAP) * gaps as f32 + 2.0 * s(EDGE));
        let (room, near) = (self.size, s(8.0));
        let x = menu.at.0.min(room.0 - w - near).max(near);
        // Above the mouse if there is no room under it.
        let y = if menu.at.1 + h + near <= room.1 { menu.at.1 } else { menu.at.1 - h }.min(room.1 - h - near).max(near);
        let all = Rect::new(x.round(), y.round(), w, h);
        let mut top = all.y + s(EDGE);
        let items = menu.items.iter().map(|i| {
            top += if i.line { s(GAP) } else { 0.0 };
            top += s(ITEM);
            Rect::new(all.x + s(EDGE), top - s(ITEM), w - 2.0 * s(EDGE), s(ITEM))
        });
        let items = items.collect();
        (all, items)
    }

    /// None if the mouse is beside it.
    pub(super) fn menu_hit(&self, menu: &Menu, p: (f32, f32)) -> Option<Hit> {
        let (all, items) = self.menu_places(menu);
        let item = items.iter().zip(&menu.items).position(|(r, i)| i.on && r.has(p));
        all.has(p).then(|| item.map_or(Hit::MenuEdge, |i| Hit::Menu(i as u8)))
    }

    /// A click while it is open: on an item, or beside it, which only closes it.
    pub(super) fn click_menu(&mut self, p: (f32, f32), acts: &mut Vec<Act>) {
        match self.hit(p) {
            Hit::Menu(i) => self.pick(i as usize, acts),
            Hit::MenuEdge => {}
            _ => self.menu = None,
        }
        self.hover = self.hit(p);
    }

    pub(super) fn menu_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        match key {
            Key::Up => self.walk(-1),
            Key::Down => self.walk(1),
            Key::Enter | Key::Space => {
                if let Hit::Menu(i) = self.hover {
                    self.pick(i as usize, acts);
                    self.hover = Hit::None;
                }
            }
            Key::Escape | Key::Backspace | Key::Left | Key::Menu => drop(self.close_menu()),
            _ => {}
        }
    }

    /// To the next item that can be chosen, and around.
    fn walk(&mut self, by: isize) {
        let Some(menu) = &self.menu else { return };
        let n = menu.items.len() as isize;
        let from = if let Hit::Menu(i) = self.hover { i as isize } else if by > 0 { -1 } else { n };
        let next = (1..=n).map(|d| (from + by * d).rem_euclid(n)).find(|i| menu.items[*i as usize].on);
        self.hover = next.map_or(Hit::None, |i| Hit::Menu(i as u8));
    }

    fn pick(&mut self, i: usize, acts: &mut Vec<Act>) {
        let Some(menu) = self.menu.take() else { return };
        let Some(item) = menu.items.get(i).filter(|i| i.on) else { return };
        let songs = menu.songs;
        match (item.pick, menu.about) {
            (Pick::Open, About::Ipod(root)) => {
                if let Some(i) = self.ipods.iter().position(|(i, _)| i.root == root) {
                    self.show_ipod(i);
                }
            }
            (Pick::Eject, About::Ipod(root)) => self.eject(root, acts),
            (Pick::Open, About::Group(key)) => {
                if let Rows::Groups(groups) = &self.rows && let Some(i) = groups.iter().position(|g| g.key == key) {
                    self.open(i, acts);
                }
            }
            // The list goes on after it, as with a double click.
            (Pick::Play, About::Song(row)) => {
                let Rows::Songs(rows) = &self.rows else { return };
                let same = |t: &Arc<Track>| t.path == songs[0].path;
                match Some(row).filter(|i| rows.get(*i).is_some_and(same)).or(rows.iter().position(same)) {
                    Some(i) => self.play(i, acts),
                    None => acts.push(Act::Play(songs, 0)),
                }
            }
            (Pick::Play, _) => acts.push(Act::Play(songs, 0)),
            (Pick::Shuffle, _) => acts.push(Act::PlayShuffled(songs)),
            (Pick::PlayNext, _) => acts.push(Act::Queue(songs, true)),
            (Pick::Queue, _) => acts.push(Act::Queue(songs, false)),
            (Pick::Album, _) => self.go_to(&songs[0], View::Album(album_key(&songs[0]))),
            (Pick::Artist, _) => self.go_to(&songs[0], View::Artist(fold(&songs[0].album_artist))),
            (Pick::Copy, _) => self.ask_for(&songs),
            (Pick::Reveal, _) => acts.push(Act::Reveal(songs[0].path.clone())),
            (Pick::Open | Pick::Eject, _) => {}
        }
    }

    fn go_to(&mut self, track: &Track, view: View) {
        self.on = self.home_of(track);
        self.query.clear();
        self.typing = false;
        self.turn(view);
        if let Rows::Songs(songs) = &self.rows && let Some(i) = songs.iter().position(|t| t.path == track.path) {
            self.selected = Some(i);
            self.bring_up(i);
            self.scroll = self.target;
        }
    }

    pub(super) fn paint_menu(&self, c: &mut Canvas) {
        let Some(menu) = &self.menu else { return };
        let (s, (all, items)) = (self.scale, self.menu_places(menu));
        self.paint_shadow(c, all, 9.0);
        c.round(all, 9.0 * s, rgb(24, 30, 52));
        c.outline(all, 9.0 * s, rgb(52, 62, 94));
        for (i, (item, r)) in menu.items.iter().zip(items).enumerate() {
            if item.line {
                c.fill(Rect::new(r.x + 6.0 * s, (r.y - GAP * s / 2.0).round(), r.w - 12.0 * s, s.round().max(1.0)), rgb(52, 62, 94));
            }
            let lit = self.hover == Hit::Menu(i as u8);
            if lit {
                c.round(r, 6.0 * s, ACCENT.alpha(0.34));
            }
            let color = if !item.on { FAINT.alpha(0.7) } else { TEXT };
            c.text(self.font(14.0, Weight::Regular), &item.text, Rect::new(r.x + 12.0 * s, r.y, r.w - 24.0 * s, r.h), color, Align::Left);
        }
    }
}

#[cfg(test)]
mod tests;
