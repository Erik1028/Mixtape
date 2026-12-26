//! What is asked before anything is copied to an iPod: how many songs that are, whether there is room, and which
//! playlists go with them.

use super::*;
use crate::copy::{Piece, Wanted};
use crate::ipod::Known;

/// The text, and whether it is a warning.
type Say = (String, bool);

pub(super) struct Question {
    pub ipod: Arc<Ipod>,
    /// What is selected in the list, if that isn't all of it; and what it is.
    pub one: Option<(Offer, &'static str)>,
    pub all: Offer,
    lines: Vec<Say>,
}

/// What could be copied.
pub(super) struct Offer {
    pub order: Order,
    /// So many more songs are there already, or can't be converted.
    pub there: usize,
    pub cannot: usize,
    bytes: u64,
    fits: bool,
}

pub(super) struct Asked {
    pub all: Rect,
    pub cancel: Rect,
    pub one: Option<Rect>,
    pub every: Rect,
}

impl Offer {
    /// `lists` are those of this computer's playlists that go too.
    fn new(ipod: &Ipod, ui: &Ui, songs: Vec<Arc<Track>>, lists: &[&List]) -> Offer {
        // A song may be in several playlists.
        let mut seen = HashSet::new();
        let (known, n) = (Known::new(&ipod.songs), songs.len());
        let mut doubled = 0;
        let mut there = 0;
        let mut missing = vec![];
        for song in songs {
            match () {
                () if !seen.insert(song.path.clone()) => doubled += 1,
                // One that is only listed there, its file missing, isn't there.
                () if known.find(&song).is_some_and(|t| !t.gone) => there += 1,
                () => missing.push(song),
            }
        }
        debug_assert_eq!(n, doubled + there + missing.len());
        let (songs, cannot): (Vec<_>, Vec<_>) = missing.into_iter().partition(|t| ui.can_convert || copy::is_known(&t.path));
        let lists = wanted(ipod, ui, &known, &songs, lists);
        let bytes = songs.iter().map(|t| copy::size(t)).sum();
        let fits = songs.is_empty() || ipod.space.is_none_or(|(free, _)| free >= bytes + copy::SPARE);
        Offer { order: Order { songs, lists }, there, cannot: cannot.len(), bytes, fits }
    }

    /// There is something to do.
    pub fn is_any(&self) -> bool {
        !self.order.songs.is_empty() || !self.order.lists.is_empty()
    }

    pub fn is_good(&self) -> bool {
        self.is_any() && self.fits
    }

