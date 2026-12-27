//! What is asked before anything is copied to an iPod, or from one to this computer: how many songs that are, whether
//! there is room, and which playlists go with them.

use super::*;
use crate::copy::{Piece, Wanted};
use crate::fetch;
use crate::ipod::{self, Known};

/// The text, and whether it is a warning.
type Say = (String, bool);

pub(super) struct Question {
    pub ipod: Arc<Ipod>,
    /// The folder of this computer that songs of the iPod go to; None if they go to the iPod.
    home: Option<PathBuf>,
    /// What is selected in the list, if that isn't all of it; and what it is.
    pub one: Option<(Offer, String)>,
    pub all: Offer,
    lines: Vec<Say>,
}

/// What could be copied.
pub(super) struct Offer {
    pub order: Order,
    /// So many more songs are there already, or can't be converted.
    pub there: usize,
    pub cannot: usize,
    /// Among those that are copied: there is one like it, but it isn't quite the same.
    alike: usize,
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
        Offer { order: Order { songs, lists, smarts: vec![], words: None }, there, cannot: cannot.len(), alike: 0, bytes, fits }
    }

    /// The other way: songs of an iPod, into this folder. `lists` are the iPod's.
    fn home(ipod: &Ipod, ui: &Ui, folder: &Path, mut songs: Vec<Arc<Track>>, lists: &[&List]) -> Offer {
        let (mut seen, mut here) = (HashSet::new(), ui.stand_ins());
        let known = Known::new(&ui.here.tracks);
        let (mut there, mut cannot, mut alike, mut missing) = (HashMap::new(), 0, 0, vec![]);
        // One without a file on the iPod mustn't take the one here that stands for another.
        songs.sort_by_key(|t| t.gone);
        for song in songs.into_iter().filter(|t| seen.insert(t.path.clone())) {
            match here(&song) {
                Some(file) => drop(there.insert(song.path.clone(), file.clone())),
                None if song.gone => cannot += 1,
                None => {
                    alike += known.find(&song).is_some_and(|t| ui.home_of(t).is_none()) as usize;
                    missing.push(song);
                }
            }
        }
        // Nor were those of a playlist offered, but some may be here.
        let n = there.len();
        for song in lists.iter().flat_map(|l| &l.songs).filter(|t| t.gone) {
            if seen.insert(song.path.clone()) && let Some(file) = here(song) {
                there.insert(song.path.clone(), file.clone());
            }
        }
        let lists = lists.iter().filter_map(|l| wanted_here(the_same_here(ipod, ui, &known, l), l, &there, &missing)).collect();
        let bytes = missing.iter().map(|t| t.size()).sum();
        let fits = missing.is_empty() || ipod::space(folder).is_none_or(|(free, _)| free >= bytes + fetch::SPARE);
        Offer { order: Order { songs: missing, lists, smarts: vec![], words: None }, there: n, cannot, alike, bytes, fits }
    }

    /// There is something to do.
    pub fn is_any(&self) -> bool {
        !self.order.songs.is_empty() || !self.order.lists.is_empty()
    }

    pub fn is_good(&self) -> bool {
        self.is_any() && self.fits
    }

    fn lines_home(&self, folder: &Path) -> Vec<Say> {
        let (songs, lists) = (&self.order.songs, &self.order.lists);
        let size = bytes(self.bytes.max(1_000_000));
        let first = match (songs.len(), self.there) {
            (0, 0) if self.cannot > 0 => t("None of these can be copied").into(),
            (0, 0) => t("There are no songs in it").into(),
            (0, 1) => t("The song is on this computer already").into(),
            (0, _) => t("All of these are on this computer already").into(),
            (1, 0) => say!("“{}”, about {}", songs[0].title, size),
            (n, 0) => say!("{}, about {}", count(n, "song"), size),
            (n, there) => say!("{}, about {}", count(n, "song"), size) + "  ·  " + &if there == 1 { t("1 more is here already").into() } else { say!("{} more are here already", there) },
        };
        let mut lines = vec![(first, false)];
        if !songs.is_empty() {
            lines.push((say!("By artist and album, into {}", folder.display()), false));
        }
        if !self.fits {
            lines.push((say!("There isn't enough room: {} free", bytes(ipod::space(folder).map_or(0, |s| s.0))), true));
        }
        if self.cannot > 0 {
            lines.push((if self.cannot == 1 { t("1 can't be: its file is missing on the iPod").into() } else { say!("{} can't be: their files are missing on the iPod", self.cannot) }, true));
        }
        if self.alike > 0 {
            lines.push((if self.alike == 1 { t("One like it is here, but it isn't quite the same").into() } else { say!("{} have one like them here, but not quite the same", self.alike) }, false));
        }
        let known = lists.iter().filter(|l| l.known.is_some()).count();
        match &lists[..] {
            [] => {}
            [one] if known == 0 => lines.push((say!("As a playlist here, too: “{}”", one.name), false)),
            [one] => lines.push((say!("The playlist here gets {} more: “{}”", one.songs.len(), one.name), false)),
            all if known == 0 => lines.push((say!("{} playlists come with them", all.len()), false)),
            all if known == 1 => lines.push((say!("{} playlists come too; 1 here gets what it is lacking", all.len()), false)),
            all => lines.push((say!("{} playlists come too; {} here get what they are lacking", all.len(), known), false)),
        }
        lines
    }

    fn lines(&self, ipod: &Ipod) -> Vec<Say> {
        let (songs, lists) = (&self.order.songs, &self.order.lists);
        let size = bytes(self.bytes.max(1_000_000));
        let first = match (songs.len(), self.there) {
            (0, 0) if self.cannot == 0 => t("There are no songs in it").into(),
            (0, 0) => t("None of these can be copied").into(),
            (0, _) if self.cannot > 0 => t("The others are on it already").into(),
            (0, 1) => t("The song is on it already").into(),
            (0, _) if !lists.is_empty() => t("All the songs are on it already").into(),
            (0, _) => t("All of these are on it already").into(),
            (1, 0) => say!("“{}”, about {}", songs[0].title, size),
            (n, 0) => say!("{}, about {}", count(n, "song"), size),
            (n, there) => say!("{}, about {}", count(n, "song"), size) + "  ·  " + &if there == 1 { t("1 more is on it already").into() } else { say!("{} more are on it already", there) },
        };
        let converted = songs.iter().filter(|t| !copy::is_known(&t.path)).count();
        let second = match () {
            () if !self.fits => (say!("There isn't enough room: {} free", bytes(ipod.space.map_or(0, |s| s.0))), true),
            () if self.cannot > 0 => (if cfg!(windows) { say!("{} can't be: ffmpeg.exe is needed to convert them", count(self.cannot, "other")) } else { say!("{} can't be: ffmpeg is needed to convert them", count(self.cannot, "other")) }, true),
            () if converted == 0 => (String::new(), false),
            () if converted == songs.len() => (t("Converted to AAC on the way; your files stay as they are").into(), false),
            () => (say!("{} of them converted to AAC on the way; your files stay as they are", converted), false),
        };
        let (known, stay) = (lists.iter().filter(|l| l.known.is_some()).count(), lists.iter().map(|l| l.stay).sum::<usize>());
        let third = match &lists[..] {
            [] => String::new(),
            [one] if known == 0 => say!("As a playlist, too: “{}”", one.name),
            [one] if one.stay == 0 => say!("The playlist there becomes the same as here: “{}”", one.name),
            [one] => say!("The playlist there becomes as here, but keeps {} more: “{}”", one.stay, one.name),
            all if known == 0 => say!("{} playlists go with them", all.len()),
            all if known == all.len() && stay == 0 => say!("{} playlists there become the same", known),
            all if known == all.len() => say!("{} playlists there become as here, but keep {} more", known, stay),
            all if known == 1 && stay == 0 => say!("{} playlists go too; 1 there becomes the same", all.len()),
            all if known == 1 => say!("{} playlists go too; 1 there becomes as here, but keeps {} more", all.len(), stay),
            all if stay == 0 => say!("{} playlists go too; {} there become the same", all.len(), known),
            all => say!("{} playlists go too; {} there become as here, but keep {} more", all.len(), known, stay),
        };
        [(first, false), second, (third, false)].into_iter().filter(|l| !l.0.is_empty()).collect()
    }
}

