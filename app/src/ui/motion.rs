//! What moves by itself. Nothing has to ask for it: before each painting, what is there to be seen is compared with what
//! was there the last time, and where it differs, the new comes by way of a short movement.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Thing {
    /// It lights up under the mouse, and gives way under a click.
    Hover(Hit),
    Press(Hit),
    /// Light that goes over a button, and its flash.
    Band(Hit),
    Flash(Hit),
    /// The knob of a switch.
    Switch(Hit),
    /// The mark of what is chosen in the rail, or of the iPod's tab: where it is.
    Rail,
    Tab,
    /// In the look "Cyber": the sign in the rail, the line over the page, the captions, and the window's first moment.
    Slot,
    Scan,
    Tags,
    Start,
    /// On the strip: the triangle and the two bars, the picture, the title.
    Plays,
    Cover,
    Title,
    /// Another page: its name, its list, and how full the iPod is.
    Head,
    Page,
    /// The cover of a card that was opened.
    Fly,
    /// The bars that show how much was heard.
    Grow,
    Gauge,
    /// Something that opens.
    Flyout,
    Side,
    Menu,
    Dialog,
    Message,
    /// The bar for several songs.
    Bar,
    /// Files over the window.
    Files,
    Tip,
    Stage,
    Flow,
    /// The settings: what is chosen at the left, and the page.
    Sheet,
    Body,
}

/// How a movement goes, from 0 to 1.
pub(super) type Way = fn(f32) -> f32;

pub(super) fn soft(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

pub(super) fn softer(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(5)
}

/// A little too far, and back.
pub(super) fn springy(t: f32) -> f32 {
    1.0 + 2.70158 * (t - 1.0).powi(3) + 1.70158 * (t - 1.0).powi(2)
}

pub(super) fn slow_at_both_ends(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t.powi(3) } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 }
}

struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    long: Duration,
    way: Way,
}

impl Glide {
    fn at(&self, now: Instant) -> f32 {
        let part = now.saturating_duration_since(self.start).as_secs_f32() / self.long.as_secs_f32();
        self.from + (self.to - self.from) * (self.way)(part.min(1.0))
    }
}

/// What was there to be seen the last time.
#[derive(Clone, PartialEq)]
struct Seen {
    hover: Hit,
    pressed: Hit,
    playing: bool,
    track: Option<Arc<Track>>,
    covers: u64,
    on: Option<PathBuf>,
    view: View,
    tab: Option<usize>,
    chosen: Hit,
    flyout: Option<Flyout>,
    side: bool,
    menu: bool,
    asking: bool,
    message: Option<Instant>,
    bar: bool,
    files: bool,
    tip: bool,
    stage: bool,
    flow: bool,
    /// The page of the settings.
    prefs: Option<u8>,
    switches: [(Hit, bool); 13],
}

pub(super) struct Motion {
    /// The time that all is painted at.
    pub clock: Instant,
    /// Nothing moves: in pictures, in most tests, and if Windows is told so.
    pub calm: bool,
    all: HashMap<Thing, Glide>,
    seen: Option<Seen>,
}

impl Motion {
    pub fn new() -> Motion {
        Motion { clock: Instant::now(), calm: true, all: HashMap::new(), seen: None }
    }

    fn go(&mut self, thing: Thing, from: f32, to: f32, ms: u64, way: Way) {
        // From where it is, if it moves already.
        let from = self.all.get(&thing).map_or(from, |g| g.at(self.clock));
        self.all.insert(thing, Glide { from, to, start: self.clock, long: Duration::from_millis(ms), way });
    }

    /// From 0 to 1, from the beginning.
    fn begin(&mut self, thing: Thing, ms: u64, way: Way) {
        self.all.insert(thing, Glide { from: 0.0, to: 1.0, start: self.clock, long: Duration::from_millis(ms), way });
    }

    /// The time of something that happens between two frames: while all rests, the clock stands still.
    pub fn now(&self) -> Instant {
        self.clock.max(Instant::now())
    }

    /// The same again, for something new in its place.
    pub fn again(&mut self, thing: Thing, ms: u64) {
        if !self.calm {
            self.begin(thing, ms, soft);
        }
    }

