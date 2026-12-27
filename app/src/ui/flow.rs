//! Cover Flow: all songs, albums or artists as covers beside each other, one of them in the middle. It lies over the page.

use super::*;
use crate::draw::{Icon, hands, tile};
use turned::{Cover, Ground, Pose};

pub mod turned;

/// How long a cover takes to come, once it is read.
const COMES: Duration = Duration::from_millis(220);
/// The window has had one size for so long: now covers are read for it.
const RESTS: Duration = Duration::from_millis(250);
/// The wheel or the letters begin anew after such a pause.
const PAUSE: Duration = Duration::from_millis(200);
const WORD: Duration = Duration::from_millis(1000);
const MODES: [&str; 3] = ["Songs", "Albums", "Artists"];
/// Before the name of a cover that is for here and not for a list.
pub(super) const OURS: &str = "flow:";
/// How dark it gets at both sides.
const DARK: f32 = 0.65;

/// How much darker it is towards both sides.
fn dark_at(wide: f32, x: f32) -> f32 {
    DARK * (1.0 - x.min(wide - x) / (0.24 * wide)).clamp(0.0, 1.0)
}

struct Item {
    /// What it is known by: the song's file, the album or the artist.
    key: String,
    title: String,
    second: String,
    /// The one whose cover it has.
    song: Arc<Track>,
    /// The same for all songs of an album.
    picture: String,
}

struct Source {
    cover: Cover,
    /// The size that it was asked for. 0 if this only stands for one that is still to come.
    size: u32,
    /// There is none: so letters shall stand there, but there are none yet.
    bare: bool,
    /// Letters stand there, painted in this size. 0 if there are none.
    letters: u32,
    came: Option<Instant>,
    before: Option<Cover>,
}

/// While the mouse holds the covers.
struct Grab {
    from: (f32, f32),
    /// It is the second half of a double click.
    double: bool,
    /// Which cover is under it, counted from the first one, with the part of the way to the next.
    holds: f32,
    moved: bool,
    /// Where it was the last few times.
    trail: Vec<(Instant, f32)>,
}

pub struct Flow {
    /// The iPod, or none for this computer.
    root: Option<PathBuf>,
    items: Vec<Item>,
    /// Which one is in the middle; between two while it moves.
    pos: f32,
    target: usize,
    /// From where it moves, since when, and for how long.
    glide: Option<(f32, Instant, f32)>,
    grab: Option<Grab>,
    wheel: (f32, Option<Instant>),
    word: (String, Option<Instant>),
    /// The last click brought another cover to the middle.
    chose: bool,
    sources: HashMap<String, Source>,
    /// How big covers are read, and since when.
    size: (u32, Option<Instant>),
    /// What is behind the covers, and how big: column after column. And the same with the covers.
    back: (Vec<[u8; 4]>, (usize, usize)),
    all: Vec<[u8; 4]>,
    closing: bool,
    /// Not all letters are painted: so many at once would take too long.
    unfinished: bool,
}

/// Where things are on it.
struct Spots {
    all: Rect,
    /// The middle of all covers, and how high those at the sides are.
    x: f32,
    y: f32,
    high: f32,
    /// From the middle to the first one beside it, and from each to the next.
    first: f32,
    step: f32,
    /// How many are seen at each side.
    many: usize,
    modes: [Rect; 3],
    playing: Rect,
    close: Rect,
    title: Rect,
}

impl Spots {
    /// How much bigger the one in the middle is.
    const BIGGER: f32 = 0.06;

    fn pose(&self, away: f32) -> Pose {
        let turn = away.abs().min(1.0);
        let high = (self.high * (1.0 + Spots::BIGGER * (1.0 - turn))).round();
        let x = self.x + if away.abs() <= 1.0 { away * self.first } else { away.signum() * (self.first + (away.abs() - 1.0) * self.step) };
        let pose = Pose { x: 0.0, middle: self.y, high, turn, right: away > 0.0 };
        let left = x - pose.wide() / 2.0;
        // The one that rests in the middle is as sharp as it can be.
        Pose { x: if turn < 0.002 { left.round() } else { left }, turn: if turn < 0.002 { 0.0 } else { turn }, middle: if high % 2.0 == 0.0 { self.y } else { self.y + 0.5 }, ..pose }
    }

    /// Which cover is at a place, counted from the middle: `pose` the other way round.
    fn away(&self, x: f32) -> f32 {
        let x = x - self.x;
        if x.abs() <= self.first { x / self.first } else { x.signum() * (1.0 + (x.abs() - self.first) / self.step) }
    }

    fn most(&self) -> u32 {
        (self.high * (1.0 + Spots::BIGGER)).round() as u32
    }
}

