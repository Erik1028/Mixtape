//! What plays, what follows, and what to do when a song can't be played. The list is the one the song was started
//! from; looking at another one meanwhile changes nothing.

use crate::library::Track;
use mixtape_player::{Event, Song};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// For the player to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Start(Song, f64, bool),
    Next(Option<Song>),
}

/// Songs in a row that can't be played before it stops trying: the drive may be gone.
const GIVE_UP: usize = 5;

#[derive(Default)]
pub struct Queue {
    list: Vec<Arc<Track>>,
    /// The order they are played in, and where in it we are.
    order: Vec<usize>,
    at: usize,
    shuffle: bool,
    repeat: Repeat,
    /// Up to here in the order are songs that were wished for; if not beyond the present one, there are none.
    until: usize,
    /// So many that were wished for were heard one after the other, the present one the last of them.
    heard: usize,
    /// Songs of the list that can't be played, or were taken out.
    bad: HashSet<usize>,
    /// Those of them that were taken out by hand.
    out: HashSet<usize>,
    failed_in_a_row: usize,
    /// Numbers for the player; the song that is heard, whether it began, and the one that follows with its place.
    ids: u64,
    now: u64,
    began: bool,
    next: Option<(u64, usize)>,
    /// The last few that were named to follow, by their place in the list: when the wish changes at the last moment,
    /// the one before may be heard already.
    named: Vec<(u64, usize)>,
    random: u64,
}

impl Queue {
    pub fn new(shuffle: bool, repeat: Repeat, random: u64) -> Queue {
        Queue { shuffle, repeat, random: random | 1, ..Queue::default() }
    }

    pub fn current(&self) -> Option<&Arc<Track>> {
        self.order.get(self.at).map(|i| &self.list[*i])
    }

    /// By which number the player knows the present song.
    pub fn id(&self) -> u64 {
        self.now
    }

    /// Nothing to play any more.
    pub fn clear(&mut self) {
        *self = Queue { ids: self.ids, ..Queue::new(self.shuffle, self.repeat, self.random) };
    }

    /// An iPod says something else of its songs now: by their files, the same songs as they are now.
    pub fn renew(&mut self, songs: &std::collections::HashMap<&Path, &Arc<Track>>) {
        for song in &mut self.list {
            if let Some(new) = songs.get(song.path.as_path()) {
                *song = Arc::clone(new);
            }
        }
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn play(&mut self, list: Vec<Arc<Track>>, index: usize, at: f64, playing: bool) -> Vec<Do> {
        if index >= list.len() {
            return vec![];
        }
        self.list = list;
        (self.until, self.heard) = (0, 0);
        self.named.clear();
        self.bad.clear();
        self.out.clear();
        self.failed_in_a_row = 0;
        self.arrange(index);
        self.start(at, playing)
    }

    /// Put the songs in order, this one being the current one.
    fn arrange(&mut self, index: usize) {
        self.order = (0..self.list.len()).collect();
        self.at = index;
        if self.shuffle && !self.order.is_empty() {
            self.order.swap(0, index);
            for i in (2..self.order.len()).rev() {
                let j = 1 + self.random_below(i);
                self.order.swap(i, j);
            }
            self.at = 0;
        }
    }

    fn random_below(&mut self, n: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random % n as u64) as usize
    }

    fn song(&mut self, place: usize) -> Song {
        self.ids += 1;
        Song { id: self.ids, path: self.list[self.order[place]].path.clone() }
    }

    fn start(&mut self, at: f64, playing: bool) -> Vec<Do> {
        let song = self.song(self.at);
        self.now = song.id;
        self.began = false;
        vec![Do::Start(song, at, playing), self.prepare()]
    }

    /// Choose what follows.
    fn prepare(&mut self) -> Do {
        let place = match self.repeat {
            Repeat::One if !(self.at + 1..self.until).any(|p| !self.bad.contains(&self.order[p])) && !self.order.get(self.at).is_some_and(|i| self.bad.contains(i)) => Some(self.at),
            _ => self.good(true, self.repeat != Repeat::Off),
        };
        let song = place.map(|p| (p, self.song(p)));
        self.next = song.as_ref().map(|(p, s)| (s.id, *p));
        if let Some((id, place)) = self.next {
            self.named.push((id, self.order[place]));
            self.named.drain(..self.named.len().saturating_sub(8));
        }
        Do::Next(song.map(|(_, s)| s))
    }

    /// The nearest place that can be played, in one direction.
    fn good(&self, forward: bool, around: bool) -> Option<usize> {
        let n = self.order.len();
        (1..=n).map(|d| if forward { self.at + d } else { self.at + 2 * n - d }).take_while(|p| around || (*p < n) == forward && (forward || *p >= 2 * n)).map(|p| p % n).find(|p| !self.bad.contains(&self.order[*p]))
    }

    /// To another place in the order. The songs that were wished for still follow, wherever that is.
    fn go(&mut self, mut place: usize, forward: bool) {
        let wished = self.at + 1..self.until.max(self.at + 1);
        let n = wished.len();
        let mut heard = if forward && wished.contains(&place) { self.heard + place - self.at } else { 0 };
        if !forward && place < self.at {
            // Back: those that are left and were wished for wait again.
            let again = self.heard.min(self.at - place);
            heard = self.heard - again;
            self.order[place + 1..wished.end].rotate_right(n + again);
            self.until = place + 1 + n + again;
        } else if place >= wished.end && self.order[wished.clone()].iter().any(|i| !self.bad.contains(i)) {
            // This one had begun already when the wish came, or it went back around: they are heard after it.
            self.order[self.at + 1..=place].rotate_left(n);
            place -= n;
            self.until = place + 1 + n;
        } else if !forward && wished.contains(&place) {
            // Back around to the last of them: the others still wait.
            self.order[self.at + 1..=place].rotate_right(1);
            place = self.at + 1;
        } else if n == 0 || (place > self.at) != forward {
            self.until = 0; // or it went around
        }
        (self.at, self.heard) = (place, heard);
    }