    /// Where it is now, or where it rests.
    pub fn at(&self, thing: Thing, rests: f32) -> f32 {
        self.all.get(&thing).map_or(rests, |g| g.at(self.clock))
    }

    /// Nothing that was there before counts any more.
    pub fn rest(&mut self) {
        self.all.clear();
        self.seen = None;
    }

    pub fn moves(&self, thing: Thing) -> bool {
        self.all.contains_key(&thing)
    }

    /// What has to be painted again now, and whether there is more to come.
    fn step(&mut self) -> (Dirty, bool) {
        let dirty = self.all.keys().map(|t| if is_on_strip(*t) { Dirty::Strip } else { Dirty::All }).fold(Dirty::No, |a, b| if a > b { a } else { b });
        let now = self.clock;
        self.all.retain(|_, g| now < g.start + g.long);
        (dirty, !self.all.is_empty())
    }
}

fn is_on_strip(thing: Thing) -> bool {
    match thing {
        Thing::Hover(hit) | Thing::Press(hit) | Thing::Band(hit) | Thing::Flash(hit) => Ui::is_on_strip(hit),
        Thing::Plays | Thing::Title => true,
        _ => false,
    }
}

/// The page before, on its way out.
pub(super) struct Page {
    pub on: Option<usize>,
    pub view: View,
    pub rows: Rows,
    pub selected: Option<usize>,
    pub several: BTreeSet<usize>,
    pub scroll: f32,
    /// To the right: that is the way back.
    pub back: bool,
    pub picture: Option<(Pixmap, f32)>,
}

/// So long the mouse stays on a button before it is told what it is for.
const TIP: Duration = Duration::from_millis(550);
/// So long a message can be read, and so long it takes to go.
const READ: Duration = Duration::from_secs(6);
const GOES: Duration = Duration::from_millis(200);
pub(super) const FRAME: Duration = Duration::from_millis(8);

impl Ui {
    /// Let things move, or not.
    pub fn set_motion(&mut self, motion: bool) {
        self.moves = motion;
        self.motion.calm = !motion || self.look.is_classic();
    }

    pub fn has_motion(&self) -> bool {
        !self.motion.calm
    }

