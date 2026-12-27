//! The pictures that a playlist can have instead of a cover of its songs, and the dialog where one is chosen.

use super::dialog::{Dialog, Spots, What};
use super::*;
use crate::change::ListName;
use crate::drawn;

/// None, those that are drawn, and the cassette with the list's name.
const MANY: usize = drawn::MANY as usize + 2;
const COLUMNS: usize = 9;

/// What a playlist's picture is kept by. For those of an iPod the other Mixtape has the same.
pub fn picture_key(place: &Place, pid: u64) -> String {
    if place.is_some() { format!("pl:{pid:X}") } else { format!("here:{pid}") }
}

pub(super) fn number(tile: usize) -> Option<u32> {
    match tile {
        0 => None,
        i if i == MANY - 1 => Some(drawn::CASSETTE),
        i => Some(i as u32 - 1),
    }
}

fn tile_of(which: Option<u32>) -> usize {
    (0..MANY).find(|i| number(*i) == which).unwrap_or(0)
}

impl Ui {
    /// The picture that was chosen for it, as if it were a song with that cover.
    pub(super) fn picture_of(&self, list: &List) -> Option<Arc<Track>> {
        self.list_pictures.get(&picture_key(&self.place(), list.pid)).filter(|_| list.pid != 0).map(|id| drawn::song(*id, &list.name))
    }

    pub(super) fn ask_picture(&mut self, place: Place, list: ListName) {
        let now = self.list_pictures.get(&picture_key(&place, list.0)).copied();
        let title = say!("Cover for “{}”", list.1);
        self.dialog = Some(Dialog::new(place, What::Picture(list, now), title, t("Use cover")));
    }

    pub fn ask_picture_of_first(&mut self) {
        if let Some(list) = self.lists().first().map(|l| (l.pid, l.name.clone())) {
            self.ask_picture(self.place(), list);
        }
    }

    pub(super) fn set_picture(&mut self, place: &Place, pid: u64, which: Option<u32>, acts: &mut Vec<Act>) {
        let key = picture_key(place, pid);
        let before = match which {
            Some(id) => self.list_pictures.insert(key, id),
            None => self.list_pictures.remove(&key),
        };
        if before != which {
            acts.push(Act::Pictures);
            self.refill(true);
        }
    }

    // ---- where things are ----

    pub(super) fn picture_spots(&self) -> Spots {
        let s = |v: f32| (v * self.scale).round();
        let tiles = |n: usize| n as f32 * s(62.0) + (n - 1) as f32 * s(10.0);
        let (w, h) = (tiles(COLUMNS) + s(40.0), s(56.0) + tiles(MANY.div_ceil(COLUMNS)) + s(66.0));
        let all = Rect::new(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), w, h);
        let go = Rect::new(all.right() - s(20.0) - s(120.0), all.bottom() - s(48.0), s(120.0), s(32.0));
        Spots { all, lines: vec![], stars: None, cancel: Rect::new(go.x - s(106.0), go.y, s(96.0), s(32.0)), go, other: None, rules: None, choices: None, pad: None }
    }

    fn tile(&self, all: Rect, i: usize) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        Rect::new(all.x + s(20.0) + (i % COLUMNS) as f32 * (s(62.0) + s(10.0)), all.y + s(56.0) + (i / COLUMNS) as f32 * (s(62.0) + s(10.0)), s(62.0), s(62.0))
    }

    pub(super) fn picture_hit(&self, all: Rect, p: (f32, f32)) -> Option<Hit> {
        (0..MANY).find(|i| self.tile(all, *i).has(p)).map(|i| Hit::Picture(i as u8))
    }

    /// The arrows go from one to the other. True if the key was for that.
    pub(super) fn picture_key_down(&mut self, key: Key) -> bool {
        let Some(Dialog { what: What::Picture(_, which), .. }) = &mut self.dialog else { return false };
        let i = tile_of(*which);
        *which = number(match key {
            Key::Left => i.saturating_sub(1),
            Key::Right => (i + 1).min(MANY - 1),
            Key::Up => i.checked_sub(COLUMNS).unwrap_or(i),
            Key::Down => Some(i + COLUMNS).filter(|i| *i < MANY).unwrap_or(i),
            Key::Home => 0,
            Key::End => MANY - 1,
            Key::Tab | Key::Space => i,
            _ => return false,
        });
        true
    }

    pub(super) fn paint_pictures(&self, c: &mut Canvas, all: Rect, name: &str, which: Option<u32>) {
        let s = self.scale;
        for i in 0..MANY {
            let (r, hit) = (self.tile(all, i), Hit::Picture(i as u8));
            if number(i) == which || self.hover == hit {
                let wide = (if number(i) == which { 3.0 } else { 2.0 } * s).round();
                c.round(r.inset(-wide, -wide), 10.0 * s + wide, if number(i) == which { self.look.accent } else { self.look.edge });
            }
            match number(i) {
                Some(id) => drop(self.paint_thumb(c, &drawn::song(id, name), r, 10.0)),
                None => {
                    c.round(r, 10.0 * s, self.look.card);
                    c.text(self.font(13.0, Weight::Semibold), t("Default"), r, self.look.subtle, Align::Centre);
                    self.deeper(c, r);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