    fn lines(&self, ipod: &Ipod) -> Vec<Say> {
        let (songs, lists) = (&self.order.songs, &self.order.lists);
        let size = bytes(self.bytes.max(1_000_000));
        let first = match (songs.len(), self.there) {
            (0, 0) if self.cannot == 0 => "There are no songs in it".into(),
            (0, 0) => "None of these can be copied".into(),
            (0, _) if self.cannot > 0 => "The others are on it already".into(),
            (0, 1) => "The song is on it already".into(),
            (0, _) if !lists.is_empty() => "All the songs are on it already".into(),
            (0, _) => "All of these are on it already".into(),
            (1, 0) => format!("“{}”, about {size}", songs[0].title),
            (n, 0) => format!("{}, about {size}", count(n, "song")),
            (n, there) => format!("{}, about {size}  ·  {there} more {} on it already", count(n, "song"), if there == 1 { "is" } else { "are" }),
        };
        let converted = songs.iter().filter(|t| !copy::is_known(&t.path)).count();
        let second = match () {
            () if !self.fits => (format!("There isn't enough room: {} free", bytes(ipod.space.map_or(0, |s| s.0))), true),
            () if self.cannot > 0 => (format!("{} can't be: ffmpeg.exe is needed to convert them", count(self.cannot, "other")), true),
            () if converted == 0 => (String::new(), false),
            () if converted == songs.len() => ("Converted to AAC on the way; your files stay as they are".into(), false),
            () => (format!("{converted} of them converted to AAC on the way; your files stay as they are"), false),
        };
        let (known, stay) = (lists.iter().filter(|l| l.known.is_some()).count(), lists.iter().map(|l| l.stay).sum::<usize>());
        let third = match &lists[..] {
            [] => String::new(),
            [one] if known == 0 => format!("As a playlist, too: “{}”", one.name),
            [one] if one.stay == 0 => format!("The playlist there becomes the same as here: “{}”", one.name),
            [one] => format!("The playlist there becomes as here, but keeps {} more: “{}”", one.stay, one.name),
            all if known == 0 => format!("{} playlists go with them", all.len()),
            all => {
                let s = if known == 1 { "s" } else { "" };
                let how = if stay == 0 { format!("become{s} the same") } else { format!("become{s} as here, but keep{s} {stay} more") };
                if known == all.len() { format!("{known} playlists there {how}") } else { format!("{} playlists go too; {known} there {how}", all.len()) }
            }
        };
        [(first, false), second, (third, false)].into_iter().filter(|l| !l.0.is_empty()).collect()
    }
}

/// The playlists as they are to be there; without those that are the same there already.
fn wanted(ipod: &Ipod, ui: &Ui, known: &Known, copied: &[Arc<Track>], lists: &[&List]) -> Vec<Wanted> {
    if lists.is_empty() {
        return vec![];
    }
    let (ours, copied) = (Known::new(&ui.here.tracks), copied.iter().map(|t| t.path.as_path()).collect::<HashSet<_>>());
    let become_one = |list: &&List| {
        let same = the_same(ipod, ui, known, list);
        let new = |t: &Arc<Track>| copied.contains(t.path.as_path()).then(|| Piece::New(t.path.clone()));
        let its_own = list.songs.iter().filter_map(|t| known.find(t).filter(|t| !t.gone).cloned().map(Piece::There).or_else(|| new(t)));
        // What this computer doesn't have at all can't have been taken out here: it stays, at the end. Nor may what the
        // playlist here can't find at the moment.
        let more = same.iter().flat_map(|p| &p.songs).filter(|t| list.lost > 0 || ours.find(t).is_none()).cloned().map(Piece::There);
        let path = |p: &Piece| match p { Piece::New(path) => path.clone(), Piece::There(t) => t.path.clone() };
        let mut seen = HashSet::new();
        let mut songs: Vec<Piece> = its_own.filter(|p| seen.insert(path(p))).collect();
        let stay = songs.len();
        // One of these may be in it several times.
        songs.extend(more.filter(|p| !seen.contains(&path(p))));
        let stay = songs.len() - stay;
        let is_there = |p: &List| p.songs.len() == songs.len() && p.songs.iter().zip(&songs).all(|(a, b)| matches!(b, Piece::There(b) if a.path == b.path));
        (!songs.is_empty() && !same.is_some_and(is_there)).then(|| Wanted { name: list.name.trim().into(), known: same.map(|p| p.pid), stay, songs })
    };
    lists.iter().filter_map(become_one).collect()
}

/// The playlist there that this one becomes: it has the same name. If several do, here or there, it is the one that has the
/// most in common with it, and not with another one here.
fn the_same<'a>(ipod: &'a Ipod, ui: &Ui, known: &Known, list: &List) -> Option<&'a List> {
    let is_named = |l: &&List| l.name.trim() == list.name.trim();
    let there: Vec<&List> = ipod.playlists.iter().filter(|p| !p.fixed && p.pid != 0).filter(is_named).collect();
    let here: Vec<&List> = ui.lists.iter().filter(is_named).collect();
    if there.len() < 2 && here.len() < 2 {
        return there.first().copied();
    }
    let paths = |songs: &[Arc<Track>]| songs.iter().map(|t| t.path.clone()).collect::<HashSet<_>>();
    let theirs: Vec<_> = there.iter().map(|l| paths(&l.songs)).collect();
    let mut pairs = vec![];
    for (h, l) in here.iter().enumerate() {
        let ours: HashSet<_> = l.songs.iter().filter_map(|t| known.find(t)).map(|t| t.path.clone()).collect();
        for (t, theirs) in theirs.iter().enumerate() {
            let both = ours.intersection(theirs).count();
            pairs.push((2_000 * both / (l.songs.len() + theirs.len()).max(1), h, t));
        }
    }
    pairs.sort_by_key(|(alike, h, t)| (std::cmp::Reverse(*alike), *h, *t));
    let (mut took, mut taken) = (HashSet::new(), HashSet::new());
    for (alike, h, t) in pairs {
        // With nothing in common it is another list, unless it is the only one of that name here.
        if (alike > 0 || here.len() == 1) && !took.contains(&h) && !taken.contains(&t) {
            if here[h].key() == list.key() {
                return Some(there[t]);
            }
            took.insert(h);
            taken.insert(t);
        }
    }
    None
}