    /// It is `now`: move what moves. What has to be painted for that, and when to look again, if there is something.
    pub fn step(&mut self, now: Instant) -> (Dirty, Option<Duration>) {
        let passed = now.saturating_duration_since(self.motion.clock);
        let was_tipped = self.is_tipped();
        self.motion.clock = now;
        let mut again = vec![];
        let mut dirty = Dirty::No;
        // What makes the list wider or narrower begins first: its place is for what is painted now.
        self.notice();
        // "Today" is another day since midnight.
        if self.view == View::Home && self.made_on != crate::days::day(crate::days::now()) {
            self.refill(true);
            dirty = Dirty::All;
        }
        if self.keep_place() {
            dirty = Dirty::All;
        }
        // It has become shorter. Not at once after a click: the second half of a double click is for the same row.
        let most = self.most_scroll();
        if self.target > most {
            let left = self.rests.map_or(Duration::ZERO, |until| until.saturating_duration_since(Instant::now().max(now)));
            if left.is_zero() {
                self.target = most;
            } else {
                again.push(left);
            }
        }
        if self.scroll != self.target {
            let away = self.target - self.scroll;
            self.scroll = if away.abs() < 0.5 { self.target } else { self.scroll + away * (1.0 - (-passed.as_secs_f32().min(0.05) * 20.0).exp()) };
            dirty = Dirty::All;
            again.push(FRAME);
            // What is under the mouse now is something else.
            if self.held == Hit::None && self.menu.is_none() && matches!(self.hover, Hit::Row(_) | Hit::Spot(_) | Hit::None) && self.mouse.0 >= 0.0 {
                self.look_under(self.mouse);
            }
        }
        // Another song has other names, elsewhere on its card.
        let link = [Hit::ToArtist, Hit::ToAlbum, Hit::Time].iter().position(|h| *h == self.hover);
        if self.held == Hit::None && link.is_some_and(|i| !self.links[i].has(self.mouse)) {
            self.hover = self.hit(self.mouse);
            dirty = Dirty::All;
        }
        if self.bring_back() || self.ask_files() {
            dirty = Dirty::All;
        }
        if self.is_looking() {
            again.push(FRAME);
            dirty = Dirty::All;
        }
        if self.is_carrying() {
            again.push(FRAME);
            if self.scroll_along(passed) {
                dirty = Dirty::All;
            }
        }
        // The mouse rests on a button.
        if self.hover != self.tip.0 {
            self.tip = (self.hover, Some(now));
        }
        if let Some(since) = self.tip.1.filter(|_| self.tip_text().is_some()) {
            let left = TIP.saturating_sub(now.saturating_duration_since(since));
            if !left.is_zero() {
                again.push(left);
            }
        }
        // Without motion nothing else says that it comes.
        if self.is_tipped() != was_tipped {
            dirty = Dirty::All;
        }
        if self.thumbs.borrow_mut().is_moving(now) {
            dirty = Dirty::All;
            again.push(FRAME);
        }
        // It may have become shorter.
        if self.queue_scroll.1 > 0.0 {
            let most = self.most_queue_scroll();
            if self.queue_scroll.1 > most {
                (self.queue_scroll, dirty) = ((self.queue_scroll.0.min(most), most), Dirty::All);
            }
        }
        if self.queue_scroll.0 != self.queue_scroll.1 {
            let away = self.queue_scroll.1 - self.queue_scroll.0;
            self.queue_scroll.0 = if away.abs() < 0.5 { self.queue_scroll.1 } else { self.queue_scroll.0 + away * (1.0 - (-passed.as_secs_f32().min(0.05) * 20.0).exp()) };
            dirty = Dirty::All;
            again.push(FRAME);
        }
        self.notice();
        let (moved, more) = self.motion.step();
        if moved > dirty {
            dirty = moved;
        }
        if more {
            again.push(FRAME);
        }
        if !self.motion.moves(Thing::Cover) {
            self.old_pictures = None;
        }
        if !self.motion.moves(Thing::Page) {
            self.leaving = None;
        }
        if !self.motion.moves(Thing::Fly) {
            self.flies = None;
        }
        if !self.motion.moves(Thing::Stage) && self.stage.is_some() && !self.has_stage() {
            self.stage = None;
            dirty = Dirty::All;
        }
        if !self.motion.moves(Thing::Flow) && self.flow.is_some() && !self.has_flow() {
            self.flow = None;
            dirty = Dirty::All;
        }
        let (moved, next) = self.step_flow();
        if moved {
            dirty = Dirty::All;
        }
        again.extend(next);
        let (sung, next) = self.step_stage(passed);
        if sung {
            dirty = Dirty::All;
        }
        again.extend(next);
        if let Some((_, since)) = self.message {
            let (age, goes) = (now.saturating_duration_since(since), if self.motion.calm { Duration::ZERO } else { GOES });
            if age >= READ + goes {
                self.message = None;
                dirty = Dirty::All;
            } else if age >= READ {
                dirty = Dirty::All;
                again.push(FRAME);
            } else {
                again.push(READ - age);
            }
        }
        (dirty, again.into_iter().min())
    }

    /// The button under the mouse has been under it for long enough.
    pub(super) fn is_tipped(&self) -> bool {
        self.tip.1.is_some_and(|since| self.motion.clock.saturating_duration_since(since) >= TIP) && self.hover == self.tip.0 && self.tip_text().is_some()
    }

    /// How much of a message is there.
    pub(super) fn message_shows(&self, since: Instant) -> f32 {
        let age = self.motion.clock.saturating_duration_since(since);
        let goes = 1.0 - age.saturating_sub(READ).as_secs_f32() / GOES.as_secs_f32();
        self.motion.at(Thing::Message, 1.0) * goes.clamp(0.0, 1.0)
    }

    fn look(&self) -> Seen {
        Seen {
            hover: self.hover,
            pressed: self.pressed,
            playing: self.now.playing,
            track: self.now.track.clone(),
            covers: self.covers,
            on: self.place(),
            view: self.view.clone(),
            tab: self.on.and_then(|_| self.tabs().iter().position(|t| *t == self.tab())),
            chosen: self.chosen_nav(),
            flyout: self.flyout,
            side: self.has_side(),
            menu: self.menu.is_some(),
            asking: self.is_asking(),
            message: self.message.as_ref().map(|m| m.1),
            bar: self.has_bar(),
            files: self.files_over,
            tip: self.is_tipped(),
            stage: self.has_stage(),
            flow: self.has_flow(),
            prefs: self.prefs,
            switches: self.switches(),
        }
    }