impl Flow {
    fn middle(&self) -> usize {
        (self.pos.round().max(0.0) as usize).min(self.items.len().saturating_sub(1))
    }

    fn go(&mut self, to: isize, now: Instant, calm: bool) {
        self.target = to.clamp(0, self.items.len() as isize - 1) as usize;
        let far = (self.target as f32 - self.pos).abs();
        if calm || far == 0.0 {
            (self.pos, self.glide) = (self.target as f32, None);
        } else {
            self.glide = Some((self.pos, now, (0.23 + 0.09 * far.sqrt()).min(0.56)));
        }
    }

    /// All are to be read again.
    pub(super) fn forget_covers(&mut self) {
        self.sources.clear();
    }

    /// Where the glide is now. True if there is one.
    fn step(&mut self, now: Instant) -> bool {
        let Some((from, since, long)) = self.glide else { return false };
        let (t, to) = (now.saturating_duration_since(since).as_secs_f32() / long, self.target as f32);
        if t >= 1.0 {
            (self.pos, self.glide) = (to, None);
            return true;
        }
        let back = t - 1.0;
        // To the next one it swings a little; far away it only gets slower and slower.
        let k = if (to - from).abs() <= 1.25 { 1.0 + 1.9 * back.powi(3) + 0.9 * back * back } else { 1.0 + back.powi(5) };
        self.pos = from + (to - from) * k;
        true
    }
}

impl Ui {
    pub fn has_flow(&self) -> bool {
        self.flow.as_ref().is_some_and(|f| !f.closing)
    }

    /// Something lies over the page.
    pub(super) fn hides_page(&self) -> bool {
        self.has_stage() || self.has_flow()
    }

    fn flow_items(&self, on: Option<usize>, mode: u8) -> Vec<Item> {
        let tracks = &on.map_or(&self.here, |i| &self.ipods[i].1).tracks;
        let line = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("   ·   ");
        if mode == 0 {
            let mut songs = tracks.clone();
            songs.sort_by_cached_key(|t| (fold(&t.title), fold(&t.artist)));
            return songs.into_iter().map(|t| Item { key: t.path.to_string_lossy().into(), title: t.title.clone(), second: line(&[&t.artist, &t.album]), picture: thumbs::key(&t), song: t }).collect();
        }
        let item = |g: Group| g.art.map(|song| Item { key: g.key, title: g.name, second: line(&[&g.second, &count(g.songs, "song")]), picture: thumbs::key(&song), song });
        groups(tracks, mode == 1).into_iter().filter_map(item).collect()
    }

    /// Which item a song is in.
    fn flow_key_of(mode: u8, t: &Track) -> String {
        match mode {
            0 => t.path.to_string_lossy().into(),
            1 if t.album.is_empty() => String::new(),
            1 => album_key(t),
            _ => fold(&t.album_artist),
        }
    }

    /// The song that plays, if it is on the same side.
    fn flow_playing(&self, flow: &Flow) -> Option<usize> {
        let t = self.now.track.as_ref()?;
        if self.home_of(t).map(|i| &self.ipods[i].0.root) != flow.root.as_ref() {
            return None;
        }
        let key = Ui::flow_key_of(self.flow_mode, t);
        flow.items.iter().position(|i| i.key == key)
    }

    pub(super) fn open_flow(&mut self) {
        self.flyout = None;
        if self.has_flow() {
            // The lyrics may lie over it.
            return if self.has_stage() { self.close_stage() } else { self.close_flow() };
        }
        let items = self.flow_items(self.on, self.flow_mode);
        if items.is_empty() {
            return self.say(t("There is no music here yet").into());
        }
        self.close_stage();
        self.typing = false;
        let root = self.on.map(|i| self.ipods[i].0.root.clone());
        let mut flow = Flow { root, items, pos: 0.0, target: 0, glide: None, grab: None, wheel: (0.0, None), word: (String::new(), None), chose: false, sources: HashMap::new(), size: (0, None), back: Default::default(), all: vec![], closing: false, unfinished: false };
        // The song that plays, or what is open under it.
        let open = match (&self.view, self.flow_mode) {
            (View::Album(key), 1) | (View::Artist(key), 2) => Some(key.clone()),
            (_, mode) => self.selected.and_then(|i| if let Rows::Songs(songs) = &self.rows { songs.get(i) } else { None }).map(|t| Ui::flow_key_of(mode, t)),
        };
        flow.target = self.flow_playing(&flow).or_else(|| flow.items.iter().position(|i| Some(&i.key) == open.as_ref())).unwrap_or(0);
        flow.pos = flow.target as f32;
        self.flow = Some(flow);
    }

    /// For a picture: with this one in the middle.
    pub fn show_flow(&mut self, i: usize) {
        if !self.has_flow() {
            self.open_flow();
        }
        if let Some(flow) = &mut self.flow {
            flow.go(i as isize, self.motion.now(), true);
        }
    }