/// A playlist of an iPod as one of this computer. If there is one of that name, `known`, it only gets what it lacks.
fn wanted_here(known: Option<&List>, list: &List, there: &HashMap<PathBuf, Arc<Track>>, copied: &[Arc<Track>]) -> Option<Wanted> {
    let its_own = Known::new(known.map_or(&[], |l| &l.songs));
    let copied: HashSet<&Path> = copied.iter().map(|t| t.path.as_path()).collect();
    let mut seen = HashSet::new();
    let new = list.songs.iter().filter(|t| seen.insert(&t.path) && its_own.find(t).is_none());
    let piece = |t: &Arc<Track>| there.get(&t.path).cloned().map(Piece::There).or_else(|| copied.contains(t.path.as_path()).then(|| Piece::New(t.path.clone())));
    let songs: Vec<_> = new.filter_map(piece).collect();
    (!songs.is_empty()).then(|| Wanted { name: list.name.trim().into(), known: known.map(|l| l.pid), stay: 0, songs })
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

type Paths = HashSet<PathBuf>;

fn paths<'a>(songs: impl IntoIterator<Item = &'a Arc<Track>>) -> Paths {
    songs.into_iter().map(|t| t.path.clone()).collect()
}

/// Playlists of one name, here and there: which of theirs belongs to our `which`. It is the one that has the most in common
/// with it, and not with another one of ours. Of ours it is also said how many songs they have in all.
fn partner(which: usize, ours: &[(Paths, usize)], theirs: &[Paths]) -> Option<usize> {
    let mut pairs = vec![];
    for (o, (songs, all)) in ours.iter().enumerate() {
        pairs.extend(theirs.iter().enumerate().map(|(t, theirs)| (2_000 * songs.intersection(theirs).count() / (all + theirs.len()).max(1), o, t)));
    }
    pairs.sort_by_key(|(alike, o, t)| (std::cmp::Reverse(*alike), *o, *t));
    let (mut took, mut taken) = (HashSet::new(), HashSet::new());
    for (alike, o, t) in pairs {
        // With nothing in common it is another list, unless it is our only one of that name.
        if (alike > 0 || ours.len() == 1) && !took.contains(&o) && !taken.contains(&t) {
            if o == which {
                return Some(t);
            }
            took.insert(o);
            taken.insert(t);
        }
    }
    None
}