    /// This one had begun when the order became another one. All that come by the new order are heard after it.
    fn go_early(&mut self, place: usize) {
        let wished = self.wished();
        let waiting = wished.len() - wished.contains(&place) as usize;
        let song = self.order[place];
        let heard = if wished.contains(&place) { self.heard + 1 } else { 0 };
        self.order.remove(place);
        self.at = self.at + 1 - (place < self.at) as usize;
        self.order.insert(self.at, song);
        (self.until, self.heard) = (self.at + 1 + waiting, heard);
    }

    /// Before all of those, or after them.
    #[cfg(test)]
    pub fn add(&mut self, songs: Vec<Arc<Track>>, first: bool) -> Vec<Do> {
        self.add_at(songs, first.then_some(0))
    }

    /// Hear these before the how manyth of the songs that were wished for already; None is after them all, and then
    /// those that wait already stay where they are. No song waits twice. There must be a present one.
    pub fn add_at(&mut self, songs: Vec<Arc<Track>>, before: Option<usize>) -> Vec<Do> {
        if self.order.is_empty() {
            return vec![];
        }
        let after = self.at + 1;
        let mut waiting = self.order.split_off(after);
        let mut rest = waiting.split_off(self.until.max(after) - after);
        let known: Vec<Option<usize>> = songs.iter().map(|t| waiting.iter().copied().find(|i| self.list[*i].path == t.path)).collect();
        let fresh: Vec<_> = songs.into_iter().zip(&known).filter(|(_, k)| k.is_none()).map(|(t, _)| t).collect();
        // In the list they come to the same place, for when shuffle is turned off later.
        let above = before.unwrap_or(waiting.len()).min(waiting.len());
        let place = above.checked_sub(1).map_or(self.order[self.at], |i| waiting[i]) + 1;
        let n = fresh.len();
        let shift = |i: usize| if i >= place { i + n } else { i };
        self.list.splice(place..place, fresh);
        self.order.iter_mut().chain(&mut waiting).chain(&mut rest).chain(self.named.iter_mut().map(|n| &mut n.1)).for_each(|i| *i = shift(*i));
        self.bad = self.bad.iter().map(|i| shift(*i)).collect();
        self.out = self.out.iter().map(|i| shift(*i)).collect();
        // What is wished for again is tried again.
        for i in known.iter().flatten() {
            self.bad.remove(&shift(*i));
        }
        let mut new = place..;
        let mut seen = HashSet::new();
        let mut added: Vec<usize> = known.into_iter().filter_map(|k| k.map_or_else(|| new.next(), |i| before.map(|_| shift(i)))).filter(|i| seen.insert(*i)).collect();
        let at = waiting[..above].iter().filter(|i| !seen.contains(i)).count();
        waiting.retain(|i| !seen.contains(i));
        waiting.splice(at..at, added.drain(..));
        self.until = after + waiting.len();
        self.order.append(&mut waiting);
        self.order.append(&mut rest);
        vec![self.prepare()]
    }

    /// Which places in the order wait because they were wished for.
    fn wished(&self) -> std::ops::Range<usize> {
        let after = (self.at + 1).min(self.order.len());
        after..self.until.clamp(after, self.order.len())
    }

    fn songs(&self, places: impl Iterator<Item = usize>) -> Vec<Arc<Track>> {
        places.map(|p| self.list[self.order[p]].clone()).collect()
    }

    /// The songs that were wished for and still wait.
    pub fn waiting(&self) -> Vec<Arc<Track>> {
        self.songs(self.wished())
    }

    /// The places of what comes after those.
    fn rest(&self) -> impl Iterator<Item = usize> {
        let (end, n) = (self.wished().end, self.order.len());
        let (n, around) = match self.repeat {
            Repeat::One => (end, 0),
            Repeat::All => (n, self.at.min(n)),
            Repeat::Off => (n, 0),
        };
        (end..n).chain(0..around).filter(|p| !self.bad.contains(&self.order[*p]))
    }

    /// What comes after those, so many at most.
    pub fn coming(&self, most: usize) -> Vec<Arc<Track>> {
        self.songs(self.rest().take(most))
    }

    /// One of those that wait or come after them, or all that wait, don't have to be played any more.
    pub fn drop_waiting(&mut self, which: Option<usize>) -> Vec<Do> {
        let out = match which {
            Some(n) => self.wished().chain(self.rest()).nth(n).into_iter().collect(),
            None => self.wished().collect(),
        };
        self.drop_places(out)
    }

    /// Nor any that would come after them.
    pub fn drop_all(&mut self) -> Vec<Do> {
        self.drop_places(self.wished().chain(self.rest()).collect())
    }

    fn drop_places(&mut self, places: Vec<usize>) -> Vec<Do> {
        if places.is_empty() {
            return vec![];
        }
        let wished = self.wished();
        let left = wished.len() - places.iter().filter(|p| wished.contains(p)).count();
        let out: HashSet<usize> = places.into_iter().map(|p| self.order[p]).collect();
        self.reorder(left, |order| order.retain(|i| !out.contains(i)));
        self.take_out(out.into_iter().collect());
        vec![self.prepare()]
    }

