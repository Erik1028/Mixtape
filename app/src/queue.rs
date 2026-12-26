//! What plays, what follows, and what to do when a song can't be played. The list is the one the song was started
//! from; looking at another one meanwhile changes nothing.

use crate::library::Track;
use mixtape_player::{Event, Song};
use std::collections::HashSet;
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
    /// Songs of the list that can't be played.
    bad: HashSet<usize>,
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

    /// Nothing to play any more.
    pub fn clear(&mut self) {
        *self = Queue { ids: self.ids, ..Queue::new(self.shuffle, self.repeat, self.random) };
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn play(&mut self, list: Vec<Arc<Track>>, index: usize, at: f64, playing: bool) -> Vec<Do> {
        if index >= list.len() {
            return vec![];
        }
        self.list = list;
        self.named.clear();
        self.bad.clear();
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
            Repeat::One if !self.order.get(self.at).is_some_and(|i| self.bad.contains(i)) => Some(self.at),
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
                self.at = place;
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
        self.arrange(self.order[self.at]);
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
                if let Some(place) = named.and_then(|index| self.order.iter().position(|i| *i == index)) {
                    (self.now, self.at, self.began) = (*id, place, true);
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
                    self.at = place;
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
}