    pub(super) fn close_flow(&mut self) {
        if self.motion.calm {
            self.flow = None;
        } else if let Some(flow) = &mut self.flow {
            (flow.closing, flow.grab) = (true, None);
        }
        if self.held == Hit::Flow {
            self.held = Hit::None;
        }
    }

    /// Other songs, or another mode: the same one stays in the middle, or the one that has its song.
    pub(super) fn renew_flow(&mut self, mode: u8) {
        let Some(mut flow) = self.flow.take() else { return };
        let on = match &flow.root {
            Some(root) => match self.ipods.iter().position(|(i, _)| i.root == *root) {
                None => return,
                on => on,
            },
            None => None,
        };
        let (is_same, place) = (mode == self.flow_mode, flow.middle());
        let (at, goal) = (flow.items.get(place).map(|i| i.song.clone()), flow.items.get(flow.target).map(|i| i.key.clone()));
        flow.items = self.flow_items(on, mode);
        self.flow_mode = mode;
        if flow.items.is_empty() {
            return;
        }
        // Those that had no cover may have one now; while songs are still being read, that would be asked again and again.
        if self.scanning.is_none() {
            flow.sources.values_mut().filter(|s| s.letters > 0).for_each(|s| s.size = 0);
        }
        // More songs came: what moves goes on, and what is held stays in the hand.
        if is_same && let Some(i) = flow.items.iter().position(|i| Some(&i.key) == goal.as_ref()) {
            let by = i as f32 - flow.target as f32;
            (flow.target, flow.pos) = (i, flow.pos + by);
            flow.glide.iter_mut().for_each(|g| g.0 += by);
            if let Some(grab) = &mut flow.grab {
                grab.holds += by;
                grab.trail.iter_mut().for_each(|t| t.1 += by);
            }
            self.flow = Some(flow);
            return;
        }
        // The same picture may stand for an artist now, with other letters.
        flow.sources.retain(|_, s| s.letters == 0 && !s.bare);
        let key = at.map(|t| Ui::flow_key_of(mode, &t));
        flow.target = flow.items.iter().position(|i| Some(&i.key) == key.as_ref()).unwrap_or(place.min(flow.items.len() - 1));
        (flow.pos, flow.glide, flow.grab) = (flow.target as f32, None, None);
        self.flow = Some(flow);
    }

    fn flow_spots(&self) -> Spots {
        let s = |v: f32| (v * self.scale).round();
        let all = self.places().card;
        let high = (0.46 * all.h).min(0.34 * all.w).clamp(s(130.0), s(420.0)).floor();
        let (middle, turned) = (high * (1.0 + Spots::BIGGER), high * 70f32.to_radians().cos());
        let (first, step) = (middle / 2.0 + turned / 2.0 - 0.04 * high, 0.52 * turned);
        let y = (all.y + 0.42 * all.h).round();
        let mut x = all.x + ((all.w - s(3.0 * 82.0)) / 2.0).round();
        let modes = [0; 3].map(|_| {
            x += s(82.0);
            Rect::new(x - s(82.0), all.y + s(14.0), s(82.0), s(30.0))
        });
        Spots {
            all, x: all.x + (all.w / 2.0).round(), y, high, first, step,
            many: (((all.w / 2.0 - first) / step).ceil().max(0.0) as usize + 2).min(24),
            modes,
            playing: Rect::new(all.x + s(16.0), all.y + s(14.0), s(126.0), s(30.0)),
            close: Rect::new(all.right() - s(44.0), all.y + s(14.0), s(30.0), s(30.0)),
            // Above the line about a copying, if there is one.
            title: Rect::new(all.x + s(24.0), (y + middle * 0.92 + s(10.0)).min(all.bottom() - s(if self.copying.is_some() { 112.0 } else { 60.0 })).floor(), all.w - s(48.0), s(26.0)),
        }
    }

    pub(super) fn flow_hit(&self, p: (f32, f32)) -> Hit {
        let (Some(flow), at) = (&self.flow, self.flow_spots()) else { return Hit::None };
        match () {
            () if at.close.has(p) => Hit::FlowClose,
            () if let Some(i) = at.modes.iter().position(|r| r.has(p)) => Hit::FlowMode(i as u8),
            () if at.playing.has(p) && self.flow_playing(flow).is_some() => Hit::FlowPlaying,
            () => Hit::Flow,
        }
    }

    /// The cover that is seen at a place.
    fn flow_cover_at(&self, p: (f32, f32)) -> Option<usize> {
        let (flow, at) = (self.flow.as_ref()?, self.flow_spots());
        let mut all: Vec<usize> = Ui::flow_range(flow, &at).collect();
        all.sort_by(|a, b| (*a as f32 - flow.pos).abs().total_cmp(&(*b as f32 - flow.pos).abs()));
        all.into_iter().find(|i| at.pose(*i as f32 - flow.pos).has(p))
    }

