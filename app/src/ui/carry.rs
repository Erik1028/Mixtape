//! Songs that are dragged: to another place in their playlist, into the queue, to a playlist, or onto an iPod.

use super::*;

pub(super) struct Carry {
    /// The row that it was taken by.
    row: usize,
    start: (f32, f32),
    at: (f32, f32),
    pub moves: bool,
    /// If it doesn't move, this row alone is selected afterwards.
    alone: bool,
    /// Known once it moves.
    rows: Vec<usize>,
    songs: Vec<Arc<Track>>,
}

/// Where they would come to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Goal {
    /// In their playlist, before this row.
    Order(usize),
    /// Before the how manyth of the songs that wait.
    Queue(usize),
    /// It is asked which of the playlists.
    Lists(Rect),
    Ipod(usize, Rect),
}

impl Ui {
    /// The button went down on a row: it may be moved now.
    pub(super) fn take(&mut self, row: usize, p: (f32, f32), alone: bool) {
        self.held = Hit::Row(row);
        self.carry = Some(Carry { row, start: p, at: p, moves: false, alone, rows: vec![], songs: vec![] });
    }

    pub fn is_carrying(&self) -> bool {
        self.carry.as_ref().is_some_and(|c| c.moves)
    }

    /// Never mind.
    pub fn let_go(&mut self) -> bool {
        let was = self.is_carrying();
        self.carry = None;
        if matches!(self.held, Hit::Row(_)) {
            self.held = Hit::None;
        }
        was
    }

    pub(super) fn drag_songs(&mut self, p: (f32, f32)) -> bool {
        let near = 5.0 * self.scale;
        let Some(carry) = &mut self.carry else { return false };
        carry.at = p;
        if carry.moves {
            return true;
        }
        if (p.0 - carry.start.0).abs() <= near && (p.1 - carry.start.1).abs() <= near {
            return false;
        }
        let row = carry.row;
        let (rows, songs) = match &self.rows {
            Rows::Songs(_) => (self.chosen_rows(), self.chosen_songs()),
            Rows::Groups(groups) => (vec![], groups.get(row).map_or(vec![], |g| self.songs_in(&self.inside(&g.key)))),
        };
        if songs.is_empty() {
            self.let_go();
            return true;
        }
        if let Some(carry) = &mut self.carry {
            (carry.rows, carry.songs, carry.moves) = (rows, songs, true);
        }
        true
    }

    /// The playlist whose order can be changed: all of it is seen, as it is.
    pub(super) fn orderable(&self) -> Option<ListName> {
        let View::Playlist(key) = &self.view else { return None };
        self.list(key).filter(|l| !l.fixed && l.pid != 0 && self.query.trim().is_empty()).map(|l| (l.pid, l.name.clone()))
    }

    fn goal(&self) -> Option<Goal> {
        let carry = self.carry.as_ref().filter(|c| c.moves)?;
        let (l, p) = (self.places(), carry.at);
        let home = self.home_of(&carry.songs[0]);
        let queue = if self.flyout == Some(Flyout::Queue) { Some(self.panel(Flyout::Queue)) } else { l.side };
        if let Some(all) = queue.filter(|r| r.has(p) && !self.past) {
            return Some(Goal::Queue(self.drop_place(all, p.1)));
        }
        // Songs in an iPod's folder are in none of its lists.
        let listed = carry.songs.iter().all(|t| t.more.is_some() || home.is_none());
        let lists = match home {
            None => Some(l.nav[3]),
            Some(i) if self.on == Some(i) => self.tabs().iter().position(|t| *t == View::Playlists).and_then(|i| l.tabs.get(i).copied()),
            _ => None,
        };
        if let Some(r) = lists.filter(|r| r.has(p) && listed) {
            return Some(Goal::Lists(r));
        }
        if let Some(i) = l.ipods.iter().position(|r| r.has(p)).filter(|_| home.is_none()) {
            return Some(Goal::Ipod(i, l.ipods[i]));
        }
        if !carry.rows.is_empty() && l.card.has(p) && !self.has_stage() && self.orderable().is_some() {
            let to = ((p.1.clamp(l.list.y, l.list.bottom()) - l.list.y + self.scroll) / self.row_height()).round() as usize;
            return Some(Goal::Order(to.min(self.rows.len())));
        }
        None
    }

    /// Near the upper or the lower edge the list comes along.
    pub(super) fn scroll_along(&mut self, passed: Duration) -> bool {
        let Some(p) = self.carry.as_ref().filter(|c| c.moves && !c.rows.is_empty()).map(|c| c.at) else { return false };
        let list = self.places().list;
        if self.orderable().is_none() || p.0 < list.x || p.0 > list.right() {
            return false;
        }
        let near = 26.0 * self.scale;
        let over = ((p.1 - (list.bottom() - near)).max(0.0) - (list.y + near - p.1).max(0.0)) / near;
        let to = (self.scroll + over.clamp(-1.5, 1.5) * 620.0 * self.scale * passed.as_secs_f32().min(0.05)).clamp(0.0, self.most_scroll());
        let moves = to != self.scroll;
        if over != 0.0 {
            (self.scroll, self.target) = (to, to);
        }
        moves
    }