    /// See what is different, and let that move.
    fn notice(&mut self) {
        let now = self.look();
        let was = self.motion.seen.replace(now.clone());
        if was.is_none() && !self.motion.calm && self.look.is_cyber() {
            self.motion.begin(Thing::Start, 420, |t| t);
            self.motion.begin(Thing::Tags, 560, soft);
        }
        let Some(was) = was else { return };
        if self.motion.calm || was == now {
            return;
        }
        let places = self.places();
        let (cards, cyber) = (self.is_grid(), self.look.is_cyber());
        let has_marks = |hit: Hit| self.marks.borrow().contains(&hit);
        let marked = (has_marks(now.hover), has_marks(now.pressed));
        let pages = was.prefs.zip(now.prefs).filter(|(a, b)| a != b).map(|(a, b)| (self.page_spot(a).y, self.page_spot(b).y));
        let m = &mut self.motion;
        if let Some((from, to)) = pages {
            m.go(Thing::Sheet, from, to, 160, softer);
            m.begin(Thing::Body, 170, soft);
        }
        if was.hover != now.hover {
            // Rows change too often under a moving mouse.
            let lights = |hit: Hit| !matches!(hit, Hit::None | Hit::Strip | Hit::Menu(_) | Hit::MenuEdge) && (cards || !matches!(hit, Hit::Row(_)));
            if lights(was.hover) {
                m.go(Thing::Hover(was.hover), 1.0, 0.0, 110, soft);
            }
            if lights(now.hover) {
                m.go(Thing::Hover(now.hover), 0.0, 1.0, 90, softer);
                if marked.0 {
                    m.begin(Thing::Band(now.hover), 420, soft);
                }
            }
        }
        if was.pressed != now.pressed {
            if was.pressed != Hit::None {
                m.go(Thing::Press(was.pressed), 1.0, 0.0, 170, springy);
            }
            if now.pressed != Hit::None {
                m.go(Thing::Press(now.pressed), 0.0, 1.0, 80, soft);
                if marked.1 {
                    m.begin(Thing::Flash(now.pressed), 260, |t| t);
                }
            }
        }
        if was.playing != now.playing {
            let to = now.playing as u8 as f32;
            m.go(Thing::Plays, 1.0 - to, to, 160, soft);
        }
        if was.track.as_ref().map(|t| &t.path) != now.track.as_ref().map(|t| &t.path) {
            m.begin(Thing::Title, 260, softer);
        }
        if was.covers != now.covers {
            m.begin(Thing::Cover, 220, soft);
        }
        if (&was.on, &was.view) != (&now.on, &now.view) {
            m.begin(Thing::Head, 150, softer);
            if cyber {
                m.begin(Thing::Scan, 360, soft);
                m.begin(Thing::Tags, 560, soft);
            }
            if self.leaving.is_some() {
                m.begin(Thing::Page, 300, soft);
            }
            if self.flies.is_some() {
                m.begin(Thing::Fly, 320, slow_at_both_ends);
            }
            if matches!(now.view, View::Heard | View::Device) {
                m.begin(Thing::Grow, 520, |t| t);
            }
        }
        if was.on != now.on && now.on.is_some() {
            m.begin(Thing::Gauge, 720, soft);
        }
        let nav = |hit: Hit| match hit {
            Hit::Nav(i) => places.nav.get(i as usize).map(|r| r.y),
            Hit::Ipod(i) => places.ipods.get(i as usize).map(|r| r.y),
            _ => None,
        };
        if was.chosen != now.chosen && let (Some(from), Some(to)) = (nav(was.chosen), nav(now.chosen)) {
            m.go(Thing::Rail, from, to, 160, softer);
            if cyber {
                m.begin(Thing::Slot, 240, soft);
            }
        }
        if was.tab != now.tab && was.on == now.on && let (Some(from), Some(to)) = (was.tab.and_then(|i| places.tabs.get(i)), now.tab.and_then(|i| places.tabs.get(i))) {
            m.go(Thing::Tab, from.x, to.x, 200, soft);
        }
        for ((hit, was), (_, now)) in was.switches.iter().zip(&now.switches) {
            if was != now {
                let to = *now as u8 as f32;
                m.go(Thing::Switch(*hit), 1.0 - to, to, 190, springy);
            }
        }
        if was.stage != now.stage {
            let to = now.stage as u8 as f32;
            m.go(Thing::Stage, 1.0 - to, to, if now.stage { 320 } else { 180 }, soft);
        }
        if was.flow != now.flow {
            let to = now.flow as u8 as f32;
            m.go(Thing::Flow, 1.0 - to, to, if now.flow { 300 } else { 170 }, soft);
        }
        let opens = [
            (now.flyout.is_some() && was.flyout != now.flyout, Thing::Flyout, 170, soft as Way),
            (now.side && !was.side, Thing::Side, 200, soft),
            (now.menu && !was.menu, Thing::Menu, 120, soft),
            (now.asking && !was.asking, Thing::Dialog, 150, softer),
            (now.message.is_some() && was.message != now.message, Thing::Message, 170, soft),
            (now.bar && !was.bar, Thing::Bar, 160, soft),
            (now.files && !was.files, Thing::Files, 140, soft),
            (now.tip && !was.tip, Thing::Tip, 110, soft),
        ];
        opens.into_iter().filter(|o| o.0).for_each(|(_, thing, ms, way)| m.begin(thing, ms, way));
    }