/// The playlist here that gets the songs of this one of the iPod.
fn the_same_here<'a>(ipod: &Ipod, ui: &'a Ui, ours: &Known, list: &List) -> Option<&'a List> {
    let is_named = |l: &&List| l.name.trim() == list.name.trim();
    let here: Vec<&List> = ui.lists.iter().filter(is_named).collect();
    let there: Vec<&List> = ipod.playlists.iter().filter(is_named).collect();
    let songs: Vec<_> = there.iter().map(|l| (paths(l.songs.iter().filter_map(|t| ours.find(t))), l.songs.len())).collect();
    let which = there.iter().position(|l| l.key() == list.key())?;
    partner(which, &songs, &here.iter().map(|l| paths(&l.songs)).collect::<Vec<_>>()).map(|i| here[i])
}

/// The playlist there that this one becomes: it has the same name.
fn the_same<'a>(ipod: &'a Ipod, ui: &Ui, known: &Known, list: &List) -> Option<&'a List> {
    let is_named = |l: &&List| l.name.trim() == list.name.trim();
    let there: Vec<&List> = ipod.playlists.iter().filter(|p| ui.is_free(&Some(ipod.root.clone()), p) && p.pid != 0).filter(is_named).collect();
    let here: Vec<&List> = ui.lists.iter().filter(is_named).collect();
    let songs: Vec<_> = here.iter().map(|l| (paths(l.songs.iter().filter_map(|t| known.find(t))), l.songs.len())).collect();
    let which = here.iter().position(|l| l.key() == list.key())?;
    partner(which, &songs, &there.iter().map(|l| paths(&l.songs)).collect::<Vec<_>>()).map(|i| there[i])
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
            () if self.copying.is_some() => Some(t("Songs are being copied already").into()),
            () if self.changing.contains(&ipod.root) => Some(t("Its list is still being written").into()),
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

    /// The folder for songs of this iPod, or it is said why not now.
    fn can_fetch(&mut self, root: &Path) -> Option<PathBuf> {
        let folder = self.folders.first().cloned().unwrap_or_default();
        let why = match () {
            () if self.copying.is_some() => t("Songs are being copied already").into(),
            () if self.changing.iter().any(|r| r == root) => t("Its list is still being written").into(),
            () if self.folders.is_empty() => t("Choose your music folder first, at the bottom left: the songs go into it").into(),
            () if self.ipods.iter().any(|(i, _)| folder.starts_with(&i.root)) => t("The music folder is on an iPod. Choose one of this computer first").into(),
            () if !folder.is_dir() => say!("The music folder isn't there now: {}", folder.display()),
            // Until then many a song would seem to be missing here.
            () if self.scanning.is_some() => t("Your music folder is still being read: try again when that is done").into(),
            () => return Some(folder),
        };
        self.say(why);
        None
    }

    /// Which file of this computer stands for a song of an iPod. Each one only for one song, unless the iPod has the very same
    /// twice; and none that is on an iPod itself.
    pub(super) fn stand_ins<'a>(&'a self) -> impl FnMut(&Track) -> Option<&'a Arc<Track>> + 'a {
        let (known, mut taken) = (Known::new(&self.here.tracks), HashMap::new());
        move |song| {
            let all = (song.title.clone(), song.artist.clone(), song.album.clone(), song.place, song.size(), song.seconds.to_bits());
            known.files(song).find(|f| self.home_of(f).is_none() && *taken.entry(&f.path).or_insert_with(|| all.clone()) == all)
        }
    }

    /// These songs of this computer to the iPod, or those of the iPod into a folder; or a playlist of there, by its key.
    pub(super) fn offer(&self, ipod: &Ipod, home: Option<&Path>, songs: Vec<Arc<Track>>, list: Option<&str>) -> Offer {
        let lists = if home.is_some() { &ipod.playlists } else { &self.lists };
        let list: Vec<_> = list.and_then(|key| lists.iter().find(|l| l.key() == key)).into_iter().collect();
        self.offer_with(ipod, home, songs, &list)
    }

    fn offer_with(&self, ipod: &Ipod, home: Option<&Path>, songs: Vec<Arc<Track>>, lists: &[&List]) -> Offer {
        match home {
            Some(folder) => Offer::home(ipod, self, folder, songs, lists),
            None => Offer::new(ipod, self, songs, lists),
        }
    }

    /// Are these to be copied?
    pub(super) fn ask_for(&mut self, songs: Vec<Arc<Track>>, list: Option<&str>) {
        if let Some(ipod) = self.can_copy() {
            let all = self.offer(&ipod, None, songs, list);
            self.put_question(ipod, None, None, all);
        }
    }

    /// The same of songs of an iPod, to this computer.
    pub(super) fn fetch(&mut self, songs: Vec<Arc<Track>>, list: Option<&str>) {
        let Some(ipod) = songs.first().and_then(|t| self.home_of(t)).map(|i| self.ipods[i].0.clone()) else { return };
        if let Some(folder) = self.can_fetch(&ipod.root) {
            let all = self.offer(&ipod, Some(&folder), songs, list);
            self.put_question(ipod, Some(folder), None, all);
        }
    }

    /// All songs and all playlists.
    pub(super) fn fetch_all(&mut self, root: &Path) {
        let Some(ipod) = self.ipods.iter().find(|(i, _)| i.root == root).map(|(i, _)| i.clone()) else { return };
        if let Some(folder) = self.can_fetch(root) {
            let songs = ipod.songs.iter().chain(&ipod.files).cloned().collect();
            let all = self.offer_with(&ipod, Some(&folder), songs, &ipod.playlists.iter().collect::<Vec<_>>());
            self.put_question(ipod, Some(folder), None, all);
        }
    }

    /// What of the list is to be copied to the iPod?
    pub fn ask(&mut self) {
        if let Some(ipod) = self.can_copy() {
            self.ask_of_list(ipod, None);
        }
    }

    /// What of the iPod's list is to be copied to this computer?
    pub fn ask_home(&mut self) {
        let Some(ipod) = self.ipod().cloned() else { return };
        if let Some(folder) = self.can_fetch(&ipod.root) {
            self.ask_of_list(ipod, Some(folder));
        }
    }

    fn ask_of_list(&mut self, ipod: Arc<Ipod>, home: Option<PathBuf>) {
        let to = home.as_deref();
        let one = self.selected.filter(|_| self.rows.len() > 1);
        let several = self.several.len();
        let (one, all) = match &self.rows {
            Rows::Songs(songs) => {
                // What a search has left of a playlist isn't the playlist.
                let list = if let View::Playlist(key) = &self.view && self.query.trim().is_empty() { Some(key.as_str()) } else { None };
                let one = one.and_then(|i| songs.get(i)).map(|song| match several {
                    0 => (self.offer(&ipod, to, vec![song.clone()], None), t("Only this song").to_string(), say!("“{}”", song.title)),
                    n => (self.offer(&ipod, to, self.chosen_songs(), None), say!("Only these {}", n), count(n, "song")),
                });
                (one, self.offer(&ipod, to, songs.clone(), list))
            }
            Rows::Groups(groups) => {
                let (name, are_lists) = match self.view {
                    View::Albums => (t("Only this album"), false),
                    View::Playlists => (t("Only this list"), true),
                    _ => (t("Only this artist"), false),
                };
                let of_group = |g: &Group| self.songs_in(&self.inside(&g.key));
                let one = one.and_then(|i| groups.get(i)).map(|g| (self.offer(&ipod, to, of_group(g), are_lists.then_some(&g.key)), name.to_string(), say!("“{}”", g.name)));
                let lists: Vec<&List> = if are_lists { groups.iter().filter_map(|g| self.list(&g.key)).collect() } else { vec![] };
                (one, self.offer_with(&ipod, to, groups.iter().flat_map(of_group).collect(), &lists))
            }
            _ => return,
        };
        self.put_question(ipod, home, one.filter(|o| o.0.is_any()), all);
    }

    fn put_question(&mut self, ipod: Arc<Ipod>, home: Option<PathBuf>, one: Option<(Offer, String, String)>, all: Offer) {
        let mut lines = home.as_ref().map_or_else(|| all.lines(&ipod), |folder| all.lines_home(folder));
        if let Some((_, _, name)) = one.as_ref().filter(|o| o.0.is_good()) {
            lines.push((say!("Selected: {}", name), false));
        }
        self.question = Some(Question { ipod, home, one: one.map(|(offer, what, _)| (offer, what)), all, lines });
    }

    pub(super) fn answer(&mut self, one: bool, acts: &mut Vec<Act>) {
        let Some(q) = self.question.take() else { return };
        let offer = if one { q.one.as_ref().map(|o| &o.0) } else { Some(&q.all) };
        match offer.filter(|o| o.is_good()) {
            Some(offer) => acts.push(match &q.home {
                Some(folder) => Act::Fetch(q.ipod.root.clone(), folder.clone(), offer.order.clone()),
                None => Act::Copy(q.ipod.root.clone(), offer.order.clone()),
            }),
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
        let k = self.motion.at(Thing::Dialog, 1.0);
        self.dim(c, 0.55 * k);
        c.veiled(a.all, k, 10.0 * (1.0 - k) * s, |c| self.paint_asked(c, q, &a));
    }

    fn paint_asked(&self, c: &mut Canvas, q: &Question, a: &Asked) {
        let s = self.scale;
        self.floating(c, a.all, 12.0, self.look.panel, self.look.thumb);
        let line = |n: f32| Rect::new(a.all.x + 20.0 * s, a.all.y + n * s, a.all.w - 40.0 * s, 22.0 * s);
        let which = if self.ipods.len() > 1 { format!("  ({})", q.ipod.root.display()) } else { String::new() };
        let title = if q.home.is_some() { say!("Copy to this computer from “{}”", q.ipod.name) } else { say!("Copy to “{}”", q.ipod.name) } + &which;
        if !self.titled(c, a.all, &title, Some(Hit::Cancel)) {
            c.text(self.font(17.0, Weight::Semibold), &title, line(16.0), self.look.text, Align::Left);
        }
        for (i, (text, warns)) in q.lines.iter().enumerate() {
            let color = if *warns { self.look.warn } else if i == 0 { self.look.text } else { self.look.subtle };
            c.text(self.font(14.0, Weight::Regular), text, line(50.0 + 24.0 * i as f32), color, Align::Left);
        }
        self.button(c, a.cancel, None, t("Cancel"), Hit::Cancel, false, false);
        if let (Some(r), Some((offer, name))) = (a.one, &q.one) {
            self.button(c, r, None, name, Hit::CopyOne, false, !offer.is_good());
        }
        let all = match (q.all.order.songs.len(), q.all.order.lists.len()) {
            (0, 1) => t("Copy the list").into(),
            (0, n) if n > 0 => say!("Copy {} lists", n),
            (0, _) => t("Copy").into(),
            (1, _) => t("Copy it").to_string(),
            (n, _) => say!("Copy all {}", n),
        };
        self.button(c, a.every, None, &all, Hit::CopyAll, true, !q.all.is_good());
    }
}

#[cfg(test)]
mod tests;