    fn flow_range(flow: &Flow, at: &Spots) -> std::ops::Range<usize> {
        (flow.pos.floor().max(0.0) as usize).saturating_sub(at.many)..(flow.pos.ceil().max(0.0) as usize + at.many + 1).min(flow.items.len())
    }

    pub(super) fn click_flow(&mut self, hit: Hit, p: (f32, f32), double: bool, acts: &mut Vec<Act>) {
        let playing = self.flow.as_ref().and_then(|f| self.flow_playing(f));
        let (now, calm) = (self.motion.now(), self.motion.calm);
        let Some(flow) = &mut self.flow else { return };
        match hit {
            Hit::FlowClose => self.close_flow(),
            Hit::FlowMode(mode) if mode != self.flow_mode => {
                self.renew_flow(mode);
                self.motion.again(Thing::Flow, 300);
                acts.push(Act::Look);
            }
            Hit::FlowPlaying => {
                if let Some(i) = playing {
                    flow.go(i as isize, now, calm);
                }
            }
            Hit::Flow => {
                flow.grab = Some(Grab { from: p, double, holds: 0.0, moved: false, trail: vec![] });
                self.held = Hit::Flow;
            }
            _ => {}
        }
    }

    pub(super) fn drag_flow(&mut self, p: (f32, f32)) {
        let (at, now, slack) = (self.flow_spots(), self.motion.now(), 4.0 * self.scale);
        let Some(flow) = &mut self.flow else { return };
        let Some(grab) = &mut flow.grab else { return };
        if !grab.moved {
            if (p.0 - grab.from.0).hypot(p.1 - grab.from.1) < slack {
                return;
            }
            // From where it is now, whatever has moved since.
            (grab.moved, grab.holds, flow.glide) = (true, flow.pos + at.away(grab.from.0), None);
        }
        flow.pos = (grab.holds - at.away(p.0)).clamp(0.0, (flow.items.len() - 1) as f32);
        flow.target = flow.pos.round() as usize;
        grab.trail.push((now, flow.pos));
        if grab.trail.len() > 6 {
            grab.trail.remove(0);
        }
    }

    pub(super) fn drop_flow(&mut self, p: (f32, f32), acts: &mut Vec<Act>) {
        let (now, calm) = (self.motion.now(), self.motion.calm);
        let under = self.flow_cover_at(p);
        let Some(flow) = &mut self.flow else { return };
        let Some(grab) = flow.grab.take() else { return };
        if grab.moved {
            // Let go while it moves, it goes on a little.
            let ago = |t: Instant| now.saturating_duration_since(t).as_secs_f32();
            let recent: Vec<_> = grab.trail.iter().filter(|(t, _)| ago(*t) <= 0.13).collect();
            let speed = match (recent.first(), recent.last()) {
                (Some(a), Some(b)) if ago(b.0) < 0.09 && ago(a.0) - ago(b.0) > 0.008 => (b.1 - a.1) / (ago(a.0) - ago(b.0)),
                _ => 0.0,
            };
            let to = flow.pos + (0.2 * speed).clamp(-6.0, 6.0);
            return flow.go(to.round() as isize, now, calm);
        }
        // The first click of the two has moved the covers: the one that it chose is meant, not the one that is here now.
        if grab.double {
            if std::mem::take(&mut flow.chose) {
                self.play_flow(acts);
            }
            return;
        }
        flow.chose = under.is_some_and(|i| i != flow.target);
        match under {
            Some(i) if i == flow.target && (flow.pos - i as f32).abs() < 0.3 => self.play_flow(acts),
            Some(i) => flow.go(i as isize, now, calm),
            None => {}
        }
    }

    /// The songs that a cover stands for.
    fn songs_of_cover(&self, i: usize) -> Vec<Arc<Track>> {
        let Some(flow) = &self.flow else { return vec![] };
        let Some(item) = flow.items.get(i) else { return vec![] };
        let on = flow.root.as_ref().and_then(|root| self.ipods.iter().position(|(i, _)| i.root == *root));
        match self.flow_mode {
            0 => vec![item.song.clone()],
            1 => self.songs_on(on, &View::Album(item.key.clone())),
            _ => self.songs_on(on, &View::Artist(item.key.clone())),
        }
    }

    /// Those of the cover at a place.
    pub(super) fn songs_at_cover(&self, p: (f32, f32)) -> Vec<Arc<Track>> {
        self.flow_cover_at(p).map_or(vec![], |i| self.songs_of_cover(i))
    }

