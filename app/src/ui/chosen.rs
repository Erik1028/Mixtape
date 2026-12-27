//! Several songs of a list at once: how they are selected, and the bar under the list that says what can be done with
//! them.

use super::*;
use mixtape_core::pictures::Listed;
use std::collections::BTreeSet;

/// What a photo is known by in the list.
pub(super) fn name_of_photo(l: &Listed) -> PathBuf {
    format!("{} {:?} {}", l.id, l.taken, l.original).into()
}

/// What is on the bar.
pub(super) const TO_LIST: u8 = 0;
pub(super) const NEXT: u8 = 1;
pub(super) const QUEUE: u8 = 2;
pub(super) const OUT: u8 = 3;
pub(super) const NONE: u8 = 4;

/// So much of the list's room the bar takes.
pub(super) const ROOM: f32 = 52.0;
const HIGH: f32 = 42.0;

/// What can be done with a song in this list, besides playing it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Out {
    /// It goes out of the playlist, or off the iPod.
    Remove,
    Delete,
}

impl Ui {
    /// This one alone, or none.
    pub(super) fn choose(&mut self, i: Option<usize>) {
        (self.selected, self.anchor, self.taken) = (i, i, false);
        self.several.clear();
    }

    pub(super) fn is_chosen(&self, i: usize) -> bool {
        self.selected == Some(i) || self.several.contains(&i)
    }

    /// More than one of them can be selected.
    pub(super) fn can_be_several(&self) -> bool {
        matches!(self.rows, Rows::Songs(_) | Rows::Photos(_))
    }

    /// Of these there are none in playlists or in the queue.
    pub(super) fn is_no_music(&self) -> bool {
        matches!(self.view, View::Videos | View::Photos)
    }

    /// In the list's order.
    pub(super) fn chosen_rows(&self) -> Vec<usize> {
        if self.several.is_empty() { self.selected.into_iter().filter(|i| *i < self.rows.len()).collect() } else { self.several.iter().copied().collect() }
    }

    pub(super) fn chosen_songs(&self) -> Vec<Arc<Track>> {
        let Rows::Songs(songs) = &self.rows else { return vec![] };
        self.chosen_rows().into_iter().filter_map(|i| songs.get(i).cloned()).collect()
    }

    /// These; `at` is the one that was named last. The bar takes some of the list's room: it still has to be seen.
    pub(super) fn choose_rows(&mut self, rows: BTreeSet<usize>, at: usize) {
        self.taken = false;
        let near = || rows.range(at..).next().or(rows.range(..at).next_back()).copied();
        (self.selected, self.several) = (near(), if rows.len() > 1 { rows } else { BTreeSet::new() });
        if self.several.contains(&at) {
            self.bring_up(at);
        } else {
            self.target = self.target.min(self.most_scroll());
        }
    }

    /// All from where it began to here; `more`: besides those that are selected already.
    pub(super) fn choose_to(&mut self, i: usize, more: bool) {
        let from = self.anchor.filter(|a| *a < self.rows.len()).unwrap_or(i);
        let mut rows: BTreeSet<usize> = (from.min(i)..=from.max(i)).collect();
        if more {
            rows.extend(self.chosen_rows());
        }
        self.choose_rows(rows, i);
        self.anchor = Some(from);
    }

    /// One more, or one less.
    pub(super) fn choose_too(&mut self, i: usize) {
        let mut rows: BTreeSet<usize> = self.chosen_rows().into_iter().collect();
        if !rows.remove(&i) {
            rows.insert(i);
        }
        self.choose_rows(rows, i);
        self.anchor = Some(i);
    }

    pub(super) fn choose_all(&mut self) {
        let n = self.rows.len();
        if self.can_be_several() && n > 0 && !self.hides_page() {
            self.typing = false;
            let at = self.selected.unwrap_or(0).min(n - 1);
            (self.selected, self.anchor) = (Some(at), Some(at));
            self.several = if n > 1 { (0..n).collect() } else { BTreeSet::new() };
            self.target = self.target.min(self.most_scroll());
        }
    }

    /// A song may be in a playlist several times: the how manyth each of these rows is, from 0.
    pub(super) fn whiches(&self, rows: &[usize]) -> Vec<usize> {
        let Rows::Songs(songs) = &self.rows else { return vec![0; rows.len()] };
        let wanted: BTreeSet<usize> = rows.iter().copied().collect();
        let (mut seen, mut found): (HashMap<&Path, usize>, HashMap<usize, usize>) = Default::default();
        for (i, song) in songs.iter().enumerate().take(wanted.last().map_or(0, |l| l + 1)) {
            let n = seen.entry(&song.path).or_default();
            if wanted.contains(&i) {
                found.insert(i, *n);
            }
            *n += 1;
        }
        rows.iter().map(|i| found.get(i).copied().unwrap_or(0)).collect()
    }

    /// What these rows are known by; in a playlist also the how manyth it is.
    pub(super) fn names(&self, rows: &[usize]) -> Vec<(PathBuf, usize)> {
        rows.iter().zip(self.whiches(rows)).filter_map(|(i, which)| Some((self.name_of(*i)?, which))).collect()
    }

