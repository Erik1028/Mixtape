//! What plays next: the songs that were wished for, what the list goes on with, and what was heard before. In a wide
//! window it stands at the right; else it opens under its button.

use super::*;

const HEAD: f32 = 48.0;
const PLAYS: f32 = 56.0;
const SONG: f32 = 46.0;
const CAPTION: f32 = 30.0;

/// A song is dragged to another place among those that wait: which one, and where the mouse has it.
pub(super) struct Drag {
    pub from: usize,
    pub start: f32,
    pub y: f32,
    pub moves: bool,
}

/// One thing in it, from above.
pub(super) enum Entry<'a> {
    Caption(&'static str),
    Plays(&'a Arc<Track>),
    /// It was wished for; or it just comes; or it was heard. With its place there.
    Song(Hit, &'a Arc<Track>),
    Nothing(&'static str, &'static str),
}

impl Entry<'_> {
    fn high(&self) -> f32 {
        match self {
            Entry::Caption(_) => CAPTION,
            Entry::Plays(_) => PLAYS,
            Entry::Song(..) => SONG,
            Entry::Nothing(..) => 76.0,
        }
    }
}

impl Ui {
    /// There is room for it at the side.
    pub(super) fn is_wide(&self) -> bool {
        self.size.0 >= 1120.0 * self.scale
    }

    pub(super) fn has_side(&self) -> bool {
        self.side && self.is_wide()
    }

    /// What waits now, what comes after it, and what was heard. A song that is just being dragged may have another place.
    pub fn set_queue(&mut self, waiting: Vec<Arc<Track>>, coming: Vec<Arc<Track>>, heard: &[Arc<Track>]) {
        if let Some(mut drag) = self.drag.take()
            && let Some(taken) = self.waiting.get(drag.from)
            && let Some(place) = waiting.iter().position(|t| t.path == taken.path)
        {
            drag.from = place;
            self.drag = Some(drag);
        }
        (self.waiting, self.coming, self.heard) = (waiting, coming, heard.to_vec());
    }

    fn entries(&self) -> Vec<Entry<'_>> {
        let mut all = vec![];
        if self.past {
            if self.heard.is_empty() {
                all.push(Entry::Nothing(t("Nothing yet"), t("Songs that were heard are listed here.")));
            }
            all.extend(self.heard.iter().enumerate().map(|(i, t)| Entry::Song(Hit::Heard(i as u16), t)));
            return all;
        }
        if let Some(track) = &self.now.track {
            all.extend([Entry::Caption(t("NOW PLAYING")), Entry::Plays(track)]);
        }
        if !self.waiting.is_empty() {
            all.push(Entry::Caption(t("YOUR QUEUE")));
            all.extend(self.waiting.iter().enumerate().map(|(i, t)| Entry::Song(Hit::Waits(i as u16), t)));
        }
        if !self.coming.is_empty() {
            all.push(Entry::Caption(t("THEN")));
            all.extend(self.coming.iter().enumerate().map(|(i, t)| Entry::Song(Hit::Comes(i as u16), t)));
        } else if self.waiting.is_empty() {
            all.push(Entry::Nothing(t("Nothing queued"), t("Right-click a song and choose “Add to queue”.")));
        }
        all
    }

    /// Without the scale.
    pub(super) fn queue_height(&self) -> f32 {
        HEAD + self.entries().iter().map(Entry::high).sum::<f32>() + 10.0
    }

    fn queue_list(&self, all: Rect) -> Rect {
        let s = self.scale;
        Rect::new(all.x + 8.0 * s, all.y + HEAD * s, all.w - 16.0 * s, all.h - (HEAD + 8.0) * s)
    }

    /// Where it is now, at the side or under its button.
    fn queue_room(&self) -> Option<Rect> {
        if self.flyout == Some(Flyout::Queue) { Some(self.panel(Flyout::Queue)) } else { self.places().side }
    }

    pub(super) fn most_queue_scroll(&self) -> f32 {
        self.queue_room().map_or(0.0, |r| ((self.queue_height() - HEAD - 10.0) * self.scale - self.queue_list(r).h).max(0.0))
    }

    fn queue_tabs(&self, all: Rect) -> [Rect; 2] {
        let s = self.scale;
        [(12.0, 74.0), (90.0, 74.0)].map(|(x, w)| Rect::new(all.x + x * s, all.y + 11.0 * s, w * s, 28.0 * s))
    }

    fn queue_clear(&self, all: Rect) -> Rect {
        let s = self.scale;
        Rect::new(all.right() - 72.0 * s, all.y + 11.0 * s, 60.0 * s, 28.0 * s)
    }

    /// Each entry with where it is.
    pub(super) fn queue_rows(&self, all: Rect) -> Vec<(Entry<'_>, Rect)> {
        let (s, list) = (self.scale, self.queue_list(all));
        let mut y = list.y - self.queue_scroll.0;
        self.entries().into_iter().map(|e| {
            let r = Rect::new(list.x, y.round(), list.w, e.high() * s);
            y += r.h;
            (e, r)
        }).collect()
    }

    fn queue_cross(&self, row: Rect) -> Rect {
        Rect::new(row.right() - 34.0 * self.scale, row.y, 34.0 * self.scale, row.h)
    }

    pub(super) fn queue_hit(&self, all: Rect, p: (f32, f32)) -> Hit {
        if let Some(i) = self.queue_tabs(all).iter().position(|r| r.has(p)) {
            return Hit::QueueTab(i as u8);
        }
        if self.queue_clear(all).has(p) && !self.past && !self.waiting.is_empty() {
            return Hit::QueueClear;
        }
        if !self.queue_list(all).has(p) {
            return Hit::Panel;
        }
        self.queue_rows(all).into_iter().find(|(_, r)| r.has(p)).map_or(Hit::Panel, |(e, r)| match e {
            Entry::Song(Hit::Waits(i), _) if self.queue_cross(r).has(p) => Hit::QueueDrop(i),
            Entry::Song(hit, _) => hit,
            _ => Hit::Panel,
        })
    }

    /// Where a song that is dragged would come to be: before the one that is there now.
    pub(super) fn drop_place(&self, all: Rect, y: f32) -> usize {
        let rows = self.queue_rows(all);
        rows.iter().filter(|(e, r)| matches!(e, Entry::Song(Hit::Waits(_), _)) && r.y + r.h / 2.0 < y).count()
    }

    pub(super) fn click_queue(&mut self, hit: Hit, double: bool, p: (f32, f32), acts: &mut Vec<Act>) {
        match hit {
            Hit::QueueTab(i) => (self.past, self.queue_scroll) = (i == 1, (0.0, 0.0)),
            Hit::QueueClear => acts.push(Act::QueueClear),
            Hit::QueueDrop(i) => acts.push(Act::QueueDrop(i as usize)),
            Hit::Waits(i) if double => acts.push(Act::QueuePlay(i as usize, true)),
            Hit::Comes(i) if double => acts.push(Act::QueuePlay(i as usize, false)),
            Hit::Heard(i) if double => acts.extend(self.heard.get(i as usize).map(|t| Act::Play(vec![t.clone()], 0))),
            Hit::Waits(i) => {
                self.drag = Some(Drag { from: i as usize, start: p.1, y: p.1, moves: false });
                self.held = hit;
            }
            _ => {}
        }
    }

    pub(super) fn drag_queue(&mut self, p: (f32, f32)) {
        let near = 5.0 * self.scale;
        if let Some(drag) = &mut self.drag {
            drag.y = p.1;
            drag.moves |= (p.1 - drag.start).abs() > near;
        }
        // At the edges the list comes along.
        if let Some(list) = self.queue_room().map(|r| self.queue_list(r)) {
            let by = if p.1 < list.y + 12.0 * self.scale { -1.0 } else if p.1 > list.bottom() - 12.0 * self.scale { 1.0 } else { 0.0 };
            self.scroll_queue(by * 0.3);
        }
    }

    pub(super) fn drop_queue(&mut self, acts: &mut Vec<Act>) {
        let Some(drag) = self.drag.take().filter(|d| d.moves) else { return };
        let Some(all) = self.queue_room() else { return };
        let to = self.drop_place(all, drag.y);
        let to = if to > drag.from { to - 1 } else { to };
        if to != drag.from {
            acts.push(Act::QueueMove(drag.from, to));
        }
    }

    /// Down is positive, in songs.
    pub(super) fn scroll_queue(&mut self, songs: f32) {
        self.queue_scroll.1 = (self.queue_scroll.1 + songs * SONG * self.scale).clamp(0.0, self.most_queue_scroll());
    }

    pub(super) fn paint_side(&self, c: &mut Canvas, l: &Places) {
        let Some(r) = l.side else { return };
        c.round(r, 10.0 * self.scale, self.look.card);
        if self.look.is_classic() {
            self.raised(c, r);
        }
        self.paint_queue(c, r);
        self.frame(c, r, 10.0);
    }

    pub(super) fn paint_queue(&self, c: &mut Canvas, all: Rect) {
        let s = self.scale;
        for (i, (name, r)) in [t("Up next"), t("History")].iter().zip(self.queue_tabs(all)).enumerate() {
            let (is, warm) = (self.past == (i == 1), self.warm(Hit::QueueTab(i as u8)));
            if self.look.is_classic() {
                let at = self.plate_of(c, r.inset(1.0 * s, 2.0 * s), self.pressed == Hit::QueueTab(i as u8), is, false);
                c.text(self.font(13.0, Weight::Regular), name, at, self.look.text, Align::Centre);
                continue;
            }
            if is || warm > 0.0 {
                c.round(r, 7.0 * s, if is { self.look.accent.alpha(0.28) } else { self.look.hover.alpha(warm) });
            }
            c.text(self.font(13.5, if is { Weight::Semibold } else { Weight::Regular }), name, r, if is { self.look.text } else { mix(self.look.subtle, self.look.text, warm) }, Align::Centre);
        }
        if !self.past && !self.waiting.is_empty() {
            c.text(self.font(13.0, Weight::Regular), t("Clear"), self.queue_clear(all), mix(self.look.subtle, self.look.text, self.warm(Hit::QueueClear)), Align::Centre);
        }
        let list = self.queue_list(all);
        if self.look.is_classic() {
            let r = Rect::new(all.x + 5.0 * s, list.y - 3.0 * s, all.w - 10.0 * s, list.h + 6.0 * s);
            self.hollow(c, r);
        }
        c.inside(list, PLAYS * s, |c| self.paint_entries(c, all, list));
        let most = self.most_queue_scroll();
        if most > 0.0 {
            let long = (list.h * list.h / (list.h + most)).max(30.0 * s);
            c.round(Rect::new(all.right() - 6.0 * s, list.y + (list.h - long) * self.queue_scroll.0 / most, 3.0 * s, long), 1.5 * s, self.look.thumb);
        }
    }

    fn paint_entries(&self, c: &mut Canvas, all: Rect, list: Rect) {
        let s = self.scale;
        let (plain, small, tiny) = (self.font(14.0, Weight::Regular), self.font(12.5, Weight::Regular), self.font(11.5, Weight::Regular));
        let drag = self.drag.as_ref().filter(|d| d.moves);
        for (entry, r) in self.queue_rows(all) {
            if r.bottom() < list.y || r.y > list.bottom() {
                continue;
            }
            let song = |c: &mut Canvas, t: &Arc<Track>, r: Rect, art: f32, color: Color, room: f32| {
                let a = Rect::new(r.x + 8.0 * s, (r.y + (r.h - art * s) / 2.0).round(), (art * s).round(), (art * s).round());
                self.paint_thumb(c, t, a, 5.0);
                let x = a.right() + 11.0 * s;
                let wide = r.right() - room * s - x;
                let y = r.y + r.h / 2.0;
                c.text(self.font(13.5, Weight::Semibold), &t.title, Rect::new(x, y - 19.0 * s, wide, 19.0 * s), color, Align::Left);
                c.text(small, &t.artist, Rect::new(x, y, wide, 17.0 * s), self.look.subtle, Align::Left);
            };
            match entry {
                Entry::Caption(text) => {
                    let r = Rect::new(r.x + 9.0 * s, r.y + 6.0 * s, r.w, r.h - 6.0 * s);
                    if self.look.is_cyber() { self.caption(c, text, r) } else { c.text(tiny, text, r, self.look.faint, Align::Left); }
                }
                Entry::Plays(t) => {
                    c.round(r.inset(0.0, 1.0 * s), 7.0 * s, if self.look.is_classic() { old::HALF } else { self.look.accent.alpha(0.16) });
                    song(c, t, r, 40.0, self.look.bright, 10.0);
                }
                Entry::Song(hit, t) => {
                    let taken = drag.is_some_and(|d| hit == Hit::Waits(d.from as u16));
                    let over = self.hover == hit || matches!((hit, self.hover), (Hit::Waits(a), Hit::QueueDrop(b)) if a == b);
                    if over && drag.is_none() && !self.look.is_classic() || taken {
                        c.round(r.inset(0.0, 1.0 * s), 7.0 * s, self.look.hover);
                    }
                    let can_go = matches!(hit, Hit::Waits(_)) && over && drag.is_none();
                    let faint = !matches!(hit, Hit::Waits(_)) && !over;
                    song(c, t, r, 34.0, if taken { self.look.faint } else if faint { mix(self.look.text, self.look.subtle, 0.5) } else { self.look.text }, if can_go { 38.0 } else { 58.0 });
                    if can_go {
                        c.icon(Icon::Clear, self.queue_cross(r), 14.0 * s, if matches!(self.hover, Hit::QueueDrop(_)) { self.look.text } else { self.look.faint });
                    } else {
                        c.text(small, &clock(t.seconds), Rect::new(r.right() - 54.0 * s, r.y, 46.0 * s, r.h), self.look.faint, Align::Right);
                    }
                }
                Entry::Nothing(big, note) => {
                    c.text(plain, big, Rect::new(r.x, r.y + 20.0 * s, r.w, 22.0 * s), self.look.subtle, Align::Centre);
                    c.text(small, note, Rect::new(r.x, r.y + 42.0 * s, r.w, 20.0 * s), self.look.faint, Align::Centre);
                }
            }
        }
        if let Some(drag) = drag {
            self.paint_between(c, all, self.drop_place(all, drag.y));
        }
    }

    /// Between which two of those that wait a song would come. False if none waits.
    fn paint_between(&self, c: &mut Canvas, all: Rect, to: usize) -> bool {
        let (s, list) = (self.scale, self.queue_list(all));
        let rows: Vec<Rect> = self.queue_rows(all).iter().filter(|(e, _)| matches!(e, Entry::Song(Hit::Waits(_), _))).map(|e| e.1).collect();
        let y = rows.get(to).map(|r| r.y).or(rows.last().map(|r| r.bottom()));
        if let Some(y) = y {
            c.round(Rect::new(list.x + 6.0 * s, y.clamp(list.y, list.bottom()) - s, list.w - 12.0 * s, 2.0 * s), s, self.look.bright);
        }
        y.is_some()
    }

    /// Songs from the list are held over it.
    pub(super) fn paint_queue_goal(&self, c: &mut Canvas, to: usize) {
        if let Some(all) = self.queue_room() && !self.paint_between(c, all, to) {
            c.outline(all.inset(2.0 * self.scale, 2.0 * self.scale), 9.0 * self.scale, self.look.bright);
        }
    }
}