    fn play_flow(&mut self, acts: &mut Vec<Act>) {
        let Some(flow) = &self.flow else { return };
        let Some(item) = flow.items.get(flow.target) else { return };
        // The list goes on after a song.
        let (songs, i) = if self.flow_mode == 0 { (flow.items.iter().map(|i| i.song.clone()).collect(), flow.target) } else { (self.songs_of_cover(flow.target), 0) };
        let first = songs.get(i).is_some_and(|t| t.gone);
        let there: Vec<_> = songs.iter().filter(|t| !t.gone).cloned().collect();
        if there.is_empty() || self.flow_mode == 0 && first {
            return self.say(say!("“{}” is in the iPod's list, but its file is missing", item.title));
        }
        let before = songs[..i].iter().filter(|t| !t.gone).count();
        acts.push(Act::Play(there, before));
    }

    /// Up is positive, as with the wheel; a touchpad sends parts of a step.
    pub(super) fn wheel_flow(&mut self, steps: f32) {
        let (now, calm) = (self.motion.now(), self.motion.calm);
        let Some(flow) = &mut self.flow else { return };
        if flow.grab.is_some() {
            return;
        }
        let goes_on = flow.wheel.1.is_some_and(|t| now.saturating_duration_since(t) < PAUSE);
        let all = if goes_on { flow.wheel.0 - steps } else { -steps };
        flow.wheel = (all.fract(), Some(now));
        if all.trunc() != 0.0 {
            flow.go(flow.target as isize + all.trunc() as isize, now, calm);
        }
    }