    /// The same songs in the list as it is now.
    pub(super) fn find_again(&self, songs: &[(PathBuf, usize)]) -> Vec<Option<usize>> {
        let mut places: HashMap<(&Path, usize), usize> = HashMap::new();
        if let Rows::Songs(rows) = &self.rows {
            let mut seen: HashMap<&Path, usize> = HashMap::new();
            for (i, song) in rows.iter().enumerate() {
                let n = seen.entry(&song.path).or_default();
                places.insert((&song.path, *n), i);
                *n += 1;
            }
        }
        if let Rows::Photos(photos) = &self.rows {
            let photos: HashMap<PathBuf, usize> = photos.iter().enumerate().map(|(i, p)| (name_of_photo(p), i)).collect();
            return songs.iter().map(|(name, _)| photos.get(name).copied()).collect();
        }
        if let Rows::Groups(groups) = &self.rows {
            places.extend(groups.iter().enumerate().map(|(i, g)| ((Path::new(&g.key), 0), i)));
        }
        songs.iter().map(|(path, which)| places.get(&(path.as_path(), *which)).copied()).collect()
    }

    // ---- the bar ----

    pub(super) fn has_bar(&self) -> bool {
        self.several.len() > 1 && !self.hides_page()
    }

    /// Whether songs of this list can be taken out of it, or be deleted.
    pub(super) fn out(&self) -> Option<Out> {
        match &self.view {
            View::Playlist(key) => self.list(key).filter(|l| self.is_free(&self.place(), l)).map(|_| Out::Remove),
            View::Playlists | View::Files => None,
            View::Photos => self.keeps_photos().is_none().then_some(Out::Delete),
            _ => self.ipod().filter(|i| i.refuses.is_none()).map(|_| Out::Delete),
        }
    }

    fn can_be_listed(&self) -> bool {
        self.view != View::Files && !self.is_no_music()
    }