    /// The button was let go.
    pub(super) fn drop_songs(&mut self, acts: &mut Vec<Act>) {
        let goal = self.goal();
        let Some(carry) = self.carry.take() else { return };
        if !carry.moves {
            if carry.alone {
                self.choose(Some(carry.row));
            }
            return;
        }
        let there = || carry.songs.iter().filter(|t| !t.gone).cloned().collect::<Vec<_>>();
        match goal {
            Some(Goal::Order(to)) => self.put(&carry.rows, to, acts),
            Some(Goal::Queue(place)) if !there().is_empty() => acts.push(Act::QueueAt(there(), place)),
            Some(Goal::Lists(_)) => {
                if self.may_change(&self.place_of(&carry.songs)) {
                    self.menu_of_lists(carry.at, false, carry.songs);
                }
            }
            Some(Goal::Ipod(i, _)) => {
                let ipod = self.ipods[i].0.clone();
                match &ipod.refuses {
                    Some(why) => self.say(why.clone()),
                    None => {
                        self.chosen = ipod.root.clone();
                        let list = self.key_of_carried(&carry);
                        self.ask_for(carry.songs, list.as_deref());
                    }
                }
            }
            _ => {}
        }
    }

    /// A whole playlist was dragged.
    fn key_of_carried(&self, carry: &Carry) -> Option<String> {
        let Rows::Groups(groups) = &self.rows else { return None };
        groups.get(carry.row).filter(|_| self.view == View::Playlists).map(|g| g.key.clone())
    }

    /// These rows of a playlist before that one. It is seen at once; the iPod needs a moment for it.
    fn put(&mut self, rows: &[usize], to: usize, acts: &mut Vec<Act>) {
        let (Some(list), Rows::Songs(songs)) = (self.orderable(), &self.rows) else { return };
        let next = (to..songs.len()).find(|i| !rows.contains(i));
        let moved: HashSet<usize> = rows.iter().copied().collect();
        let mut order: Vec<usize> = (0..songs.len()).filter(|i| !moved.contains(i)).collect();
        let at = next.map_or(order.len(), |n| order.iter().position(|i| *i == n).unwrap_or(order.len()));
        order.splice(at..at, rows.iter().copied());
        if order.is_sorted() || !self.may_change(&self.place()) {
            return;
        }
        let Rows::Songs(songs) = &self.rows else { return };
        let mut all = rows.to_vec();
        all.extend(next);
        let mut named: Vec<(Arc<Track>, usize)> = all.iter().zip(self.whiches(&all)).map(|(i, which)| (songs[*i].clone(), which)).collect();
        let before = next.and_then(|_| named.pop());
        self.rows = Rows::Songs(order.iter().map(|i| songs[*i].clone()).collect());
        self.choose_rows((at..at + rows.len()).collect(), at);
        self.anchor = Some(at);
        acts.push(Act::Change(self.place(), Change::Order(list, named, before)));
    }

    /// What was changed on an iPod wasn't: the list as it is there.
    pub fn show_again(&mut self) {
        self.refill(true);
    }

    pub(super) fn paint_carry(&self, c: &mut Canvas, l: &Places) {
        let Some(carry) = self.carry.as_ref().filter(|c| c.moves) else { return };
        let (s, goal) = (self.scale, self.goal());
        match goal {
            Some(Goal::Order(to)) => {
                let y = (l.list.y + to as f32 * self.row_height() - self.scroll).clamp(l.list.y, l.list.bottom());
                c.round(Rect::new(l.list.x + 2.0 * s, y - 1.0 * s, l.list.w - 6.0 * s, (2.5 * s).round()), s, BRIGHT);
                c.circle(l.list.x + 4.0 * s, y, 4.0 * s, BRIGHT);
            }
            Some(Goal::Queue(place)) => self.paint_queue_goal(c, place),
            Some(Goal::Lists(r) | Goal::Ipod(_, r)) => {
                c.round(r, 7.0 * s, ACCENT.alpha(0.30));
                c.outline(r, 7.0 * s, BRIGHT);
            }
            None => {}
        }
        let font = self.font(13.0, Weight::Semibold);
        let text = if let [one] = &carry.songs[..] { one.title.clone() } else { format!("{} songs", carry.songs.len()) };
        let wide = (c.text.width(font, &text) as f32 + 24.0 * s).min(260.0 * s);
        let (x, y) = ((carry.at.0 + 14.0 * s).min(self.size.0 - wide - 4.0 * s), (carry.at.1 + 12.0 * s).min(self.size.1 - 34.0 * s));
        let r = Rect::new(x.round(), y.round(), wide.round(), (30.0 * s).round());
        c.veiled(r.inset(-13.0 * s, -13.0 * s), if goal.is_some() { 1.0 } else { 0.6 }, 0.0, |c| {
            self.paint_shadow(c, r, 8.0);
            c.round(r, 8.0 * s, if goal.is_some() { mix(PANEL, ACCENT, 0.55) } else { PANEL });
            c.outline(r, 8.0 * s, if goal.is_some() { BRIGHT } else { BORDER });
            c.text(font, &text, r.inset(12.0 * s, 0.0), if goal.is_some() { WHITE } else { SUBTLE }, Align::Left);
        });
    }

    /// Nothing happens if they are let go here.
    pub fn is_nowhere(&self) -> bool {
        self.is_carrying() && self.goal().is_none()
    }
}

#[cfg(test)]
mod tests;