    /// The present song stays the present one, and so many wait after it then.
    fn reorder(&mut self, waiting: usize, change: impl FnOnce(&mut Vec<usize>)) {
        let now = self.order[self.at];
        let heard = self.order[(self.at + 1).saturating_sub(self.heard)..=self.at].to_vec();
        change(&mut self.order);
        self.at = self.order.iter().position(|i| *i == now).unwrap_or(0);
        self.until = self.at + 1 + waiting;
        // Those that are still right before it.
        self.heard = self.order[..=self.at].iter().rev().zip(heard.iter().rev()).take_while(|(a, b)| a == b).count();
    }

    fn take_out(&mut self, songs: Vec<usize>) {
        self.bad.extend(&songs);
        self.out.extend(songs);
    }

    /// Of those that wait and those that come after them. Moved in between those that wait, it waits as well.
    pub fn move_waiting(&mut self, from: usize, to: usize) -> Vec<Do> {
        let waiting = self.wished().len();
        let all: Vec<usize> = self.wished().chain(self.rest()).map(|p| self.order[p]).collect();
        if from >= all.len() || to >= all.len() || from == to {
            return vec![];
        }
        self.reorder(waiting + (to < waiting) as usize - (from < waiting) as usize, |order| {
            order.retain(|i| *i != all[from]);
            let place = order.iter().position(|i| *i == all[to]).map_or(0, |p| p + (from < to) as usize);
            order.insert(place, all[from]);
        });
        vec![self.prepare()]
    }

    /// Hear one of those that wait now, or of what comes after them. Those that were wished for before it are gone;
    /// if it wasn't wished for itself, all of them still wait.
    pub fn play_waiting(&mut self, which: usize, is_wished: bool) -> Vec<Do> {
        let wished = self.wished();
        if is_wished {
            if which >= wished.len() {
                return vec![];
            }
            let out = self.order.drain(wished.start..wished.start + which).collect();
            self.take_out(out);
            self.until = wished.end - which;
            self.failed_in_a_row = 0;
            self.go(wished.start, true);
        } else {
            let n = self.order.len();
            let around = if self.repeat == Repeat::All { self.at } else { 0 };
            let Some(place) = (wished.end..n).chain(0..around).filter(|p| !self.bad.contains(&self.order[*p])).nth(which) else { return vec![] };
            // They come with it.
            let song = self.order[place];
            let waiting: Vec<usize> = self.order.drain(wished).collect();
            self.at = self.order.iter().position(|i| *i == song).unwrap_or(0);
            (self.until, self.heard) = (self.at + 1 + waiting.len(), 0);
            self.order.splice(self.at + 1..self.at + 1, waiting);
            self.failed_in_a_row = 0;
        }
        self.start(0.0, true)
    }

    /// These can't be played any more.
    pub fn without(&mut self, gone: impl Fn(&Track) -> bool) -> Vec<Do> {
        let there: Vec<usize> = (0..self.list.len()).filter(|i| gone(&self.list[*i])).collect();
        if there.is_empty() {
            return vec![];
        }
        self.bad.extend(there);
        vec![self.prepare()]
    }

    /// They can be, after all.
    pub fn with(&mut self, back: impl Fn(&Track) -> bool) -> Vec<Do> {
        let before = self.bad.len();
        self.bad.retain(|i| self.out.contains(i) || !back(&self.list[*i]));
        if self.bad.len() == before { vec![] } else { vec![self.prepare()] }
    }

    /// The buttons: forward, or back - to the beginning of the song if it has played for a while.
    pub fn step(&mut self, forward: bool, seconds: f64, playing: bool) -> Vec<Do> {
        if self.order.is_empty() {
            return vec![];
        }
        if !forward && seconds > 3.0 {
            return self.start(0.0, playing);
        }
        self.failed_in_a_row = 0;
        match self.good(forward, self.repeat != Repeat::Off) {
            Some(place) => {
                self.go(place, forward);
                self.start(0.0, playing)
            }
            None if forward => vec![],
            None => self.start(0.0, playing),
        }
    }

    pub fn set_shuffle(&mut self, shuffle: bool) -> Vec<Do> {
        self.shuffle = shuffle;
        if self.order.is_empty() {
            return vec![];
        }
        let now = self.order[self.at];
        let waiting: Vec<usize> = self.order[self.at + 1..self.until.max(self.at + 1)].to_vec();
        self.arrange(now);
        // What was wished for still comes first.
        self.order.retain(|i| !waiting.contains(i));
        self.at = self.order.iter().position(|i| *i == now).unwrap_or(0);
        self.until = self.at + 1 + waiting.len();
        self.heard = self.heard.min(1); // before it there are others now
        self.order.splice(self.at + 1..self.at + 1, waiting);
        vec![self.prepare()]
    }

    pub fn set_repeat(&mut self, repeat: Repeat) -> Vec<Do> {
        self.repeat = repeat;
        if self.order.is_empty() { vec![] } else { vec![self.prepare()] }
    }

