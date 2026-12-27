//! Songs that are dragged: to another place in their playlist, into the queue, to a playlist, or onto an iPod.

use super::*;

/// What was begun on an iPod and isn't read back yet.
pub(super) struct Wait {
    root: PathBuf,
    change: Change,
    /// When it was written; the list as it is read after that has it.
    done: Option<Instant>,
}

impl Wait {
    /// It isn't in what was read of these iPods.
    pub fn is_open(&self, ipods: &[Arc<Ipod>]) -> bool {
        let is_new = |i: &Ipod| self.done.is_some_and(|done| i.read.is_none_or(|read| read >= done));
        ipods.iter().any(|i| i.root == self.root && !is_new(i))
    }
}

/// So many of the songs that follow are named with those that are moved.
const NAMED: usize = 8;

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
        if self.is_no_music() {
            return; // there is nowhere to take them
        }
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
            _ => (vec![], vec![]),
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
        self.list(key).filter(|l| self.is_free(&self.place(), l) && l.pid != 0 && self.query.trim().is_empty()).map(|l| (l.pid, l.name.clone()))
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
            None => Some(l.nav[PLAYLISTS]),
            Some(i) if self.on == Some(i) => self.tabs().iter().position(|t| *t == View::Playlists).and_then(|i| l.tabs.get(i).copied()),
            _ => None,
        };
        if let Some(r) = lists.filter(|r| r.has(p) && listed) {
            return Some(Goal::Lists(r));
        }
        if let Some(i) = l.ipods.iter().position(|r| r.has(p)).filter(|_| home.is_none()) {
            return Some(Goal::Ipod(i, l.ipods[i]));
        }
        if !carry.rows.is_empty() && l.card.has(p) && !self.hides_page() && self.orderable().is_some() {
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
        let moved: HashSet<usize> = rows.iter().copied().collect();
        let after: Vec<usize> = (to..songs.len()).filter(|i| !moved.contains(i)).take(NAMED).collect();
        let next = after.first().copied();
        let mut order: Vec<usize> = (0..songs.len()).filter(|i| !moved.contains(i)).collect();
        let at = next.map_or(order.len(), |n| order.iter().position(|i| *i == n).unwrap_or(order.len()));
        order.splice(at..at, rows.iter().copied());
        if order.is_sorted() || !self.may_change(&self.place()) {
            return;
        }
        let Rows::Songs(songs) = &self.rows else { return };
        let mut all = rows.to_vec();
        all.extend(after);
        let mut named: Vec<(Arc<Track>, usize)> = all.iter().zip(self.whiches(&all)).map(|(i, which)| (songs[*i].clone(), which)).collect();
        let before = named.split_off(rows.len());
        self.rows = Rows::Songs(order.iter().map(|i| songs[*i].clone()).collect());
        self.choose_rows((at..at + rows.len()).collect(), at);
        self.anchor = Some(at);
        acts.push(Act::Change(self.place(), Change::Order(list, named, before)));
    }

    /// This is written to an iPod now, or soon: its playlists show it already.
    pub fn begin(&mut self, root: &Path, change: &Change) {
        self.waits.push(Wait { root: root.into(), change: change.clone(), done: None });
        if self.place().as_deref() == Some(root) && matches!(change, Change::Remove(..) | Change::Order(..)) {
            self.refill(true);
        }
    }

    /// The stars that are being written for this song.
    pub(super) fn stars_soon(&self, song: &Track) -> Option<u8> {
        let given = |w: &Wait| if let Change::Edit(songs, edit) = &w.change { edit.stars.filter(|_| songs.iter().any(|t| t.path == song.path)) } else { None };
        self.waits.iter().rev().find_map(given)
    }

    /// The first of them is written; or it couldn't be, then the list is as it was.
    pub fn ended(&mut self, root: &Path, well: bool) {
        let Some(i) = self.waits.iter().position(|w| w.root == root && w.done.is_none()) else { return };
        if well {
            self.waits[i].done = Some(Instant::now());
        } else {
            self.waits.remove(i);
            self.taken = false;
            self.refill(true);
        }
    }

    /// The songs of an iPod's playlist, with what is still being written.
    pub(super) fn as_it_will_be(&self, pid: u64, mut songs: Vec<Arc<Track>>) -> Vec<Arc<Track>> {
        let Some(ipod) = self.ipod() else { return songs };
        for wait in self.waits.iter().filter(|w| w.root == ipod.root) {
            let names: Vec<&Path> = songs.iter().map(|t| t.path.as_path()).collect();
            let place: HashMap<&Path, usize> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
            let name = |t: &Track| place.get_key_value(t.path.as_path()).map(|(n, _)| *n);
            let new = match &wait.change {
                Change::Remove(list, gone) if list.0 == pid => crate::change::without(&names, &crate::change::places(&names, gone, name)),
                Change::Order(list, moved, before) if list.0 == pid => crate::change::ordered(&names, moved, before, name).unwrap_or(names),
                _ => continue,
            };
            let new = new.iter().map(|n| songs[place[n]].clone()).collect();
            songs = new;
        }
        songs
    }

    /// The list was built again while a row was held or dragged: it is another one now, or gone.
    pub(super) fn take_again(&mut self, carry: Option<(Carry, Vec<(PathBuf, usize)>)>) {
        if let Some((mut carry, names)) = carry {
            let mut now = self.find_again(&names).into_iter();
            if let Some(row) = now.next().flatten() {
                carry.row = row;
                carry.rows = now.flatten().collect();
                carry.rows.sort_unstable();
                self.carry = Some(carry);
                self.held = Hit::Row(row);
                return;
            }
        }
        self.let_go();
    }

    /// What is held, by its name and those of all that are dragged with it.
    pub(super) fn held_names(&mut self) -> Option<(Carry, Vec<(PathBuf, usize)>)> {
        let carry = self.carry.take()?;
        let rows: Vec<usize> = std::iter::once(carry.row).chain(carry.rows.iter().copied()).collect();
        let names = self.names(&rows);
        (names.len() == rows.len()).then_some((carry, names))
    }

    /// The iPods that are connected are others now.
    pub(super) fn check_carry(&mut self, was: Option<PathBuf>) {
        if was.is_some_and(|root| self.ipods.iter().all(|(i, _)| i.root != root)) {
            self.let_go();
        }
    }

    /// The iPod that the dragged songs are from.
    pub(super) fn carried_from(&self) -> Option<PathBuf> {
        let song = self.carry.as_ref()?.songs.first()?;
        self.home_of(song).map(|i| self.ipods[i].0.root.clone())
    }

    pub(super) fn paint_carry(&self, c: &mut Canvas, l: &Places) {
        let Some(carry) = self.carry.as_ref().filter(|c| c.moves) else { return };
        let (s, goal) = (self.scale, self.goal());
        match goal {
            Some(Goal::Order(to)) => {
                let y = (l.list.y + to as f32 * self.row_height() - self.scroll).clamp(l.list.y, l.list.bottom());
                c.round(Rect::new(l.list.x + 2.0 * s, y - 1.0 * s, l.list.w - 6.0 * s, (2.5 * s).round()), s, self.look.bright);
                c.circle(l.list.x + 4.0 * s, y, 4.0 * s, self.look.bright);
            }
            Some(Goal::Queue(place)) => self.paint_queue_goal(c, place),
            Some(Goal::Lists(r) | Goal::Ipod(_, r)) => {
                c.round(r, 7.0 * s, self.look.accent.alpha(0.30));
                c.outline(r, 7.0 * s, self.look.bright);
            }
            None => {}
        }
        let font = self.font(13.0, Weight::Semibold);
        let text = if let [one] = &carry.songs[..] { one.title.clone() } else { say!("{} songs", carry.songs.len()) };
        let wide = (c.text.width(font, &text) as f32 + 24.0 * s).min(260.0 * s);
        let (x, y) = ((carry.at.0 + 14.0 * s).min(self.size.0 - wide - 4.0 * s), (carry.at.1 + 12.0 * s).min(self.size.1 - 34.0 * s));
        let r = Rect::new(x.round(), y.round(), wide.round(), (30.0 * s).round());
        c.veiled(r.inset(-13.0 * s, -13.0 * s), if goal.is_some() { 1.0 } else { 0.6 }, 0.0, |c| {
            self.paint_shadow(c, r, 8.0);
            self.floating(c, r, 8.0, if goal.is_some() { mix(self.look.panel, self.look.accent, 0.55) } else { self.look.panel }, if goal.is_some() { self.look.bright } else { self.look.border });
            c.text(font, &text, r.inset(12.0 * s, 0.0), if goal.is_some() && !self.look.is_cyber() { WHITE } else if goal.is_some() { self.look.text } else { self.look.subtle }, Align::Left);
        });
    }

    /// Nothing happens if they are let go here.
    pub fn is_nowhere(&self) -> bool {
        self.is_carrying() && self.goal().is_none()
    }
}

#[cfg(test)]
mod tests;