impl Ui {
    /// The iPod that songs go to. With several, the one that was looked at last, if it takes songs.
    pub(super) fn takes_songs(&self) -> Option<&Arc<Ipod>> {
        let ipods = || self.ipods.iter().map(|i| &i.0);
        let takes = |i: &&Arc<Ipod>| i.refuses.is_none();
        ipods().filter(takes).find(|i| i.root == self.chosen).or(ipods().find(takes)).or(ipods().next())
    }

    /// The same, or it is said why not now.
    fn can_copy(&mut self) -> Option<Arc<Ipod>> {
        let ipod = self.takes_songs()?.clone();
        let why = match () {
            () if self.copying.is_some() => Some("Songs are being copied already".into()),
            () if self.changing.contains(&ipod.root) => Some("Its list is still being written".into()),
            () => ipod.refuses.clone(),
        };
        match why {
            Some(why) => {
                self.say(why);
                None
            }
            None => Some(ipod),
        }
    }

    /// These songs of this computer; or a playlist, by its key.
    pub(super) fn offer(&self, ipod: &Ipod, songs: Vec<Arc<Track>>, list: Option<&str>) -> Offer {
        let list: Vec<_> = list.and_then(|key| self.lists.iter().find(|l| l.key() == key)).into_iter().collect();
        Offer::new(ipod, self, songs, &list)
    }

    /// Are these to be copied?
    pub(super) fn ask_for(&mut self, songs: Vec<Arc<Track>>, list: Option<&str>) {
        if let Some(ipod) = self.can_copy() {
            let all = self.offer(&ipod, songs, list);
            self.put_question(ipod, None, all);
        }
    }

    /// What of the list is to be copied to the iPod?
    pub fn ask(&mut self) {
        let Some(ipod) = self.can_copy() else { return };
        let one = self.selected.filter(|_| self.rows.len() > 1);
        let (one, all) = match &self.rows {
            Rows::Songs(songs) => {
                // What a search has left of a playlist isn't the playlist.
                let list = if let View::Playlist(key) = &self.view && self.query.trim().is_empty() { Some(key.as_str()) } else { None };
                let one = one.and_then(|i| songs.get(i)).map(|t| (self.offer(&ipod, vec![t.clone()], None), "Only this song", t.title.clone()));
                (one, self.offer(&ipod, songs.clone(), list))
            }
            Rows::Groups(groups) => {
                let (name, are_lists) = match self.view {
                    View::Albums => ("Only this album", false),
                    View::Playlists => ("Only this list", true),
                    _ => ("Only this artist", false),
                };
                let of_group = |g: &Group| self.songs_in(&self.inside(&g.key));
                let one = one.and_then(|i| groups.get(i)).map(|g| (self.offer(&ipod, of_group(g), are_lists.then_some(&g.key)), name, g.name.clone()));
                let lists: Vec<&List> = if are_lists { groups.iter().filter_map(|g| self.list(&g.key)).collect() } else { vec![] };
                (one, Offer::new(&ipod, self, groups.iter().flat_map(of_group).collect(), &lists))
            }
        };
        self.put_question(ipod, one.filter(|o| o.0.is_any()), all);
    }