    fn bar(&self, l: &Places) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        Rect::new(l.list.x, l.list.bottom() + s(6.0), l.list.w, s(HIGH))
    }

    pub(super) fn bar_hit(&self, p: (f32, f32)) -> Option<Hit> {
        let spots = self.bar_spots.borrow();
        let all = spots.first().filter(|_| self.has_bar())?.1;
        all.has(p).then(|| spots[1..].iter().find(|(_, r)| r.has(p)).map_or(Hit::BarRoom, |(which, _)| Hit::Bar(*which)))
    }

    pub fn is_on_bar(&self, p: (f32, f32)) -> bool {
        matches!(self.hit(p), Hit::Bar(_))
    }

    pub(super) fn click_bar(&mut self, which: u8, acts: &mut Vec<Act>) {
        let there = || self.chosen_songs().into_iter().filter(|t| !t.gone).collect::<Vec<_>>();
        match which {
            NEXT | QUEUE => {
                let songs = there();
                if songs.is_empty() {
                    self.say(t("The files of these songs are missing").into());
                } else {
                    acts.push(Act::Queue(songs, which == NEXT));
                }
            }
            OUT => self.delete(acts),
            TO_LIST => {
                let button = self.bar_spots.borrow().iter().skip(1).find(|b| b.0 == TO_LIST).map(|b| b.1);
                if let Some(r) = button {
                    self.menu_of_lists((r.x, r.y - 6.0 * self.scale), true, self.chosen_songs());
                }
            }
            _ => self.choose(self.selected),
        }
    }

    /// What it says, and what of it there is room for.
    pub(super) fn paint_bar(&self, c: &mut Canvas, l: &Places) {
        self.bar_spots.borrow_mut().clear();
        if !self.has_bar() {
            return;
        }
        let (s, n) = (self.scale, self.several.len());
        let font = self.font(13.0, Weight::Semibold);
        let out = self.out().map(|o| (OUT, if o == Out::Remove { t("Remove") } else { t("Delete…") }));
        let room = self.bar(l);
        let mut parts: (String, Vec<(u8, &str)>) = Default::default();
        let mut wide = 0.0;
        for step in 0..4 {
            let label = if step < 2 { match self.view { View::Photos => say!("{} photos selected", n), View::Videos => say!("{} videos selected", n), _ => say!("{} songs selected", n) } } else { n.to_string() };
            let mut buttons = if step == 0 { vec![(TO_LIST, t("Add to playlist")), (NEXT, t("Play next")), (QUEUE, t("Add to queue"))] } else { vec![(TO_LIST, t("Playlist\u{4}button")), (NEXT, t("Next\u{4}button")), (QUEUE, t("Queue\u{4}button"))] };
            buttons.retain(|b| (b.0 != TO_LIST || self.can_be_listed()) && (b.0 == TO_LIST || !self.is_no_music()) && (b.0 != QUEUE || step < 3));
            buttons.extend(out);
            let width = |c: &mut Canvas, (which, text): &(u8, &str)| (c.text.width(font, text) as f32 + if *which == TO_LIST { 44.0 } else { 28.0 } * s).ceil();
            wide = 18.0 * s + c.text.width(font, &label) as f32 + 16.0 * s + buttons.iter().map(|b| width(c, b) + 8.0 * s).sum::<f32>() + (5.0 + 13.0 + 26.0 + 10.0) * s;
            parts = (label, buttons);
            if wide <= room.w - 16.0 * s {
                break;
            }
        }
        let (label, buttons) = parts;
        let all = Rect::new((room.x + (room.w - wide) / 2.0).round(), room.y, wide.round(), room.h);
        let mut spots = vec![(NONE, all)];
        let mut x = all.x + 18.0 * s + c.text.width(font, &label) as f32 + 16.0 * s;
        for (which, text) in &buttons {
            let w = (c.text.width(font, text) as f32 + if *which == TO_LIST { 44.0 } else { 28.0 } * s).ceil();
            spots.push((*which, Rect::new(x.round(), all.y + (8.0 * s).round(), w, all.h - 2.0 * (8.0 * s).round())));
            x += w + 8.0 * s;
        }
        let line = x + 5.0 * s;
        spots.push((NONE, Rect::new((line + 8.0 * s).round(), all.y + (8.0 * s).round(), (26.0 * s).round(), (26.0 * s).round())));
        let k = self.motion.at(Thing::Bar, 1.0);
        c.veiled(all.inset(-13.0 * s, -13.0 * s), k, 14.0 * (1.0 - k) * s, |c| {
            if self.look.is_classic() {
                c.fill(all, self.look.card);
                self.raised(c, all);
                c.text(font, &label, Rect::new(all.x + 18.0 * s, all.y, all.w, all.h), self.look.text, Align::Left);
                for (which, r) in &spots[1..] {
                    self.paint_bar_button(c, font, *which, buttons.iter().find(|b| b.0 == *which).map_or("", |b| b.1), *r);
                }
                return;
            }
            for i in [3.0, 2.0, 1.0] {
                let i: f32 = i * s;
                c.round(Rect::new(all.x - i, all.y + s, all.w + 2.0 * i, all.h + i), all.h / 2.0 + i, rgb(0, 0, 0).alpha(0.09));
            }
            c.round(all, all.h / 2.0, self.look.bar);
            c.outline(all, all.h / 2.0, self.look.thumb);
            c.text(font, &label, Rect::new(all.x + 18.0 * s, all.y, all.w, all.h), self.look.text, Align::Left);
            c.fill(Rect::new(line.round(), all.y + 12.0 * s, s.max(1.0).round(), all.h - 24.0 * s), WHITE.alpha(0.12));
            for (which, r) in &spots[1..] {
                self.paint_bar_button(c, font, *which, buttons.iter().find(|b| b.0 == *which).map_or("", |b| b.1), *r);
            }
        });
        *self.bar_spots.borrow_mut() = spots;
    }

    fn paint_bar_button(&self, c: &mut Canvas, font: Font, which: u8, text: &str, r: Rect) {
        let (s, hit) = (self.scale, Hit::Bar(which));
        if self.look.is_classic() {
            let at = self.plate_of(c, r, self.pressed == hit, false, false);
            let front = if which == OUT { self.look.bad } else { self.look.text };
            match which {
                NONE => c.small(&old::CLOSE, at, s.round().max(1.0), None),
                TO_LIST => {
                    c.text(font, text, Rect::new(at.x, at.y, at.w - 16.0 * s, at.h), front, Align::Centre);
                    c.sign(Icon::Unfold, Rect::new(at.right() - 24.0 * s, at.y, 16.0 * s, at.h), 10.0 * s, front);
                }
                _ => drop(c.text(font, text, at, front, Align::Centre)),
            }
            return;
        }
        let (warm, r) = (self.warm(hit), self.pushed(r, hit));
        if which == NONE {
            c.circle(r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 2.0, WHITE.alpha(0.16 * warm));
            c.icon(Icon::Close, r, 11.0 * s, mix(self.look.subtle, self.look.text, warm));
            return;
        }
        let (back, line, front) = match which {
            TO_LIST => (self.look.accent.alpha(0.30 + 0.14 * warm), self.look.accent.alpha(0.5 + 0.2 * warm), self.look.glow),
            OUT => (WHITE.alpha(0.08 + 0.06 * warm), self.look.bad.alpha(0.3 + 0.2 * warm), self.look.bad),
            _ => (WHITE.alpha(0.08 + 0.07 * warm), WHITE.alpha(0.12 + 0.08 * warm), self.look.text),
        };
        c.round(r, 8.0 * s, back);
        c.outline(r, 8.0 * s, line);
        c.text(font, text, Rect::new(r.x + 14.0 * s, r.y, r.w - 14.0 * s, r.h), front, Align::Left);
        if which == TO_LIST {
            c.icon(Icon::Unfold, Rect::new(r.right() - 26.0 * s, r.y, 16.0 * s, r.h), 10.0 * s, front);
        }
    }
}

#[cfg(test)]
mod tests;