    /// How much a button is lit by the mouse, from 0 to 1.
    pub(super) fn warm(&self, hit: Hit) -> f32 {
        // In the old look nothing happens before a click.
        if self.look.is_classic() {
            return 0.0;
        }
        self.motion.at(Thing::Hover(hit), (self.hover == hit) as u8 as f32)
    }

    /// How far a button is pressed.
    pub(super) fn pressed(&self, hit: Hit) -> f32 {
        self.motion.at(Thing::Press(hit), (self.pressed == hit) as u8 as f32)
    }

    /// Another page: keep the one before, to see it go.
    pub(super) fn leave(&mut self, on: Option<usize>, view: &View, back: bool) {
        if self.motion.calm || self.look.is_cyber() || (self.on, &self.view) == (on, view) {
            return;
        }
        let rows = std::mem::replace(&mut self.rows, Rows::Songs(vec![]));
        self.leaving = Some(Page { on: self.on, view: self.view.clone(), rows, selected: self.selected, several: std::mem::take(&mut self.several), scroll: self.scroll, back, picture: None });
    }

    fn change_page(&mut self, page: &mut Page) {
        std::mem::swap(&mut self.on, &mut page.on);
        std::mem::swap(&mut self.view, &mut page.view);
        std::mem::swap(&mut self.rows, &mut page.rows);
        std::mem::swap(&mut self.selected, &mut page.selected);
        std::mem::swap(&mut self.several, &mut page.several);
        std::mem::swap(&mut self.scroll, &mut page.scroll);
    }

    /// The list as it was on the page before, once.
    pub(super) fn picture_page(&mut self, c: &mut Canvas) {
        let Some(mut page) = self.leaving.take_if(|p| p.picture.is_none()) else { return };
        self.change_page(&mut page);
        let l = self.places();
        self.paint_list(c, &l);
        self.paint_head(c, &l);
        self.change_page(&mut page);
        let r = Rect::new(l.card.x, l.captions.y, l.card.w, l.card.bottom() - l.captions.y);
        page.picture = c.copy(r).map(|p| (p, r.y));
        page.rows = Rows::Songs(vec![]);
        self.leaving = Some(page).filter(|p| p.picture.is_some());
    }

    /// And there it goes, over the new one.
    pub(super) fn paint_leaving(&self, c: &mut Canvas, l: &Places) {
        let Some((page, (picture, y))) = self.leaving.as_ref().and_then(|p| Some((p, p.picture.as_ref()?))) else { return };
        let away = self.motion.at(Thing::Page, 1.0) * l.card.w * if page.back { 1.0 } else { -1.0 };
        let room = Rect::new(l.card.x, l.captions.y, l.card.w, l.card.bottom() - l.captions.y);
        let all = std::mem::replace(&mut c.clip, room);
        c.put(picture, l.card.x + away, *y);
        c.clip = all;
        c.corners(l.card, 10.0 * self.scale, self.look.ground(self.scale));
    }
}

#[cfg(test)]
mod tests;