    fn put_question(&mut self, ipod: Arc<Ipod>, one: Option<(Offer, &'static str, String)>, all: Offer) {
        let mut lines = all.lines(&ipod);
        if let Some((_, _, name)) = one.as_ref().filter(|o| o.0.is_good()) {
            lines.push((format!("Selected: “{name}”"), false));
        }
        self.question = Some(Question { ipod, one: one.map(|(offer, what, _)| (offer, what)), all, lines });
    }

    pub(super) fn answer(&mut self, one: bool, acts: &mut Vec<Act>) {
        let Some(q) = self.question.take() else { return };
        let offer = if one { q.one.as_ref().map(|o| &o.0) } else { Some(&q.all) };
        match offer.filter(|o| o.is_good()) {
            Some(offer) => acts.push(Act::Copy(q.ipod.root.clone(), offer.order.clone())),
            None => self.question = Some(q),
        }
    }

    pub(super) fn asked(&self, q: &Question) -> Asked {
        let s = |v: f32| (v * self.scale).round();
        let h = s(196.0 + 24.0 * q.lines.len().saturating_sub(3) as f32);
        let all = Rect::new(((self.size.0 - s(470.0)) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), s(470.0), h);
        let y = all.bottom() - s(50.0);
        let every = Rect::new(all.right() - s(20.0) - s(130.0), y, s(130.0), s(32.0));
        let one = q.one.as_ref().map(|_| Rect::new(every.x - s(10.0) - s(130.0), y, s(130.0), s(32.0)));
        Asked { all, cancel: Rect::new(all.x + s(20.0), y, s(96.0), s(32.0)), one, every }
    }

    pub(super) fn paint_question(&self, c: &mut Canvas) {
        let Some(q) = &self.question else { return };
        let (s, a) = (self.scale, self.asked(q));
        c.fill(c.whole(), rgb(5, 8, 16).alpha(0.55));
        c.round(a.all, 12.0 * s, PANEL);
        c.outline(a.all, 12.0 * s, rgb(70, 82, 120));
        let line = |n: f32| Rect::new(a.all.x + 20.0 * s, a.all.y + n * s, a.all.w - 40.0 * s, 22.0 * s);
        c.text(self.font(17.0, Weight::Semibold), &format!("Copy to “{}”{}", q.ipod.name, if self.ipods.len() > 1 { format!("  ({})", q.ipod.root.display()) } else { String::new() }), line(16.0), TEXT, Align::Left);
        for (i, (text, warns)) in q.lines.iter().enumerate() {
            let color = if *warns { WARN } else if i == 0 { TEXT } else { SUBTLE };
            c.text(self.font(14.0, Weight::Regular), text, line(50.0 + 24.0 * i as f32), color, Align::Left);
        }
        self.button(c, a.cancel, None, "Cancel", Hit::Cancel, false, false);
        if let (Some(r), Some((offer, name))) = (a.one, &q.one) {
            self.button(c, r, None, name, Hit::CopyOne, false, !offer.is_good());
        }
        let all = match (q.all.order.songs.len(), q.all.order.lists.len()) {
            (0, 1) => "Copy the list".into(),
            (0, n) if n > 0 => format!("Copy {n} lists"),
            (0, _) => "Copy".into(),
            (1, _) => "Copy it".to_string(),
            (n, _) => format!("Copy all {n}"),
        };
        self.button(c, a.every, None, &all, Hit::CopyAll, true, !q.all.is_good());
    }
}

#[cfg(test)]
mod tests;