    pub(super) fn flow_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        let (now, calm, page) = (self.motion.now(), self.motion.calm, self.flow_spots().many as isize);
        let Some(flow) = &mut self.flow else { return };
        let at = flow.target as isize;
        match key {
            Key::Left => flow.go(at - 1, now, calm),
            Key::Right => flow.go(at + 1, now, calm),
            Key::PageUp => flow.go(at - page, now, calm),
            Key::PageDown => flow.go(at + page, now, calm),
            Key::Home => flow.go(0, now, calm),
            Key::End => flow.go(isize::MAX, now, calm),
            Key::Enter => self.play_flow(acts),
            // It belongs to a name of several words.
            Key::Space if !flow.word.0.is_empty() && flow.word.1.is_some_and(|t| now.saturating_duration_since(t) < WORD) => self.type_flow(" "),
            Key::Space if self.now.track.is_none() => self.play_flow(acts),
            Key::Space => self.play_or_pause(acts),
            Key::Escape | Key::Backspace => self.close_flow(),
            Key::Find => {
                self.close_flow();
                self.typing = true;
            }
            Key::Menu => {
                let at = self.flow_spots();
                self.menu_of_songs((at.x, at.y), self.songs_of_cover(self.flow.as_ref().map_or(0, |f| f.target)));
            }
            _ => {}
        }
    }

    /// To what begins with these letters. One letter again and again: to the next one that does.
    pub(super) fn type_flow(&mut self, text: &str) {
        let (now, calm) = (self.motion.now(), self.motion.calm);
        let Some(flow) = &mut self.flow else { return };
        let text = fold(text);
        if text.trim().is_empty() && flow.word.0.is_empty() {
            return;
        }
        let goes_on = flow.word.1.is_some_and(|t| now.saturating_duration_since(t) < WORD);
        let word = if goes_on && flow.word.0 != text { format!("{}{text}", flow.word.0) } else { text };
        let n = flow.items.len();
        let from = flow.target + if word.chars().count() == 1 { 1 } else { 0 };
        let begins = |title: &str| {
            let title = fold(title);
            title.trim_start().starts_with(&word) || title.trim_start().strip_prefix("the ").is_some_and(|t| t.starts_with(&word))
        };
        if let Some(i) = (0..n).map(|i| (from + i) % n).find(|i| begins(&flow.items[*i].title)) {
            flow.go(i as isize, now, calm);
        }
        flow.word = (word, Some(now));
    }

    /// A cover was read, or there is none.
    pub(super) fn set_flow_cover(&mut self, key: &str, size: u32, picture: Option<Pixmap>) {
        let (now, ground, calm) = (self.motion.now(), self.look.panel, self.motion.calm);
        let Some(source) = self.flow.as_mut().and_then(|f| f.sources.get_mut(key)) else { return };
        let was_ours = source.size > 0;
        source.size = size;
        // Letters are painted anew in another size.
        source.bare |= picture.is_none() && if source.letters > 0 { source.letters != size } else { !was_ours };
        if let Some(picture) = picture {
            (source.bare, source.letters) = (false, 0);
            let before = std::mem::replace(&mut source.cover, Cover::new(&picture, ground));
            if !calm && !was_ours {
                (source.before, source.came) = (Some(before), Some(now));
            }
        }
    }

    pub(super) fn flow_cover_came(&mut self, album: &str) {
        let sources = self.flow.iter_mut().flat_map(|f| f.sources.iter_mut());
        sources.filter(|(name, s)| s.letters > 0 && name.ends_with(album)).for_each(|(_, s)| s.size = 0);
    }

    /// As with all that moves: whether it has to be painted, and when to look again.
    pub(super) fn step_flow(&mut self) -> (bool, Option<Duration>) {
        let now = self.motion.clock;
        let Some(flow) = &mut self.flow else { return (false, None) };
        let mut dirty = flow.step(now) || flow.unfinished;
        for source in flow.sources.values_mut() {
            if let Some(came) = source.came {
                dirty = true;
                if now.saturating_duration_since(came) >= COMES {
                    (source.came, source.before) = (None, None);
                }
            }
        }
        let mut again = dirty.then_some(motion::FRAME);
        if let Some(since) = flow.size.1 {
            let left = RESTS.saturating_sub(now.saturating_duration_since(since));
            if left.is_zero() {
                (flow.size.1, dirty) = (None, true);
            } else {
                again = Some(again.map_or(left, |a| a.min(left)));
            }
        }
        (dirty, again)
    }

    /// The name that gives a cover its color and its letters.
    fn flow_name<'a>(&self, item: &'a Item) -> (&'a str, String) {
        if self.flow_mode == 2 { (&item.title, item.key.clone()) } else { (&item.song.album, album_key(&item.song)) }
    }

    /// What stands for a cover that isn't there yet: the small one of the lists, or only its color.
    fn flow_stand_in(&self, item: &Item) -> Option<Cover> {
        self.shown_cover(&item.song, |p| Cover::new(p, self.look.panel)).or_else(|| {
            if self.look.style != Style::Modern {
                return self.plate(64).map(|p| Cover::new(&p, self.look.panel));
            }
            let (from, to) = grid::colors(self.look.accent, grid::color_of(&self.flow_name(item).1));
            Some(Cover::new(&tile(32, Shape::Round, 0.0, from, to, 0.0)?, self.look.panel))
        })
    }

    /// The first letters, where there is no cover.
    fn flow_letters(&self, c: &mut Canvas, item: &Item, size: u32) -> Option<Cover> {
        let (name, key) = self.flow_name(item);
        let (from, to) = grid::colors(self.look.accent, grid::color_of(&key));
        let mut picture = if self.look.style != Style::Modern { self.plate(size)? } else { tile(size, Shape::Round, 0.0, from, to, 0.0)? };
        if let Some(mut on) = Canvas::new(picture.data_mut(), size, size, c.text) {
            self.paint_letters(&mut on, name, Rect::new(0.0, 0.0, size as f32, size as f32), size as f32);
        }
        Some(Cover::new(&picture, self.look.panel))
    }

    pub(super) fn paint_flow(&mut self, c: &mut Canvas) {
        let Some(mut flow) = self.flow.take() else { return };
        let (at, k) = (self.flow_spots(), self.motion.at(Thing::Flow, 1.0));
        let range = Ui::flow_range(&flow, &at);
        // The nearest first: so they are asked for, too.
        let mut near: Vec<usize> = (range.start.saturating_sub(4)..(range.end + 4).min(flow.items.len())).collect();
        near.sort_by_key(|i| i.abs_diff(flow.target));
        let most = at.most().min(512);
        if flow.size.0 != most {
            flow.size = (most, (flow.size.0 != 0 && !self.motion.calm).then_some(self.motion.now()));
        }
        for i in &near {
            let item = &flow.items[*i];
            if !flow.sources.contains_key(&item.picture) && let Some(cover) = self.flow_stand_in(item) {
                flow.sources.insert(item.picture.clone(), Source { cover, size: 0, bare: false, letters: 0, came: None, before: None });
            }
            let has = flow.sources.get(&item.picture).map_or(0, |s| s.size);
            if has == 0 || has != most && flow.size.1.is_none() {
                self.thumbs.borrow_mut().wish(Wish { key: (format!("{OURS}{}", item.picture), most), shape: Shape::Round, radius: 0.0, of: Shown::Song(item.song.clone()), others: vec![] });
            }
        }
        // The letters of two at once, if they can come one after the other.
        let mut left = if self.motion.calm { usize::MAX } else { 2 };
        flow.unfinished = false;
        for i in &near {
            let item = &flow.items[*i];
            let Some(source) = flow.sources.get_mut(&item.picture).filter(|s| s.bare) else { continue };
            if left == 0 {
                flow.unfinished = true;
                break;
            }
            left -= 1;
            (source.bare, source.letters) = (false, most);
            if let Some(cover) = self.flow_letters(c, item, most) {
                let before = std::mem::replace(&mut source.cover, cover);
                if !self.motion.calm {
                    (source.before, source.came) = (Some(before), Some(self.motion.now()));
                }
            }
        }
        if flow.sources.len() > near.len() + 12 {
            let kept: HashSet<&str> = near.iter().map(|i| flow.items[*i].picture.as_str()).collect();
            flow.sources.retain(|key, _| kept.contains(key.as_str()));
        }
        let size = (at.all.w as usize, at.all.h as usize);
        if flow.back.1 != size {
            flow.back = (self.flow_back(size), size);
        }
        flow.all.resize(flow.back.0.len(), [255; 4]);
        c.veiled(at.all, k, 0.0, |c| {
            self.paint_covers(&mut flow, &at, range, 0.84 + 0.16 * k);
            c.put_columns(&flow.all, at.all);
            self.paint_on_flow(c, &flow, &at);
            c.corners(at.all, 10.0 * self.scale, self.look.ground(self.scale));
        });
        self.flow = Some(flow);
    }

    pub(super) fn flow_close(&self) -> Rect {
        self.flow_spots().close
    }

    fn flow_floor(&self) -> Color {
        mix(self.look.card, rgb(0, 0, 0), 0.22)
    }

    /// Dark, with a soft light behind the covers.
    fn flow_back(&self, (wide, high): (usize, usize)) -> Vec<[u8; 4]> {
        if self.look.is_classic() {
            return vec![[0, 0, 0, 255]; wide * high];
        }
        let parts = |c: Color| [c.2, c.1, c.0].map(f32::from);
        let (top, floor, light, shadow) = (parts(mix(self.look.card, WHITE, 0.04)), parts(self.flow_floor()), parts(mix(self.look.card, WHITE, 0.10)), parts(self.flow_shadow()));
        let mut out = Vec::with_capacity(wide * high);
        for x in 0..wide {
            let (dark, across) = (dark_at(wide as f32, x as f32 + 0.5), ((x as f32 + 0.5) / wide as f32 - 0.5) / 0.44);
            out.extend((0..high).map(|y| {
                let down = (y as f32 + 0.5) / high as f32;
                // An ellipse, brightest a little above the middle.
                let far = (down - 0.40) / if down < 0.40 { 0.65 } else { 0.42 };
                let lit = (1.0 - (across * across + far * far).sqrt()).max(0.0);
                // So soft a change shows steps, unless neighbors are rounded differently.
                let rounding = [[0.1, 0.6], [0.85, 0.35]][y % 2][x % 2];
                let [b, g, r] = std::array::from_fn(|i| {
                    let back = top[i] + (floor[i] - top[i]) * down;
                    let c = back + (light[i] - back) * lit;
                    (c + (shadow[i] - c) * dark + rounding) as u8
                });
                [b, g, r, 255]
            }));
        }
        out
    }

    fn flow_shadow(&self) -> Color {
        mix(self.look.card, rgb(0, 0, 0), if self.look.is_classic() { 1.0 } else { 0.6 })
    }

    fn paint_covers(&self, flow: &mut Flow, at: &Spots, range: std::ops::Range<usize>, grown: f32) {
        let mut all: Vec<usize> = range.collect();
        // The farthest first: the others lie over it.
        all.sort_by(|a, b| (*b as f32 - flow.pos).abs().total_cmp(&(*a as f32 - flow.pos).abs()));
        let (clock, wide, high) = (self.motion.clock, at.all.w, flow.back.1.1);
        let covers: Vec<_> = all.into_iter().filter_map(|i| {
            let (source, away) = (flow.sources.get(&flow.items[i].picture)?, i as f32 - flow.pos);
            let pose = at.pose(away);
            // While it opens they come nearer.
            let pose = Pose { x: at.x + (pose.x - at.x) * grown - at.all.x, middle: pose.middle - at.all.y, high: pose.high * grown, ..pose };
            // The next one hides all but this much of it, and shows a little more at its round corners.
            let seen = at.step * grown + 0.24 * pose.wide() + 2.0;
            let seen = match away {
                a if a > 1.5 => (pose.x + pose.wide() - seen, f32::MAX),
                a if a < -1.5 => (f32::MIN, pose.x + seen),
                _ => (f32::MIN, f32::MAX),
            };
            let shows = source.came.map_or(1.0, |came| soft((clock.saturating_duration_since(came).as_secs_f32() / COMES.as_secs_f32()).min(1.0)));
            Some((source.before.as_ref().filter(|_| shows < 1.0), &source.cover, pose, seen, shows))
        }).collect();
        let (floor, shadow) = (self.flow_floor(), self.flow_shadow());
        // Most of the work is in the middle: so everyone gets parts from everywhere.
        let part = (wide as usize).div_ceil(4 * hands()).max(1);
        let mut shares: Vec<Vec<_>> = (0..hands()).map(|_| vec![]).collect();
        for (n, parts) in flow.all.chunks_mut(part * high).zip(flow.back.0.chunks(part * high)).enumerate() {
            shares[n % hands()].push((n * part, parts));
        }
        let is_coarse = self.look.shape() == Shape::Coarse;
        let (covers, round, mirror) = (&covers, self.look.style == Style::Modern, !self.look.is_classic());
        std::thread::scope(|scope| {
            for share in shares {
                scope.spawn(move || {
                    let mut column = vec![];
                    for (left, (pixels, back)) in share {
                        pixels.copy_from_slice(back);
                        let mut on = Ground { pixels, high, left: left as i32, floor, mirror, round, shadow, dark: &|x| dark_at(wide, x) };
                        for (before, cover, pose, seen, shows) in covers {
                            if let Some(before) = before {
                                turned::paint(&mut on, before, pose, *seen, 1.0, &mut column);
                            }
                            turned::paint(&mut on, cover, pose, *seen, *shows, &mut column);
                        }
                        if is_coarse {
                            crate::draw::coarsen_columns(on.pixels, high, left);
                        }
                    }
                });
            }
        });
    }

    fn paint_on_flow(&self, c: &mut Canvas, flow: &Flow, at: &Spots) {
        let s = self.scale;
        let i = flow.middle();
        if let Some(item) = flow.items.get(i) {
            // Between two it is gone, and comes again as the other one.
            let k = (1.0 - 2.0 * (flow.pos - i as f32).abs()).clamp(0.0, 1.0);
            c.text(self.font(19.0, Weight::Semibold), &item.title, at.title, WHITE.alpha(k), Align::Centre);
            c.text(self.font(14.0, Weight::Regular), &item.second, Rect::new(at.title.x, at.title.bottom(), at.title.w, 22.0 * s), if self.look.is_classic() { self.look.card } else { self.look.subtle }.alpha(k), Align::Centre);
        }
        if self.look.is_classic() {
            self.sunken(c, at.all);
            self.choice(c, &at.modes, &MODES.map(t), Some(self.flow_mode as usize), Hit::FlowMode);
            if self.flow_playing(flow).is_some() {
                self.button(c, at.playing.inset(0.0, 3.0 * s), None, t("Now playing"), Hit::FlowPlaying, false, false);
            }
            return self.old_tool(c, at.close.inset(3.0 * s, 3.0 * s), Icon::Close, 12.0, Hit::FlowClose, false, false);
        }
        let font = self.font(13.0, Weight::Semibold);
        let row = Rect::new(at.modes[0].x, at.modes[0].y, at.modes[2].right() - at.modes[0].x, at.modes[0].h);
        c.round(row, row.h / 2.0, WHITE.alpha(0.12));
        for (i, (r, name)) in at.modes.into_iter().zip(MODES).enumerate() {
            let (is, warm) = (i as u8 == self.flow_mode, self.warm(Hit::FlowMode(i as u8)));
            if is || warm > 0.0 {
                c.round(r.inset(3.0 * s, 3.0 * s), r.h / 2.0 - 3.0 * s, if is { self.look.accent.alpha(0.92) } else { WHITE.alpha(0.14 * warm) });
            }
            c.text(font, t(name), r, if is { self.look.on_accent } else { WHITE.alpha(0.8) }, Align::Centre);
        }
        if self.flow_playing(flow).is_some() {
            let r = at.playing;
            c.round(r, r.h / 2.0, WHITE.alpha(0.13 + 0.1 * self.warm(Hit::FlowPlaying)));
            for (i, high) in [8.0, 13.0, 6.0].into_iter().enumerate() {
                c.round(Rect::new(r.x + (15.0 + 4.5 * i as f32) * s, r.y + r.h / 2.0 + (6.0 - high) * s, 2.6 * s, high * s), s, self.look.bright);
            }
            c.text(font, t("Now playing"), Rect::new(r.x + 36.0 * s, r.y, r.w - 42.0 * s, r.h), WHITE, Align::Left);
        }
        c.circle(at.close.x + at.close.w / 2.0, at.close.y + at.close.h / 2.0, at.close.w / 2.0, WHITE.alpha(0.13 + 0.12 * self.warm(Hit::FlowClose)));
        c.icon(Icon::Close, at.close, 13.0 * s, WHITE.alpha(0.9));
    }

    /// Other colors: what was made of the old ones goes.
    pub(super) fn recolor_flow(&mut self) {
        if let Some(flow) = &mut self.flow {
            flow.back = Default::default();
            flow.sources.retain(|_, s| s.size > 0 && s.letters == 0);
        }
    }
}

#[cfg(test)]
mod tests;