    /// What the player told. The song that failed for good, if one did.
    pub fn event(&mut self, event: &Event) -> (Vec<Do>, Option<Arc<Track>>) {
        match event {
            Event::Started(id) if *id == self.now => self.began = true,
            Event::Started(id) => {
                let named = self.named.iter().find(|n| n.0 == *id).map(|n| n.1);
                if let Some(index) = named.filter(|index| !self.order.contains(index)) {
                    // It was taken out when it had begun already: now it is heard all the same.
                    self.order.insert(self.at + 1, index);
                    self.until = self.until.max(self.at + 1) + 1;
                    self.bad.remove(&index);
                }
                if let Some(place) = named.and_then(|index| self.order.iter().position(|i| *i == index)) {
                    if self.next.is_none_or(|n| n.0 != *id) && place != self.at {
                        self.go_early(place);
                    } else {
                        self.go(place, true);
                    }
                    (self.now, self.began) = (*id, true);
                    self.failed_in_a_row = 0;
                    return (vec![self.prepare()], None);
                }
            }
            Event::Failed { id, .. } if *id == self.now => {
                let track = self.current().cloned();
                if self.began {
                    return (vec![], track); // damaged in the middle: the player goes on with what follows
                }
                self.bad.insert(self.order[self.at]);
                self.failed_in_a_row += 1;
                if self.failed_in_a_row < GIVE_UP && let Some(place) = self.good(true, self.repeat != Repeat::Off) {
                    self.go(place, true);
                    return (self.start(0.0, true), track);
                }
                self.next = None;
                return (vec![], track);
            }
            Event::Failed { id, .. } => {
                if let Some((_, place)) = self.next.filter(|n| n.0 == *id) {
                    let bad = self.order[place];
                    self.bad.insert(bad);
                    self.failed_in_a_row += 1;
                    let track = Some(self.list[bad].clone());
                    if self.failed_in_a_row < GIVE_UP {
                        return (vec![self.prepare()], track);
                    }
                    self.next = None;
                    return (vec![], track);
                }
            }
            _ => {}
        }
        (vec![], None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(n: usize) -> Vec<Arc<Track>> {
        (0..n).map(|i| Arc::new(Track::named(&i.to_string(), "a", "b"))).collect()
    }

    /// A player that only remembers, and can't play some songs.
    struct Fake {
        queue: Queue,
        now: Option<Song>,
        next: Option<Song>,
        bad: Vec<&'static str>,
        failed: usize,
    }

    impl Fake {
        fn new(shuffle: bool, repeat: Repeat, bad: &[&'static str]) -> Fake {
            Fake { queue: Queue::new(shuffle, repeat, 12345), now: None, next: None, bad: bad.to_vec(), failed: 0 }
        }

        fn does(&mut self, all: Vec<Do>) {
            let mut events = vec![];
            for d in all {
                let (song, now) = match d {
                    Do::Start(song, ..) => (Some(song), true),
                    Do::Next(song) => (song, false),
                };
                let ok = song.as_ref().is_none_or(|s| !self.bad.contains(&s.path.file_stem().unwrap().to_str().unwrap()));
                if let Some(id) = song.as_ref().map(|s| s.id).filter(|_| now || !ok) {
                    events.push(if ok { Event::Started(id) } else { Event::Failed { id, why: "bad".into() } });
                }
                *(if now { &mut self.now } else { &mut self.next }) = song.filter(|_| ok);
            }
            events.iter().for_each(|e| self.hears(e));
        }

        fn hears(&mut self, e: &Event) {
            let (all, failed) = self.queue.event(e);
            self.failed += failed.is_some() as usize;
            self.does(all);
        }

        /// The song ends: what was named follows.
        fn over(&mut self) {
            self.now = self.next.take();
            if let Some(id) = self.now.as_ref().map(|s| s.id) {
                self.hears(&Event::Started(id));
            }
        }

        fn heard(&self) -> String {
            let heard = self.now.as_ref().map_or("-".into(), |s| s.path.file_stem().unwrap().to_string_lossy().into_owned());
            if self.now.is_some() {
                assert_eq!(heard, self.queue.current().unwrap().title, "the queue thinks another one plays");
            }
            heard
        }

        fn play(&mut self, n: usize, index: usize) {
            let all = self.queue.play(list(n), index, 0.0, true);
            self.does(all);
        }

        /// This one and those that follow, until it ends.
        fn rest(&mut self, most: usize) -> String {
            let mut all = vec![];
            while self.now.is_some() && all.len() < most {
                all.push(self.heard());
                self.over();
            }
            all.join(" ")
        }
    }

    #[test]
    fn songs_follow_each_other() {
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(5, 2);
        assert_eq!(f.rest(9), "2 3 4");
        let mut f = Fake::new(false, Repeat::All, &[]);
        f.play(3, 1);
        assert_eq!(f.rest(6), "1 2 0 1 2 0");
        let mut f = Fake::new(false, Repeat::One, &[]);
        f.play(3, 1);
        assert_eq!(f.rest(3), "1 1 1");
        let all = f.queue.step(true, 1.0, true);
        f.does(all);
        assert_eq!(f.rest(2), "2 2");
    }

    #[test]
    fn shuffle_plays_each_once_and_can_change_midway() {
        let mut f = Fake::new(true, Repeat::Off, &[]);
        f.play(40, 7);
        let heard = f.rest(100);
        let mut all: Vec<usize> = heard.split(' ').map(|s| s.parse().unwrap()).collect();
        assert!(all[0] == 7 && !all.is_sorted());
        all.sort();
        assert_eq!(all, (0..40).collect::<Vec<_>>());

        f.play(40, 7);
        f.over();
        let now = f.heard();
        let all = f.queue.set_shuffle(false);
        f.does(all);
        assert_eq!(f.heard(), now);
        f.over();
        assert_eq!(f.heard(), (now.parse::<usize>().unwrap() + 1).to_string());
    }

    #[test]
    fn a_wish_that_comes_too_late() {
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(50, 3);
        let heard = f.next.clone().unwrap(); // 4 is fading in already...
        let all = f.queue.set_shuffle(true); // ...when shuffle names another one, which the player doesn't take
        f.does(all);
        let all = f.queue.set_repeat(Repeat::One);
        f.does(all);
        f.now = Some(heard.clone());
        f.hears(&Event::Started(heard.id));
        assert_eq!(f.heard(), "4");
        assert_eq!(f.rest(3), "4 4 4");
    }

    /// These are named by their numbers in another list, from 100 on.
    fn wish(f: &mut Fake, numbers: &[usize], first: bool) {
        let all = f.queue.add(numbers.iter().map(|i| Arc::new(Track::named(&i.to_string(), "a", "b"))).collect(), first);
        f.does(all);
    }

    #[test]
    fn songs_wished_for_come_first() {
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(5, 1);
        wish(&mut f, &[100, 101], false);
        wish(&mut f, &[102], false);
        wish(&mut f, &[103], true);
        wish(&mut f, &[101], false); // it waits already
        assert_eq!(f.rest(20), "1 103 100 101 102 2 3 4");
        // One that waits is brought forward, and one of the list itself is heard now and again in its place.
        f.play(4, 0);
        wish(&mut f, &[100, 101, 3], false);
        wish(&mut f, &[3, 3], true);
        assert_eq!(f.rest(20), "0 3 100 101 1 2 3");
        // Later ones come after those that still wait, not at the end.
        f.play(4, 0);
        wish(&mut f, &[100, 101], false);
        f.over();
        wish(&mut f, &[102], false);
        assert_eq!(f.rest(20), "100 101 102 1 2 3");
        // Between two of them; one that waits already moves there, wherever it was.
        let between = |numbers: &[usize], before: usize| {
            let mut f = Fake::new(false, Repeat::Off, &[]);
            f.play(3, 0);
            wish(&mut f, &[100, 101, 102], false);
            let all = f.queue.add_at(numbers.iter().map(|i| Arc::new(Track::named(&i.to_string(), "a", "b"))).collect(), Some(before));
            f.does(all);
            f.rest(20)
        };
        assert_eq!(between(&[103, 104], 1), "0 100 103 104 101 102 1 2");
        assert_eq!(between(&[100, 103], 2), "0 101 100 103 102 1 2");
        assert_eq!((between(&[102], 0), between(&[100], 3), between(&[103], 9)), ("0 102 100 101 1 2".into(), "0 101 102 100 1 2".into(), "0 100 101 102 103 1 2".into()));
        // Back and forward again; and at the end of the list, around.
        let mut f = Fake::new(false, Repeat::All, &[]);
        f.play(3, 1);
        wish(&mut f, &[100], false);
        for (forward, heard) in [(false, "0"), (true, "100"), (true, "1"), (true, "2"), (true, "0")] {
            let all = f.queue.step(forward, 0.0, true);
            f.does(all);
            assert_eq!(f.heard(), heard);
        }
        wish(&mut f, &[101], false);
        assert_eq!(f.rest(6), "0 101 100 1 2 0");
        // The one that is repeated lets them through.
        let mut f = Fake::new(false, Repeat::One, &[]);
        f.play(3, 1);
        wish(&mut f, &[100], true);
        assert_eq!(f.rest(4), "1 100 100 100");
        // Unless they can't be played: then nothing changes.
        f.play(3, 1);
        wish(&mut f, &[100, 101], true);
        let all = f.queue.without(|t| t.title.starts_with("10"));
        f.does(all);
        assert_eq!(f.rest(3), "1 1 1");
        // Without a song there is nothing to come after.
        let mut f = Fake::new(false, Repeat::Off, &[]);
        wish(&mut f, &[100], true);
        assert!(f.now.is_none() && f.queue.current().is_none());
    }

    #[test]
    fn wishes_survive_shuffle_and_failures() {
        let mut f = Fake::new(false, Repeat::Off, &["101"]);
        f.play(30, 3);
        wish(&mut f, &[100, 101, 102], false);
        for shuffle in [true, false, true] {
            let all = f.queue.set_shuffle(shuffle);
            f.does(all);
        }
        f.over();
        let all = f.queue.set_shuffle(false);
        f.does(all);
        assert_eq!((f.rest(4).as_str(), f.failed), ("100 102 4 5", 1));
        // All of a shuffled list, each once.
        let mut f = Fake::new(true, Repeat::Off, &[]);
        f.play(30, 3);
        wish(&mut f, &[100, 101], true);
        let heard = f.rest(99);
        let mut all: Vec<usize> = heard.split(' ').map(|s| s.parse().unwrap()).collect();
        assert_eq!(all[..3], [3, 100, 101]);
        all.sort();
        assert_eq!(all, (0..30).chain([100, 101]).collect::<Vec<_>>());
        // The wish comes when the next one is fading in already: it is heard after that.
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(6, 1);
        let begun = f.next.clone().unwrap();
        wish(&mut f, &[100, 101], true);
        f.now = Some(begun.clone());
        f.hears(&Event::Started(begun.id));
        assert_eq!(f.rest(9), "2 100 101 3 4 5");
        // Songs of a drive that is gone are left out.
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(3, 0);
        let mut far = Track::named("100", "a", "b");
        far.path = Path::new("X:/Music").join(far.path.file_name().unwrap());
        let all = f.queue.add(vec![Arc::new(far)], true);
        f.does(all);
        assert!(f.queue.without(|t| t.path.starts_with("Y:/")).is_empty());
        let all = f.queue.without(|t| t.path.starts_with("X:/"));
        f.does(all);
        assert_eq!((f.rest(9).as_str(), f.failed), ("0 1 2", 0));
    }

    #[test]
    fn the_buttons() {
        let mut f = Fake::new(false, Repeat::Off, &["1"]);
        f.play(4, 2);
        let mut press = |forward, seconds| {
            let all = f.queue.step(forward, seconds, true);
            let n = all.len();
            f.does(all);
            (f.heard(), n)
        };
        assert_eq!(press(false, 10.0).0, "2");
        assert_eq!(press(false, 1.0).0, "2"); // 1 can't be played, and back from there it goes on forward
        assert_eq!(press(false, 1.0).0, "0"); // now it is known
        assert_eq!(press(false, 1.0).0, "0");
        assert_eq!(press(true, 1.0).0, "2");
        assert_eq!(press(true, 1.0).0, "3");
        assert_eq!(press(true, 1.0), ("3".into(), 0));
    }

    #[test]
    fn those_that_come_can_be_moved_and_dropped() {
        let names = |f: &Fake| [f.queue.waiting(), f.queue.coming(9)].map(|l| l.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(""));
        let mut f = Fake::new(false, Repeat::All, &[]);
        f.play(6, 2);
        assert_eq!(names(&f), ["", "34501"]);
        let moves = |f: &mut Fake, from, to| {
            let all = f.queue.move_waiting(from, to);
            f.does(all);
            names(f)
        };
        assert_eq!(moves(&mut f, 0, 4), ["", "45013"]);
        assert_eq!(moves(&mut f, 3, 0), ["", "14503"]);
        wish(&mut f, &[7, 8], false);
        assert_eq!(moves(&mut f, 3, 0), ["478", "1503"]);
        assert_eq!(moves(&mut f, 1, 3), ["48", "17503"]);
        assert_eq!(moves(&mut f, 7, 0), ["48", "17503"]);
        for (which, left) in [(1, ["4", "17503"]), (1, ["4", "7503"]), (4, ["4", "750"]), (9, ["4", "750"])] {
            let all = f.queue.drop_waiting(Some(which));
            f.does(all);
            assert_eq!(names(&f), left);
        }
        assert_eq!(f.rest(6), "2 4 7 5 0 2");
        let all = f.queue.drop_all();
        f.does(all);
        assert_eq!((names(&f), f.rest(2)), (["", ""].map(String::from), "4 4".into()));
    }

    #[test]
    fn songs_that_are_to_be_deleted_and_are_not() {
        let mut f = Fake::new(false, Repeat::All, &[]);
        f.play(4, 0);
        let all = f.queue.without(|t| ["1", "2"].contains(&t.title.as_str()));
        f.does(all);
        assert_eq!(f.rest(4), "0 3 0 3");
        let all = f.queue.with(|t| t.title == "1");
        assert_eq!(all.len(), 1);
        f.does(all);
        assert_eq!((f.rest(4).as_str(), f.queue.with(|t| t.title == "3").len()), ("0 1 3 0", 0));
    }

    #[test]
    fn songs_that_come_back() {
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(3, 0);
        wish(&mut f, &[100, 101, 102], false);
        let all = f.queue.drop_waiting(Some(2));
        f.does(all);
        let all = f.queue.without(|t| t.title.len() == 3);
        f.does(all);
        // Wished for again, it is heard, wherever it is put; the other one isn't.
        wish(&mut f, &[101], true);
        assert_eq!(f.rest(9), "0 101 1 2");
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(3, 0);
        wish(&mut f, &[100, 101, 102], false);
        let all = f.queue.drop_waiting(Some(2));
        f.does(all);
        let all = f.queue.without(|t| t.title.len() == 3);
        f.does(all);
        // All that still wait, but not the one that was dropped, though it is in the order again.
        let all = f.queue.set_shuffle(true);
        f.does(all);
        let all = f.queue.with(|t| t.title.len() == 3);
        f.does(all);
        let all = f.queue.set_shuffle(false);
        f.does(all);
        assert_eq!(f.rest(9), "0 100 101 1 2");
    }

    #[test]
    fn songs_that_cannot_be_played_are_passed_over() {
        let mut f = Fake::new(false, Repeat::All, &["0", "2", "3"]);
        f.play(5, 0);
        assert_eq!((f.rest(5).as_str(), f.failed), ("1 4 1 4 1", 3));
        // The drive is gone: it doesn't try thousands.
        let mut f = Fake::new(false, Repeat::Off, &["0", "1", "2", "3", "4", "5", "6"]);
        f.play(9, 0);
        assert_eq!((f.heard().as_str(), f.failed), ("-", 5));
        let mut f = Fake::new(false, Repeat::One, &["0"]);
        f.play(1, 0);
        assert_eq!((f.heard().as_str(), f.failed), ("-", 1));
    }

    #[test]
    fn what_is_dropped_stays_away() {
        let names = |songs: Vec<Arc<Track>>| songs.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(" ");
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(5, 1);
        wish(&mut f, &[100, 101, 102, 103], false);
        let all = f.queue.drop_waiting(Some(1));
        f.does(all);
        let all = f.queue.play_waiting(1, true); // 100 is passed over
        f.does(all);
        for shuffle in [true, false] {
            let all = f.queue.set_shuffle(shuffle);
            f.does(all);
        }
        assert_eq!((names(f.queue.waiting()), names(f.queue.coming(9))), ("103".into(), "2 3 4".into()));
        let all = f.queue.drop_waiting(None);
        f.does(all);
        assert_eq!(f.rest(9), "102 2 3 4");
        // The one that is fading in already is heard, and what follows is right.
        for more in [&[100, 101][..], &[100]] {
            f.play(4, 1);
            wish(&mut f, more, false);
            let begun = f.next.clone().unwrap();
            let all = f.queue.drop_waiting(Some(0));
            f.does(all);
            f.now = Some(begun.clone());
            f.hears(&Event::Started(begun.id));
            assert_eq!(names(f.queue.waiting()), if more.len() > 1 { "101" } else { "" });
            assert_eq!(f.rest(9), if more.len() > 1 { "100 101 2 3" } else { "100 2 3" });
        }
    }

    #[test]
    fn back_from_songs_that_wait() {
        let names = |songs: Vec<Arc<Track>>| songs.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join(" ");
        let mut f = Fake::new(false, Repeat::Off, &[]);
        f.play(6, 2);
        wish(&mut f, &[100, 101], false);
        let step = |f: &mut Fake, forward: bool| {
            let all = f.queue.step(forward, 0.0, true);
            f.does(all);
            (f.heard(), names(f.queue.waiting()), names(f.queue.coming(9)))
        };
        let is = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(step(&mut f, false), is("1", "100 101", "2 3 4 5"));
        assert_eq!(step(&mut f, true), is("100", "101", "2 3 4 5"));
        // It waits again.
        assert_eq!(step(&mut f, false), is("1", "100 101", "2 3 4 5"));
        assert_eq!(step(&mut f, false), is("0", "100 101", "1 2 3 4 5"));
        assert_eq!(f.rest(3), "0 100 101");
        assert_eq!(step(&mut f, true), is("2", "", "3 4 5"));
        assert_eq!(step(&mut f, false), is("1", "", "2 3 4 5"));
        // The second of them, and back over both.
        f.play(4, 0);
        wish(&mut f, &[100, 101, 102], false);
        step(&mut f, true);
        assert_eq!(step(&mut f, true), is("101", "102", "1 2 3"));
        assert_eq!(step(&mut f, false), is("100", "101 102", "1 2 3"));
        assert_eq!(step(&mut f, false), is("0", "100 101 102", "1 2 3"));
    }

    /// Whatever is pressed: what is shown to wait is what comes, and nothing is lost or comes twice.
    #[test]
    fn anything_in_any_order() {
        let mut seed = 88172645463325252u64;
        let mut any = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let titles = |songs: Vec<Arc<Track>>| songs.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        for round in 0..4000 {
            let mut f = Fake::new(any(2) == 0, [Repeat::Off, Repeat::All][any(2)], &[]);
            let songs = 1 + any(6);
            f.play(songs, any(songs));
            let mut dropped: HashSet<String> = HashSet::new();
            let mut number = 100;
            for _ in 0..60 {
                if f.now.is_none() {
                    break;
                }
                let (before, waiting, heard) = (f.heard(), titles(f.queue.waiting()), f.queue.heard);
                let mut expect = None;
                match any(10) {
                    0 | 1 => {
                        let first = any(2) == 0;
                        let new: Vec<usize> = (0..1 + any(3)).map(|i| number + i).collect();
                        number += new.len();
                        wish(&mut f, &new, first);
                        let new: Vec<String> = new.iter().map(|n| n.to_string()).collect();
                        expect = Some((before, if first { [new, waiting].concat() } else { [waiting, new].concat() }));
                    }
                    2 if !waiting.is_empty() => {
                        let i = any(waiting.len());
                        let begun = f.next.clone().filter(|_| any(3) == 0);
                        let all = f.queue.drop_waiting(Some(i));
                        f.does(all);
                        let mut left = waiting.clone();
                        let gone = left.remove(i);
                        if let Some(begun) = begun {
                            // It was fading in already.
                            let name = begun.path.file_stem().unwrap().to_string_lossy().into_owned();
                            f.now = Some(begun.clone());
                            f.hears(&Event::Started(begun.id));
                            if i > 0 {
                                left.remove(0);
                                dropped.insert(gone);
                            }
                            expect = Some((name, left));
                        } else {
                            dropped.insert(gone);
                            expect = Some((before, left));
                        }
                    }
                    3 if !waiting.is_empty() => {
                        let (from, to) = (any(waiting.len()), any(waiting.len()));
                        let all = f.queue.move_waiting(from, to);
                        f.does(all);
                        let mut moved = waiting;
                        let song = moved.remove(from);
                        moved.insert(to, song);
                        expect = Some((before, moved));
                    }
                    4 if !waiting.is_empty() => {
                        let i = any(waiting.len());
                        let all = f.queue.play_waiting(i, true);
                        f.does(all);
                        dropped.extend(waiting[..i].iter().cloned());
                        expect = Some((waiting[i].clone(), waiting[i + 1..].to_vec()));
                    }
                    5 => {
                        let coming = titles(f.queue.coming(99));
                        if !coming.is_empty() {
                            let i = any(coming.len());
                            let all = f.queue.play_waiting(i, false);
                            f.does(all);
                            expect = Some((coming[i].clone(), waiting));
                        }
                    }
                    6 => {
                        let on = !f.queue.shuffle();
                        let all = f.queue.set_shuffle(on);
                        f.does(all);
                        expect = Some((before, waiting));
                    }
                    7 if f.queue.at > 0 => {
                        let at = f.queue.at;
                        let all = f.queue.step(false, 0.0, true);
                        f.does(all);
                        let again = if heard > 0 && f.queue.at < at { vec![before] } else { vec![] };
                        let now = f.heard(); // it may be the last of those, by going around
                        expect = Some((now.clone(), [again, waiting].concat().into_iter().filter(|t| *t != now).collect()));
                    }
                    9 if any(2) == 0 && f.queue.waiting().len() + f.queue.coming(99).len() > 1 => {
                        // Of all that are seen there.
                        let mut seen = [waiting.clone(), titles(f.queue.coming(99))].concat();
                        let named = |s: &Song| s.path.file_stem().unwrap().to_string_lossy().into_owned();
                        let begun = f.next.clone().filter(|s| any(3) == 0 && named(s) != before);
                        let (from, to) = (any(seen.len()), any(seen.len()));
                        let song = seen.remove(from);
                        let all = if any(3) == 0 {
                            if begun.as_ref().is_none_or(|b| named(b) != song) {
                                dropped.insert(song);
                            }
                            f.queue.drop_waiting(Some(from))
                        } else {
                            seen.insert(to, song);
                            f.queue.move_waiting(from, to)
                        };
                        f.does(all);
                        let mut now = before.clone();
                        if let Some(begun) = begun {
                            // It was fading in already: it is heard, and then all the others as they are now.
                            now = named(&begun);
                            f.now = Some(begun.clone());
                            f.hears(&Event::Started(begun.id));
                            seen.retain(|t| *t != now);
                            if f.queue.repeat == Repeat::All {
                                seen.push(before);
                            }
                        }
                        assert_eq!([titles(f.queue.waiting()), titles(f.queue.coming(99))].concat(), seen, "round {round}");
                        assert_eq!(f.heard(), now, "round {round}");
                    }
                    8 if !waiting.is_empty() => {
                        let all = f.queue.step(true, 0.0, true);
                        f.does(all);
                        expect = Some((waiting[0].clone(), waiting[1..].to_vec()));
                    }
                    _ if !waiting.is_empty() => {
                        f.over();
                        expect = Some((waiting[0].clone(), waiting[1..].to_vec()));
                    }
                    _ => f.over(),
                }
                if f.now.is_none() {
                    break;
                }
                let is = (f.heard(), titles(f.queue.waiting()));
                if let Some(expect) = expect {
                    assert_eq!(is, expect, "round {round}");
                }
                let all = [vec![is.0], is.1, titles(f.queue.coming(99))].concat();
                assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "round {round}: twice in {all:?}");
                assert!(all.iter().all(|t| !dropped.contains(t)), "round {round}: {dropped:?} in {all:?}");
                let mut places = f.queue.order.clone();
                places.sort();
                places.dedup();
                assert_eq!(places.len(), f.queue.order.len(), "round {round}");
                assert!((0..f.queue.list.len()).all(|i| places.contains(&i) || f.queue.bad.contains(&i)), "round {round}");
            }
        }
    }

    #[test]
    fn those_that_wait_can_be_moved_and_dropped() {
        let names = |songs: Vec<Arc<Track>>| songs.iter().map(|t| t.title.clone()).collect::<Vec<_>>().join("");
        let mut f = Fake::new(false, Repeat::Off, &["y"]);
        f.play(5, 1);
        let wish = |f: &mut Fake, name: &str| {
            let all = f.queue.add(vec![Arc::new(Track::named(name, "a", "b"))], false);
            f.does(all);
        };
        assert_eq!((names(f.queue.waiting()), names(f.queue.coming(9)), names(f.queue.coming(2))), ("".into(), "234".into(), "23".into()));
        "wxyz".chars().for_each(|c| wish(&mut f, &c.to_string()));
        let does = |f: &mut Fake, all: Vec<Do>| {
            f.does(all);
            (names(f.queue.waiting()), names(f.queue.coming(9)))
        };
        let all = f.queue.move_waiting(0, 3);
        assert_eq!(does(&mut f, all), ("xyzw".into(), "234".into()));
        let all = f.queue.drop_waiting(Some(2));
        assert_eq!(does(&mut f, all), ("xyw".into(), "234".into()));
        assert!(f.queue.drop_waiting(Some(6)).is_empty() && f.queue.move_waiting(0, 6).is_empty() && f.queue.play_waiting(3, true).is_empty() && f.queue.play_waiting(3, false).is_empty());
        // One that comes later, now: those that wait still do.
        let all = f.queue.play_waiting(1, false);
        assert_eq!(does(&mut f, all), ("xyw".into(), "4".into()));
        assert_eq!(f.heard(), "3");
        f.over();
        assert_eq!((f.heard(), names(f.queue.waiting())), ("x".into(), "yw".into()));
        // One of those that wait, now: the one before it is gone.
        let all = f.queue.play_waiting(1, true);
        assert_eq!(does(&mut f, all), ("".into(), "4".into()));
        assert_eq!(f.heard(), "w");
        wish(&mut f, "v");
        let all = f.queue.drop_waiting(None);
        assert_eq!(does(&mut f, all), ("".into(), "4".into()));
        f.over();
        assert_eq!((f.heard(), f.queue.drop_waiting(None).len()), ("4".into(), 0));
        f.over();
        assert_eq!(f.heard(), "-");
        // Around the end, if it goes around.
        let mut f = Fake::new(false, Repeat::All, &[]);
        f.play(4, 2);
        assert_eq!(names(f.queue.coming(9)), "301");
        let all = f.queue.play_waiting(1, false);
        f.does(all);
        assert_eq!((f.heard(), names(f.queue.coming(9))), ("0".into(), "123".into()));
        assert!(Queue::new(false, Repeat::All, 1).coming(3).is_empty() && Queue::new(false, Repeat::Off, 1).waiting().is_empty());
    }
}
