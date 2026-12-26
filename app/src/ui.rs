//! What is in the window: where it is, how it looks, and what a click or a key means. It knows no window and no
//! player; what they must do is returned as [`Act`]s.

use crate::draw::{Align, Canvas, Color, Icon, Rect, picture, rgb};
use crate::ipod::Ipod;
use crate::library::{Track, fold};
use crate::queue::Repeat;
use crate::settings::Sound;
use crate::text::{Font, Weight};
use image::RgbaImage;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

// Mixtape's Midnight, with the blue accent.
const TOP: Color = rgb(9, 14, 28);
const BOTTOM: Color = rgb(13, 28, 54);
const RAIL: Color = rgb(13, 16, 32);
const CARD: Color = rgb(19, 24, 43);
const PANEL: Color = rgb(32, 40, 64);
const HOVER: Color = rgb(28, 35, 58);
const LINE: Color = rgb(30, 37, 60);
const BORDER: Color = rgb(38, 47, 76);
const ACCENT: Color = rgb(42, 130, 246);
const BRIGHT: Color = rgb(96, 165, 250);
const TEXT: Color = rgb(242, 242, 243);
const SUBTLE: Color = rgb(168, 172, 176);
const FAINT: Color = rgb(138, 143, 152);

const ROW: f32 = 28.0;
const PRESETS: [(&str, [f32; 10]); 6] = [
    ("Flat", [0.0; 10]),
    ("Bass", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 4.0, 5.0, 6.0]),
    ("Vocal", [-2.0, -1.0, 0.0, 2.0, 4.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
    ("Rock", [4.0, 3.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0, 4.0]),
    ("Pop", [-1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -1.0, -1.0, -2.0]),
];
/// The strip at the top, with the buttons and the song.
pub const STRIP: f32 = 78.0;

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Songs,
    Albums,
    Artists,
    /// One of them, by its key.
    Album(String),
    Artist(String),
    /// These only on an iPod: its playlists, one of them by its place, and the songs in its "Music" folder.
    Playlists,
    Playlist(usize),
    Files,
}

/// Songs in one place: this computer's, or an iPod's.
#[derive(Default)]
struct Shelf {
    tracks: Vec<Arc<Track>>,
    /// Songs, albums, artists.
    counts: [usize; 3],
}

impl Shelf {
    fn new(tracks: Vec<Arc<Track>>) -> Shelf {
        let counts = [tracks.len(), groups(&tracks, true).len(), groups(&tracks, false).len()];
        Shelf { tracks, counts }
    }
}

/// An album, an artist or a playlist in a list.
pub struct Group {
    key: String,
    name: String,
    second: String,
    songs: usize,
    seconds: f64,
}

enum Rows {
    Songs(Vec<Arc<Track>>),
    Groups(Vec<Group>),
}

impl Rows {
    fn len(&self) -> usize {
        match self {
            Rows::Songs(s) => s.len(),
            Rows::Groups(g) => g.len(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Act {
    Play(Vec<Arc<Track>>, usize),
    /// The whole list, in any order.
    PlayShuffled(Vec<Arc<Track>>),
    Toggle,
    Step(bool),
    Seek(f64),
    Volume(f32),
    Mute,
    /// What is done to the sound has changed.
    Sound,
    Shuffle,
    Repeat,
    Folder,
    Rescan,
    DragWindow,
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hit {
    #[default]
    None,
    /// The strip where there is nothing else: the window hangs on it.
    Strip,
    Shuffle,
    Previous,
    Play,
    Next,
    Repeat,
    Seek,
    Sound,
    Mute,
    Volume,
    Minimize,
    Maximize,
    Close,
    /// The panel for the sound: where there is nothing, and what is on it.
    Panel,
    EqOn,
    Preset(u8),
    Band(u8),
    FadeOn,
    FadeSeconds,
    EvenOn,
    Search,
    ClearSearch,
    Nav(u8),
    Ipod(u8),
    /// Songs, albums and so on of the iPod.
    Tab(u8),
    Rescan,
    Folder,
    Back,
    PlayAll,
    ShuffleAll,
    Column(u8),
    Row(usize),
    Scrollbar,
}

/// Keys that mean something here, letters apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Escape,
    Backspace,
    Space,
    Left,
    Right,
    Find,
}

/// What the strip shows of the player.
#[derive(Clone, Default)]
pub struct Now {
    pub track: Option<Arc<Track>>,
    pub playing: bool,
    pub at: f64,
    pub seconds: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub volume: f32,
    pub muted: bool,
}

struct Panel {
    all: Rect,
    eq: Rect,
    presets: [Rect; 6],
    /// Each band's whole column, and between which heights its knob moves.
    bands: [Rect; 10],
    top: f32,
    bottom: f32,
    fade: Rect,
    seconds: Rect,
    even: Rect,
}

struct Places {
    strip: Rect,
    logo: Rect,
    buttons: [(Hit, Rect); 5],
    deck: Rect,
    seek: Rect,
    sound: Rect,
    mute: Rect,
    volume: Rect,
    window: [(Hit, Rect); 3],
    rail: Rect,
    search: Rect,
    nav: [Rect; 3],
    /// As many as there is room for, which is three at least.
    ipods: Vec<Rect>,
    cover: Option<Rect>,
    rescan: Rect,
    folder: Rect,
    card: Rect,
    art: Rect,
    tabs: Vec<Rect>,
    play_all: Rect,
    shuffle_all: Rect,
    captions: Rect,
    list: Rect,
    columns: [Rect; 4],
}

pub struct Ui {
    pub scale: f32,
    pub size: (f32, f32),
    pub maximized: bool,
    pub now: Now,
    pub sound: Sound,
    /// The panel for it is open.
    pub sounding: bool,
    here: Shelf,
    ipods: Vec<(Arc<Ipod>, Shelf)>,
    /// Which of the iPods is shown; None is this computer.
    on: Option<usize>,
    view: View,
    rows: Rows,
    pub sort: (u8, bool),
    query: String,
    typing: bool,
    selected: Option<usize>,
    scroll: f32,
    target: f32,
    pub hover: Hit,
    held: Hit,
    mouse: (f32, f32),
    /// Where in the scrollbar's handle it was taken.
    grip: f32,
    seeking: Option<f64>,
    cover: Option<RgbaImage>,
    pictures: Option<(Pixmap, Pixmap)>,
    logo: RgbaImage,
    logo_picture: Option<Pixmap>,
    /// Files read so far, of how many.
    pub scanning: Option<(usize, usize)>,
    pub has_folder: bool,
    message: Option<(String, Instant)>,
}

fn album_key(t: &Track) -> String {
    format!("{}\u{1}{}", fold(&t.album), fold(&t.album_artist))
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s < 3600 { format!("{}:{:02}", s / 60, s % 60) } else { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
}

fn count(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

fn groups(tracks: &[Arc<Track>], albums: bool) -> Vec<Group> {
    let mut all: BTreeMap<String, (Group, Vec<&str>)> = BTreeMap::new();
    for t in tracks {
        let (name, second, key) = if albums { (&t.album, &t.album_artist, album_key(t)) } else { (&t.album_artist, &t.album, fold(&t.album_artist)) };
        if name.is_empty() {
            continue;
        }
        let (g, seen) = all.entry(key.clone()).or_insert_with(|| (Group { key, name: name.clone(), second: second.clone(), songs: 0, seconds: 0.0 }, vec![]));
        g.songs += 1;
        g.seconds += t.seconds;
        if !albums && !seen.contains(&second.as_str()) {
            seen.push(second);
        }
    }
    let named = |(mut g, seen): (Group, Vec<&str>)| {
        if !albums {
            g.second = count(seen.len(), "album");
        }
        g
    };
    all.into_values().map(named).collect()
}

/// 1 GB is 1000 MB, as on the iPod's box.
fn bytes(n: u64) -> String {
    let gb = n as f64 / 1e9;
    if gb >= 99.95 { format!("{gb:.0} GB") } else if gb >= 1.0 { format!("{gb:.1} GB") } else { format!("{:.0} MB", gb * 1000.0) }
}

impl Ui {
    pub fn new(scale: f32, size: (f32, f32), sort: (u8, bool)) -> Ui {
        let logo = image::load_from_memory(include_bytes!("../assets/icon.png")).expect("the icon").to_rgba8();
        Ui {
            scale, size, maximized: false, now: Now::default(), sound: Sound::default(), sounding: false, here: Shelf::default(), ipods: vec![], on: None, view: View::Songs, rows: Rows::Songs(vec![]), sort,
            query: String::new(), typing: false, selected: None, scroll: 0.0, target: 0.0, hover: Hit::None, held: Hit::None, mouse: (0.0, 0.0), grip: 0.0, seeking: None,
            cover: None, pictures: None, logo, logo_picture: None, scanning: None, has_folder: false, message: None,
        }
    }

    // ---- what is shown ----

    pub fn set_tracks(&mut self, tracks: Vec<Arc<Track>>) {
        self.here = Shelf::new(tracks);
        if self.on.is_none() {
            self.refill(true);
        }
    }

    /// The iPods that are connected now.
    pub fn set_ipods(&mut self, ipods: Vec<Arc<Ipod>>) {
        let shown = self.on.map(|i| self.ipods[i].0.clone());
        let mut before = std::mem::take(&mut self.ipods);
        let shelf = |ipod: Arc<Ipod>| match before.iter().position(|(b, _)| Arc::ptr_eq(b, &ipod)) {
            Some(i) => before.swap_remove(i),
            None => {
                let shelf = Shelf::new(ipod.songs.clone());
                (ipod, shelf)
            }
        };
        self.ipods = ipods.into_iter().map(shelf).collect();
        self.hover = Hit::None;
        let Some(shown) = shown else { return };
        self.on = self.ipods.iter().position(|(i, _)| i.root == shown.root);
        let Some((ipod, _)) = self.on.map(|i| &self.ipods[i]) else { return self.show(View::Songs) };
        // The same playlist may have another place now, or be gone.
        if let View::Playlist(i) = self.view {
            let same = ipod.playlists.iter().position(|p| shown.playlists.get(i).is_some_and(|s| s.0 == p.0));
            self.view = same.map_or(View::Playlists, View::Playlist);
        }
        let (none, first) = (ipod.songs.is_empty(), shown.files.is_empty() && !ipod.files.is_empty());
        if !self.tabs().contains(&self.tab()) {
            self.view = View::Songs;
        } else if none && first && self.view == View::Songs {
            self.view = View::Files; // the only ones there are, and they have just been read
        }
        self.refill(true);
    }

    fn shelf(&self) -> &Shelf {
        self.on.map_or(&self.here, |i| &self.ipods[i].1)
    }

    fn ipod(&self) -> Option<&Arc<Ipod>> {
        self.on.map(|i| &self.ipods[i].0)
    }

    /// What there is to see on the iPod that is shown.
    fn tabs(&self) -> Vec<View> {
        let Some(ipod) = self.ipod() else { return vec![] };
        let more = [(View::Playlists, ipod.playlists.is_empty()), (View::Files, ipod.files.is_empty())];
        [View::Songs, View::Albums, View::Artists].into_iter().chain(more.into_iter().filter(|m| !m.1).map(|m| m.0)).collect()
    }

    /// The list that the present one is in.
    fn tab(&self) -> View {
        match &self.view {
            View::Album(_) => View::Albums,
            View::Artist(_) => View::Artists,
            View::Playlist(_) => View::Playlists,
            v => v.clone(),
        }
    }

    pub fn set_cover(&mut self, cover: Option<RgbaImage>) {
        (self.cover, self.pictures) = (cover, None);
    }

    pub fn say(&mut self, message: String) {
        self.message = Some((message, Instant::now()));
    }

    /// The songs as listed under "All songs".
    pub fn all_songs(&self) -> Vec<Arc<Track>> {
        self.sorted(self.here.tracks.clone())
    }

    /// One of the lists of this computer.
    pub fn show(&mut self, view: View) {
        self.on = None;
        self.turn(view);
    }

    pub fn show_ipod(&mut self, i: usize) {
        if i < self.ipods.len() {
            self.on = Some(i);
            let ipod = &self.ipods[i].0;
            self.turn(if ipod.songs.is_empty() && !ipod.files.is_empty() { View::Files } else { View::Songs });
        }
    }

    pub fn open_tab(&mut self, i: u8) {
        if let Some(view) = self.tabs().get(i as usize) {
            self.turn(view.clone());
        }
    }

    fn turn(&mut self, view: View) {
        self.view = view;
        self.refill(false);
    }

    fn sorted(&self, mut songs: Vec<Arc<Track>>) -> Vec<Arc<Track>> {
        let (column, backwards) = self.sort;
        match column {
            0 => songs.sort_by_cached_key(|t| (fold(&t.title), fold(&t.artist))),
            1 => songs.sort_by_cached_key(|t| (fold(&t.artist), fold(&t.album), t.place, fold(&t.title))),
            2 => songs.sort_by_cached_key(|t| (album_key(t), t.place, fold(&t.title))),
            _ => songs.sort_by_cached_key(|t| (t.seconds * 10.0) as u64),
        }
        if backwards {
            songs.reverse();
        }
        songs
    }

    /// Build the list again; `stay` where it is, with the same row selected.
    fn refill(&mut self, stay: bool) {
        let selected = self.selected.and_then(|i| if let Rows::Songs(s) = &self.rows { s.get(i).map(|t| t.path.clone()) } else { None });
        let words: Vec<String> = fold(&self.query).split_whitespace().map(String::from).collect();
        let found = |s: &str| words.iter().all(|w| s.contains(w.as_str()));
        let songs = |keep: &dyn Fn(&Track) -> bool| self.shelf().tracks.iter().filter(|t| keep(t) && found(&t.words)).cloned().collect::<Vec<_>>();
        self.rows = match &self.view {
            View::Songs => Rows::Songs(self.sorted(songs(&|_| true))),
            View::Album(key) => {
                let mut songs = songs(&|t| album_key(t) == *key);
                songs.sort_by_cached_key(|t| (t.place, fold(&t.title)));
                Rows::Songs(songs)
            }
            View::Artist(key) => {
                let mut songs = songs(&|t| fold(&t.album_artist) == *key);
                songs.sort_by_cached_key(|t| (fold(&t.album), t.place, fold(&t.title)));
                Rows::Songs(songs)
            }
            // As it was put together.
            View::Playlist(i) => Rows::Songs(self.playlist(*i).iter().filter(|t| found(&t.words)).cloned().collect()),
            View::Files => Rows::Songs(self.sorted(self.ipod().map_or(vec![], |d| d.files.iter().filter(|t| found(&t.words)).cloned().collect()))),
            View::Playlists => {
                let all = self.ipod().map_or(&[][..], |d| &d.playlists).iter().enumerate().filter(|(_, p)| found(&fold(&p.0)));
                let group = |(i, (name, songs)): (usize, &(String, Vec<Arc<Track>>))| Group { key: i.to_string(), name: name.clone(), second: String::new(), songs: songs.len(), seconds: songs.iter().map(|t| t.seconds).sum() };
                Rows::Groups(all.map(group).collect())
            }
            v => Rows::Groups(groups(&self.shelf().tracks, *v == View::Albums).into_iter().filter(|g| found(&fold(&format!("{} {}", g.name, g.second)))).collect()),
        };
        if stay {
            self.selected = selected.and_then(|p| if let Rows::Songs(s) = &self.rows { s.iter().position(|t| t.path == p) } else { None });
            self.target = self.target.min(self.most_scroll());
            self.scroll = self.scroll.min(self.most_scroll());
        } else {
            (self.selected, self.scroll, self.target) = (None, 0.0, 0.0);
        }
    }

    fn playlist(&self, i: usize) -> &[Arc<Track>] {
        self.ipod().and_then(|d| d.playlists.get(i)).map_or(&[], |p| &p.1)
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
        (self.pictures, self.logo_picture) = (None, None);
        self.settle();
    }

    /// The window has another size: stay inside the list. The big picture may have another place, too.
    pub fn settle(&mut self) {
        self.target = self.target.clamp(0.0, self.most_scroll());
        self.scroll = self.target;
    }

    // ---- where things are ----

    fn places(&self) -> Places {
        let s = |v: f32| (v * self.scale).round();
        let (w, h) = self.size;
        let m = s(14.0);
        let strip = Rect::new(0.0, 0.0, w, s(STRIP));
        let middle = strip.h / 2.0;
        let round = |x: f32, d: f32| Rect::new(x, (middle - s(d) / 2.0).round(), s(d), s(d));
        let logo = Rect::new(s(22.0), 0.0, s(118.0), strip.h);
        let mut x = s(152.0);
        let buttons = [(Hit::Shuffle, 32.0), (Hit::Previous, 34.0), (Hit::Play, 40.0), (Hit::Next, 34.0), (Hit::Repeat, 32.0)].map(|(hit, d)| {
            let r = round(x, d);
            x += r.w + s(3.0);
            (hit, r)
        });
        let close = w - s(14.0) - s(38.0);
        let window = [(Hit::Minimize, 2.0), (Hit::Maximize, 1.0), (Hit::Close, 0.0)].map(|(hit, n)| (hit, Rect::new(close - n * s(38.0), middle - s(17.0), s(38.0), s(34.0))));
        let volume = Rect::new(window[0].1.x - s(20.0) - s(86.0), middle - s(12.0), s(86.0), s(24.0));
        let mute = Rect::new(volume.x - s(38.0), middle - s(16.0), s(32.0), s(32.0));
        let sound = Rect::new(mute.x - s(36.0), mute.y, s(32.0), s(32.0));
        let (left, right) = (x + s(16.0), sound.x - s(14.0));
        let wide = (right - left).min(s(620.0));
        let deck = Rect::new(((left + right - wide) / 2.0).round(), s(11.0), wide, strip.h - s(22.0));
        let seek = Rect::new(deck.x + s(62.0), deck.bottom() - s(15.0), deck.w - s(76.0), s(14.0));

        let rail = Rect::new(m, strip.bottom(), s(222.0), h - strip.bottom() - m);
        let inside = rail.inset(s(12.0), s(12.0));
        let search = Rect::new(inside.x, inside.y, inside.w, s(34.0));
        let nav = [0.0, 1.0, 2.0].map(|i| Rect::new(inside.x, search.bottom() + s(42.0) + i * s(34.0), inside.w, s(30.0)));
        let half = (inside.w - s(8.0)) / 2.0;
        let ipod = |i: usize| Rect::new(inside.x, nav[2].bottom() + s(42.0) + i as f32 * s(34.0), inside.w, s(30.0));
        let rescan = Rect::new(inside.x, inside.bottom() - s(30.0), half.floor(), s(30.0));
        let folder = Rect::new(inside.right() - half.floor(), rescan.y, half.floor(), s(30.0));
        let cover = Rect::new(inside.x, rescan.y - s(12.0) - inside.w, inside.w, inside.w);
        let ipods: Vec<Rect> = (0..self.ipods.len()).map(ipod).take_while(|r| r.bottom() < rescan.y).collect();
        let cover = (cover.y > ipods.last().unwrap_or(&nav[2]).bottom() + s(14.0)).then_some(cover);

        let card = Rect::new(rail.right() + m, rail.y, w - rail.right() - 2.0 * m, rail.h);
        let art = Rect::new(card.x + s(20.0), card.y + s(10.0), s(42.0), s(42.0));
        let button = |n: f32| Rect::new(card.right() - s(20.0) - n * s(96.0) - (n - 1.0) * s(10.0), card.y + s(15.0), s(96.0), s(32.0));
        let tabs = self.tabs().len() as f32;
        let line = Rect::new(card.x + s(16.0), card.y + s(62.0), card.w - s(32.0), if tabs > 0.0 { s(36.0) } else { 0.0 });
        let wide = (line.w / tabs.max(1.0)).min(s(122.0)).floor();
        let tabs = (0..tabs as usize).map(|i| Rect::new(line.x + i as f32 * wide, line.y, wide - s(4.0), s(30.0))).collect();
        let captions = Rect::new(line.x, line.bottom(), line.w, s(34.0));
        let list = Rect::new(captions.x, captions.bottom(), captions.w, card.bottom() - s(10.0) - captions.bottom());
        let room = captions.w - s(34.0) - s(16.0) - s(64.0);
        let mut x = captions.x + s(34.0);
        let columns = [0.38, 0.27, 0.35, 0.0].map(|part| {
            let r = Rect::new(x, captions.y, if part == 0.0 { s(64.0) } else { (room * part).floor() }, captions.h);
            x += r.w;
            r
        });
        Places { strip, logo, buttons, deck, seek, sound, mute, volume, window, rail, search, nav, ipods, cover, rescan, folder, card, art, tabs, play_all: button(2.0), shuffle_all: button(1.0), captions, list, columns }
    }

    fn panel(&self) -> Panel {
        let s = |v: f32| (v * self.scale).round();
        let sound = self.places().sound;
        let all = Rect::new((sound.right() + s(60.0)).min(self.size.0 - s(14.0)) - s(404.0), s(STRIP) + s(2.0), s(404.0), s(356.0));
        let (left, wide) = (all.x + s(18.0), all.w - s(36.0));
        let switch = |y: f32| Rect::new(all.right() - s(18.0) - s(40.0), all.y + s(y), s(40.0), s(22.0));
        let part = |i: usize, n: usize| ((wide * i as f32 / n as f32).round(), (wide * (i + 1) as f32 / n as f32).round());
        let presets = std::array::from_fn(|i| {
            let (a, b) = part(i, 6);
            Rect::new(left + a, all.y + s(50.0), b - a, s(28.0))
        });
        let bands = std::array::from_fn(|i| {
            let (a, b) = part(i, 10);
            Rect::new(left + a, all.y + s(88.0), b - a, s(164.0))
        });
        let seconds = Rect::new(all.x + s(128.0), all.y + s(276.0), s(148.0), s(24.0));
        Panel { all, eq: switch(16.0), presets, bands, top: all.y + s(102.0), bottom: all.y + s(222.0), fade: switch(277.0), seconds, even: switch(315.0) }
    }

    fn row_height(&self) -> f32 {
        (ROW * self.scale).round()
    }

    fn most_scroll(&self) -> f32 {
        (self.rows.len() as f32 * self.row_height() - self.places().list.h).max(0.0)
    }

    /// The scrollbar's handle, if there is more than fits.
    fn handle(&self, list: Rect) -> Option<Rect> {
        let all = self.rows.len() as f32 * self.row_height();
        let s = self.scale;
        let long = (list.h * list.h / all).max(36.0 * s);
        (all > list.h).then(|| Rect::new(list.right() + 3.0 * s, list.y + (list.h - long) * self.scroll / self.most_scroll(), 7.0 * s, long))
    }

    fn hit(&self, p: (f32, f32)) -> Hit {
        let l = self.places();
        let s = self.scale;
        if self.sounding {
            let panel = self.panel();
            if panel.all.has(p) {
                let near = |r: Rect| r.inset(-8.0 * s, -6.0 * s).has(p);
                let one_of = |all: &[Rect]| all.iter().position(|r| r.has(p)).map(|i| i as u8);
                return match () {
                    () if near(panel.eq) => Hit::EqOn,
                    () if near(panel.fade) => Hit::FadeOn,
                    () if near(panel.seconds) => Hit::FadeSeconds,
                    () if near(panel.even) => Hit::EvenOn,
                    () => one_of(&panel.presets).map(Hit::Preset).or(one_of(&panel.bands).map(Hit::Band)).unwrap_or(Hit::Panel),
                };
            }
        }
        if l.strip.has(p) {
            for (hit, r) in l.buttons.iter().chain(&l.window) {
                if r.has(p) {
                    return *hit;
                }
            }
            return match () {
                () if l.seek.inset(-4.0 * s, -3.0 * s).has(p) && self.now.track.is_some() => Hit::Seek,
                () if l.volume.inset(-6.0 * s, 0.0).has(p) => Hit::Volume,
                () if l.mute.has(p) => Hit::Mute,
                () if l.sound.has(p) => Hit::Sound,
                () => Hit::Strip,
            };
        }
        if l.rail.has(p) {
            let clear = Rect::new(l.search.right() - l.search.h, l.search.y, l.search.h, l.search.h);
            return match () {
                () if clear.has(p) && !self.query.is_empty() => Hit::ClearSearch,
                () if l.search.has(p) => Hit::Search,
                () if l.rescan.has(p) && self.has_folder => Hit::Rescan,
                () if l.folder.has(p) => Hit::Folder,
                () => {
                    let of = |all: &[Rect]| all.iter().position(|r| r.has(p)).map(|i| i as u8);
                    of(&l.nav).map(Hit::Nav).or_else(|| of(&l.ipods).map(Hit::Ipod)).unwrap_or(Hit::None)
                }
            };
        }
        if !l.card.has(p) {
            return Hit::None;
        }
        if let Some(i) = l.tabs.iter().position(|r| r.has(p)) {
            return Hit::Tab(i as u8);
        }
        let songs = matches!(&self.rows, Rows::Songs(s) if s.iter().any(|t| !t.gone));
        if l.play_all.has(p) && songs {
            return Hit::PlayAll;
        }
        if l.shuffle_all.has(p) && songs {
            return Hit::ShuffleAll;
        }
        if l.art.has(p) && self.is_inside() {
            return Hit::Back;
        }
        if l.captions.has(p) && self.is_sorted() && songs {
            return l.columns.iter().position(|r| r.has(p)).map_or(Hit::None, |i| Hit::Column(i as u8));
        }
        if self.handle(l.list).is_some() && p.0 >= l.list.right() - 2.0 * s && p.1 >= l.list.y {
            return Hit::Scrollbar;
        }
        let row = ((p.1 - l.list.y + self.scroll) / self.row_height()) as usize;
        if l.list.has(p) && row < self.rows.len() { Hit::Row(row) } else { Hit::None }
    }

    /// In an album, an artist or a playlist: there is a way back.
    fn is_inside(&self) -> bool {
        self.view != self.tab()
    }

    /// The captions sort the list.
    fn is_sorted(&self) -> bool {
        matches!(self.view, View::Songs | View::Files)
    }

    // ---- the mouse ----

    /// True if something looks different now.
    pub fn mouse_moved(&mut self, p: (f32, f32), acts: &mut Vec<Act>) -> bool {
        self.mouse = p;
        if self.held != Hit::None {
            return self.dragged(p, acts);
        }
        let hit = self.hit(p);
        std::mem::replace(&mut self.hover, hit) != hit
    }

    pub fn mouse_left(&mut self) -> bool {
        self.held == Hit::None && std::mem::take(&mut self.hover) != Hit::None
    }

    fn dragged(&mut self, p: (f32, f32), acts: &mut Vec<Act>) -> bool {
        let l = self.places();
        match self.held {
            Hit::Seek => self.seeking = Some(((p.0 - l.seek.x) / l.seek.w).clamp(0.0, 1.0) as f64 * self.now.seconds),
            Hit::Volume => acts.push(Act::Volume(((p.0 - l.volume.x) / l.volume.w).clamp(0.0, 1.0))),
            Hit::Scrollbar => {
                if let Some(handle) = self.handle(l.list) {
                    let part = (p.1 - self.grip - l.list.y) / (l.list.h - handle.h);
                    self.scroll = part.clamp(0.0, 1.0) * self.most_scroll();
                    self.target = self.scroll;
                }
            }
            Hit::Band(i) => {
                let panel = self.panel();
                let part = 1.0 - ((p.1 - panel.top) / (panel.bottom - panel.top)).clamp(0.0, 1.0);
                // Half decibels, and flat is easy to find.
                let db = ((part * 24.0 - 12.0) * 2.0).round() / 2.0;
                self.set_band(i, if db.abs() < 0.6 { 0.0 } else { db }, acts);
            }
            Hit::FadeSeconds => {
                let line = self.panel().seconds;
                self.set_fade(1.0 + (p.0 - line.x) / line.w * 11.0, acts);
            }
            _ => return false,
        }
        true
    }

    fn set_band(&mut self, i: u8, db: f32, acts: &mut Vec<Act>) {
        self.sound.bands[i as usize] = db.clamp(-12.0, 12.0);
        self.sound.eq = true;
        acts.push(Act::Sound);
    }

    fn set_fade(&mut self, seconds: f32, acts: &mut Vec<Act>) {
        self.sound.fade_seconds = seconds.round().clamp(1.0, 12.0);
        self.sound.fade = true;
        acts.push(Act::Sound);
    }

    pub fn mouse_down(&mut self, p: (f32, f32), double: bool, acts: &mut Vec<Act>) {
        let hit = self.hit(p);
        self.hover = hit;
        // Beside the open panel: a click closes it and does nothing else, except on the strip.
        let on_panel = matches!(hit, Hit::Panel | Hit::EqOn | Hit::Preset(_) | Hit::Band(_) | Hit::FadeOn | Hit::FadeSeconds | Hit::EvenOn);
        if self.sounding && !on_panel && p.1 >= STRIP * self.scale {
            self.sounding = false;
            self.hover = self.hit(p);
            return;
        }
        self.typing = matches!(hit, Hit::Search | Hit::ClearSearch) || self.typing && matches!(hit, Hit::Strip);
        match hit {
            Hit::Sound => self.sounding = !self.sounding,
            Hit::Panel => {}
            Hit::EqOn => {
                self.sound.eq = !self.sound.eq;
                acts.push(Act::Sound);
            }
            Hit::FadeOn => {
                self.sound.fade = !self.sound.fade;
                acts.push(Act::Sound);
            }
            Hit::EvenOn => {
                self.sound.even = !self.sound.even;
                acts.push(Act::Sound);
            }
            Hit::Preset(i) => {
                (self.sound.eq, self.sound.bands) = (true, PRESETS[i as usize].1);
                acts.push(Act::Sound);
            }
            Hit::Band(i) if double => self.set_band(i, 0.0, acts),
            Hit::Seek | Hit::Volume | Hit::Band(_) | Hit::FadeSeconds => {
                self.held = hit;
                self.dragged(p, acts);
            }
            Hit::Scrollbar => {
                let list = self.places().list;
                if let Some(handle) = self.handle(list) {
                    // Beside the handle: it comes to the mouse.
                    self.grip = if p.1 >= handle.y && p.1 < handle.bottom() { p.1 - handle.y } else { handle.h / 2.0 };
                    self.held = hit;
                    self.dragged(p, acts);
                }
            }
            Hit::Row(i) => {
                self.selected = Some(i);
                if double {
                    self.open(i, acts);
                }
            }
            Hit::Strip => acts.push(if double { Act::Maximize } else { Act::DragWindow }),
            Hit::Shuffle => acts.push(Act::Shuffle),
            Hit::Previous => acts.push(Act::Step(false)),
            Hit::Next => acts.push(Act::Step(true)),
            Hit::Play => self.play_or_pause(acts),
            Hit::Repeat => acts.push(Act::Repeat),
            Hit::Mute => acts.push(Act::Mute),
            Hit::ClearSearch => {
                self.query.clear();
                self.refill(false);
            }
            Hit::Nav(i) => self.show([View::Songs, View::Albums, View::Artists][i as usize].clone()),
            Hit::Ipod(i) => self.show_ipod(i as usize),
            Hit::Tab(i) => self.open_tab(i),
            Hit::Back => self.back(),
            Hit::Rescan => acts.push(Act::Rescan),
            Hit::Folder => acts.push(Act::Folder),
            Hit::PlayAll => acts.push(Act::Play(self.there(), 0)),
            Hit::ShuffleAll => acts.push(Act::PlayShuffled(self.there())),
            Hit::Column(i) => {
                self.sort = (i, self.sort.0 == i && !self.sort.1);
                self.refill(true);
            }
            // These wait until the button is let go, still there.
            Hit::Minimize | Hit::Maximize | Hit::Close => self.held = hit,
            Hit::Search | Hit::None => {}
        }
    }

    pub fn mouse_up(&mut self, p: (f32, f32), acts: &mut Vec<Act>) {
        let held = std::mem::take(&mut self.held);
        if let Some(at) = self.seeking.take() {
            self.now.at = at;
            acts.push(Act::Seek(at));
        }
        self.hover = self.hit(p);
        if self.hover == held {
            match held {
                Hit::Minimize => acts.push(Act::Minimize),
                Hit::Maximize => acts.push(Act::Maximize),
                Hit::Close => acts.push(Act::Close),
                _ => {}
            }
        }
    }

    /// Up is positive, in steps of the wheel.
    pub fn wheel(&mut self, steps: f32, acts: &mut Vec<Act>) {
        if let Hit::Band(i) = self.hover {
            self.set_band(i, self.sound.bands[i as usize] + steps * 0.5, acts);
        } else if self.hover == Hit::FadeSeconds {
            self.set_fade(self.sound.fade_seconds + steps.signum(), acts);
        } else if self.sounding && self.panel().all.has(self.mouse) {
            // Not the list under it.
        } else if matches!(self.hover, Hit::Volume | Hit::Mute) {
            acts.push(Act::Volume((self.now.volume + steps * 0.04).clamp(0.0, 1.0)));
        } else {
            self.target = (self.target - steps * 3.0 * self.row_height()).clamp(0.0, self.most_scroll());
        }
    }

    // ---- the keyboard ----

    pub fn typed(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if !text.is_empty() {
            self.typing = true;
            self.query += &text;
            self.refill(false);
        }
    }

    pub fn key(&mut self, key: Key, acts: &mut Vec<Act>) {
        let page = (self.places().list.h / self.row_height()) as isize - 1;
        match key {
            Key::Up => self.select(-1),
            Key::Down => self.select(1),
            Key::PageUp => self.select(-page),
            Key::PageDown => self.select(page),
            Key::Home => self.select(isize::MIN / 2),
            Key::End => self.select(isize::MAX / 2),
            Key::Enter => {
                if let Some(i) = self.selected.or((self.typing && self.rows.len() > 0).then_some(0)) {
                    self.open(i, acts);
                }
            }
            Key::Escape if self.sounding => self.sounding = false,
            Key::Escape if !self.query.is_empty() => {
                self.query.clear();
                self.refill(false);
            }
            Key::Escape if self.typing => self.typing = false,
            Key::Escape => self.back(),
            Key::Backspace if self.typing => {
                if self.query.pop().is_some() {
                    self.refill(false);
                }
            }
            Key::Backspace => self.back(),
            Key::Space if self.typing && !self.query.is_empty() => self.typed(" "),
            Key::Space => self.play_or_pause(acts),
            Key::Left => acts.push(Act::Seek((self.now.at - 5.0).max(0.0))),
            Key::Right => acts.push(Act::Seek(self.now.at + 5.0)),
            Key::Find => self.typing = true,
        }
    }

    fn select(&mut self, by: isize) {
        let last = self.rows.len() as isize - 1;
        if last < 0 {
            return;
        }
        let i = self.selected.map_or(if by > last { last } else { 0 }, |i| (i as isize + by).clamp(0, last)) as usize;
        self.selected = Some(i);
        self.bring_up(i);
    }

    /// Scroll as little as it takes to see a row.
    fn bring_up(&mut self, i: usize) {
        let (h, room) = (self.row_height(), self.places().list.h);
        let top = i as f32 * h;
        self.target = self.target.clamp((top + h - room).max(0.0), top.max(0.0)).min(self.most_scroll());
    }

    /// The songs in the list that can be played: an iPod's database may list some whose files are gone.
    fn there(&self) -> Vec<Arc<Track>> {
        if let Rows::Songs(songs) = &self.rows { songs.iter().filter(|t| !t.gone).cloned().collect() } else { vec![] }
    }

    fn play(&mut self, i: usize, acts: &mut Vec<Act>) {
        let Rows::Songs(songs) = &self.rows else { return };
        match songs.get(i) {
            Some(song) if song.gone => self.say(format!("“{}” is in the iPod's list, but its file is missing", song.title)),
            Some(_) => acts.push(Act::Play(self.there(), songs[..i].iter().filter(|t| !t.gone).count())),
            None => {}
        }
    }

    fn play_or_pause(&mut self, acts: &mut Vec<Act>) {
        match (&self.now.track, &self.rows) {
            (None, Rows::Songs(songs)) if !songs.is_empty() => {
                let i = self.selected.or(songs.iter().position(|t| !t.gone)).unwrap_or(0);
                self.play(i, acts);
            }
            (None, _) => {}
            _ => acts.push(Act::Toggle),
        }
    }

    fn open(&mut self, i: usize, acts: &mut Vec<Act>) {
        match &self.rows {
            Rows::Songs(_) => self.play(i, acts),
            Rows::Groups(groups) => {
                let Some(key) = groups.get(i).map(|g| g.key.clone()) else { return };
                self.query.clear();
                self.typing = false;
                self.turn(match self.view {
                    View::Albums => View::Album(key),
                    View::Playlists => View::Playlist(key.parse().unwrap_or(0)),
                    _ => View::Artist(key),
                });
            }
        }
    }

    fn back(&mut self) {
        let (view, key) = match &self.view {
            View::Album(key) => (View::Albums, key.clone()),
            View::Artist(key) => (View::Artists, key.clone()),
            View::Playlist(i) => (View::Playlists, i.to_string()),
            _ => return,
        };
        self.turn(view);
        if let Rows::Groups(groups) = &self.rows && let Some(i) = groups.iter().position(|g| g.key == key) {
            self.selected = Some(i);
            self.bring_up(i);
            self.scroll = self.target;
        }
    }

    // ---- movement ----

    /// Move what moves. When to look again, if there is something.
    pub fn step(&mut self, passed: Duration) -> Option<Duration> {
        let away = self.target - self.scroll;
        if away.abs() < 0.5 {
            self.scroll = self.target;
        } else {
            self.scroll += away * (1.0 - (-passed.as_secs_f32().min(0.05) * 20.0).exp());
            return Some(Duration::from_millis(8));
        }
        let (_, since) = self.message.as_ref()?;
        let left = Duration::from_secs(6).checked_sub(since.elapsed());
        if left.is_none() {
            self.message = None;
        }
        Some(left.unwrap_or(Duration::ZERO))
    }

    pub fn is_scrolling(&self) -> bool {
        self.scroll != self.target
    }

    // ---- the look ----

    fn font(&self, size: f32, weight: Weight) -> Font {
        Font((size * self.scale).round() as i32, weight)
    }

    pub fn paint(&mut self, c: &mut Canvas) {
        let l = self.places();
        c.shade(c.whole(), TOP, BOTTOM);
        self.paint_list(c, &l);
        self.paint_head(c, &l);
        self.paint_rail(c, &l);
        self.paint_strip(c);
        self.paint_message(c, &l);
        if self.sounding {
            self.paint_panel(c);
        }
    }

    fn paint_panel(&self, c: &mut Canvas) {
        let (s, l, sound) = (self.scale, self.panel(), &self.sound);
        // A shadow of a few soft edges.
        for i in 1..=6 {
            c.round(l.all.inset(-2.0 * i as f32 * s, -2.0 * i as f32 * s), (11.0 + 2.0 * i as f32) * s, rgb(0, 0, 0).alpha(0.07));
        }
        c.round(l.all, 11.0 * s, rgb(24, 30, 52));
        c.outline(l.all, 11.0 * s, rgb(52, 62, 94));
        let (big, plain, small) = (self.font(16.0, Weight::Semibold), self.font(14.0, Weight::Regular), self.font(12.0, Weight::Regular));
        let left = l.presets[0].x;
        let beside = |r: Rect, w: f32| Rect::new(left, r.y - 4.0 * s, w * s, r.h + 8.0 * s);
        c.text(big, "Equalizer", beside(l.eq, 200.0), TEXT, Align::Left);
        self.switch(c, l.eq, sound.eq, Hit::EqOn);

        let row = Rect::new(left, l.presets[0].y, l.presets[5].right() - left, l.presets[0].h);
        c.round(row, 7.0 * s, CARD);
        c.outline(row, 7.0 * s, BORDER);
        for (i, ((name, bands), r)) in PRESETS.iter().zip(l.presets).enumerate() {
            let chosen = sound.eq && bands.iter().zip(&sound.bands).all(|(a, b)| (a - b).abs() < 0.3);
            if chosen || self.hover == Hit::Preset(i as u8) {
                c.round(r.inset(2.0 * s, 2.0 * s), 5.5 * s, if chosen { ACCENT.alpha(0.55) } else { HOVER });
            }
            c.text(self.font(13.0, Weight::Regular), name, r, if chosen { TEXT } else { SUBTLE }, Align::Centre);
        }

        let middle = ((l.top + l.bottom) / 2.0).round();
        c.fill(Rect::new(left, middle, row.w, 1.0), rgb(58, 68, 98));
        for (i, r) in l.bands.iter().enumerate() {
            let x = (r.x + r.w / 2.0).round();
            let db = sound.bands[i];
            let y = l.bottom - (db + 12.0) / 24.0 * (l.bottom - l.top);
            let on = self.held == Hit::Band(i as u8) || self.held == Hit::None && self.hover == Hit::Band(i as u8);
            let w = (3.0 * s).round();
            c.round(Rect::new(x - (w / 2.0).floor(), l.top, w, l.bottom - l.top), w / 2.0, rgb(50, 58, 86));
            let color = if sound.eq { ACCENT } else { FAINT };
            c.round(Rect::new(x - (w / 2.0).floor(), y.min(middle), w, (y - middle).abs().max(1.0)), w / 2.0, color);
            c.circle(x + 0.5, y, if on { 7.0 } else { 6.0 } * s, if sound.eq { rgb(255, 255, 255) } else { SUBTLE });
            let name = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"][i];
            let label = if on { format!("{db:+}").replace("+0", "0") } else { name.into() };
            c.text(small, &label, Rect::new(r.x, l.bottom + 9.0 * s, r.w, 18.0 * s), if on { TEXT } else { SUBTLE }, Align::Centre);
        }

        c.fill(Rect::new(left, l.fade.y - 15.0 * s, row.w, 1.0), LINE);
        c.text(plain, "Crossfade", beside(l.fade, 104.0), TEXT, Align::Left);
        let part = (sound.fade_seconds - 1.0) / 11.0;
        let on = self.hover == Hit::FadeSeconds || self.held == Hit::FadeSeconds;
        self.slider(c, l.seconds, part, if on { 6.0 } else { 5.0 });
        let seconds = Rect::new(l.seconds.right() + 12.0 * s, l.seconds.y, 36.0 * s, l.seconds.h);
        c.text(self.font(13.0, Weight::Regular), &format!("{} s", sound.fade_seconds), seconds, SUBTLE, Align::Left);
        self.switch(c, l.fade, sound.fade, Hit::FadeOn);
        c.text(plain, "Play all songs equally loud", beside(l.even, 280.0), TEXT, Align::Left);
        self.switch(c, l.even, sound.even, Hit::EvenOn);
    }

    fn switch(&self, c: &mut Canvas, r: Rect, on: bool, hit: Hit) {
        let hover = self.hover == hit;
        c.round(r, r.h / 2.0, if on { if hover { BRIGHT } else { ACCENT } } else if hover { rgb(74, 84, 116) } else { rgb(58, 67, 96) });
        let x = if on { r.right() - r.h / 2.0 } else { r.x + r.h / 2.0 };
        c.circle(x, r.y + r.h / 2.0, r.h / 2.0 - 3.0 * self.scale, rgb(255, 255, 255));
    }

    fn paint_list(&self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        c.round(l.card, 10.0 * s, CARD);
        let all = c.clip;
        c.clip = l.list;
        let h = self.row_height();
        let (bold, plain) = (self.font(14.0, Weight::Semibold), self.font(14.0, Weight::Regular));
        let first = (self.scroll / h) as usize;
        for i in first..self.rows.len().min(first + (l.list.h / h) as usize + 2) {
            let row = Rect::new(l.list.x, (l.list.y + i as f32 * h - self.scroll).round(), l.list.w, h);
            let cell = |n: usize| Rect::new(l.columns[n].x, row.y, l.columns[n].w - 16.0 * s, h);
            let time = Rect::new(l.columns[3].x, row.y, l.columns[3].w - 10.0 * s, h);
            let (one, two, three, right, current) = match &self.rows {
                Rows::Songs(songs) => {
                    let t = &songs[i];
                    let current = self.now.track.as_ref().is_some_and(|n| n.path == t.path);
                    (&t.title, &t.artist, t.album.clone(), clock(t.seconds), current)
                }
                Rows::Groups(groups) => {
                    let g = &groups[i];
                    (&g.name, &g.second, count(g.songs, "song"), clock(g.seconds), false)
                }
            };
            if self.selected == Some(i) {
                c.round(row, 5.0 * s, ACCENT.alpha(0.22));
                c.round(Rect::new(row.x, row.y + 2.0 * s, 4.0 * s, h - 4.0 * s), 2.0 * s, BRIGHT);
            } else if self.hover == Hit::Row(i) {
                c.round(row, 5.0 * s, HOVER);
            } else {
                c.fill(Rect::new(row.x, row.bottom() - 1.0, row.w, 1.0), LINE.alpha(0.6));
            }
            if current && row.y >= l.list.y - h / 2.0 {
                c.icon(if self.now.playing { Icon::Speaker } else { Icon::Pause }, Rect::new(row.x + 8.0 * s, row.y, 20.0 * s, h), 13.0 * s, BRIGHT);
            }
            let gone = matches!(&self.rows, Rows::Songs(songs) if songs[i].gone);
            let (strong, weak) = if gone { (FAINT.alpha(0.75), FAINT.alpha(0.6)) } else { (if current { BRIGHT } else { TEXT }, SUBTLE) };
            c.text(bold, one, cell(0), strong, Align::Left);
            c.text(plain, two, cell(1), weak, Align::Left);
            c.text(plain, &three, cell(2), weak, Align::Left);
            c.text(plain, &right, time, weak, Align::Right);
        }
        c.clip = all;
        if self.rows.len() == 0 {
            let (big, small) = if !self.query.is_empty() {
                ("Nothing found".to_string(), "Try fewer letters.".to_string())
            } else if let Some(why) = self.ipod().and_then(|d| d.trouble.as_ref()) {
                ("The iPod's list of songs can't be read".into(), why.clone())
            } else if self.ipod().is_some_and(|d| d.songs.is_empty() && !d.files.is_empty()) {
                ("iTunes' list on this iPod is empty".into(), "The songs of its Music folder are under “Folder”.".into())
            } else if self.on.is_some() {
                (if self.is_inside() { "No songs here" } else { "No songs on this iPod" }.into(), String::new())
            } else if self.scanning.is_some() {
                ("Reading your music…".into(), String::new())
            } else if self.has_folder {
                ("No songs here".into(), "The music folder has none that can be played.".into())
            } else {
                ("Where is your music?".into(), "Choose its folder with the button at the bottom left.".into())
            };
            let middle = l.list.y + l.list.h * 0.4;
            c.text(self.font(18.0, Weight::Semibold), &big, Rect::new(l.list.x, middle, l.list.w, 26.0 * s), TEXT, Align::Centre);
            c.text(self.font(14.0, Weight::Regular), &small, Rect::new(l.list.x, middle + 28.0 * s, l.list.w, 22.0 * s), SUBTLE, Align::Centre);
        }
        if let Some(handle) = self.handle(l.list) {
            let on = self.held == Hit::Scrollbar || self.hover == Hit::Scrollbar;
            c.round(handle, 3.5 * s, if on { FAINT } else { rgb(58, 66, 92) });
        }
    }

    /// Over the top of the list: the rows go under it.
    fn paint_head(&self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        c.fill(Rect::new(l.card.x, l.card.y + 10.0 * s, l.card.w, l.captions.bottom() - l.card.y - 10.0 * s), CARD);
        let inside = self.is_inside();
        let first = |keep: &dyn Fn(&Track) -> bool| self.shelf().tracks.iter().find(|t| keep(t)).cloned().unwrap_or_default();
        let device = self.ipod().filter(|_| !inside);
        let (icon, title) = match &self.view {
            _ if let Some(ipod) = device => (Icon::Ipod, ipod.name.clone()),
            View::Songs | View::Files | View::Playlists => (Icon::Note, "All songs".to_string()),
            View::Albums => (Icon::Disc, "Albums".into()),
            View::Artists => (Icon::Person, "Artists".into()),
            View::Album(key) => (Icon::Back, first(&|t| album_key(t) == *key).album.clone()),
            View::Artist(key) => (Icon::Back, first(&|t| fold(&t.album_artist) == *key).album_artist.clone()),
            View::Playlist(i) => (Icon::Back, self.ipod().and_then(|d| d.playlists.get(*i)).map(|p| p.0.clone()).unwrap_or_default()),
        };
        c.round(l.art, 6.0 * s, if self.hover == Hit::Back { BORDER } else { PANEL });
        c.icon(icon, l.art, 20.0 * s, if inside { TEXT } else { BRIGHT });
        let x = l.art.right() + 14.0 * s;
        let room = l.play_all.x - 16.0 * s - x;
        c.text(self.font(20.0, Weight::Semibold), &title, Rect::new(x, l.card.y + 6.0 * s, room, 28.0 * s), TEXT, Align::Left);
        let (n, seconds) = match &self.rows {
            Rows::Songs(songs) => (count(songs.len(), "song"), songs.iter().map(|t| t.seconds).sum::<f64>()),
            Rows::Groups(g) => (count(g.len(), if self.view == View::Albums { "album" } else { "artist" }), 0.0),
        };
        let long = match (seconds / 60.0).round() as u64 {
            0 => String::new(),
            m if m < 60 => format!("  ·  {m} min"),
            m => format!("  ·  {} hr", (m + 30) / 60),
        };
        let reading = self.scanning.filter(|_| self.on.is_none()).map(|(n, of)| if of == 0 { "  ·  reading…".into() } else { format!("  ·  reading, {n} of {of}") });
        let second = device.map_or(n + &reading.unwrap_or(long), |d| about(d));
        c.text(self.font(13.0, Weight::Regular), &second, Rect::new(x, l.card.y + 33.0 * s, room, 20.0 * s), SUBTLE, Align::Left);
        if let Rows::Songs(songs) = &self.rows {
            let off = songs.iter().all(|t| t.gone);
            self.button(c, l.play_all, Some(Icon::Play), "Play", Hit::PlayAll, !off, off);
            self.button(c, l.shuffle_all, Some(Icon::Shuffle), "Shuffle", Hit::ShuffleAll, false, off);
        }
        self.paint_tabs(c, l);
        c.fill(Rect::new(l.card.x, l.captions.y - 1.0, l.card.w, 1.0), LINE);
        c.fill(Rect::new(l.captions.x, l.captions.bottom() - 1.0, l.captions.w, 1.0), BORDER);
        let captions = match (&self.rows, &self.view) {
            (Rows::Songs(_), _) => ["SONG", "ARTIST", "ALBUM", "TIME"],
            (_, View::Albums) => ["ALBUM", "ARTIST", "SONGS", "TIME"],
            (_, View::Playlists) => ["PLAYLIST", "", "SONGS", "TIME"],
            _ => ["ARTIST", "ALBUMS", "SONGS", "TIME"],
        };
        for (i, caption) in captions.iter().enumerate() {
            let mut caption = caption.to_string();
            if self.is_sorted() && self.sort.0 as usize == i {
                caption += if self.sort.1 { "  ↓" } else { "  ↑" };
            }
            let r = l.columns[i];
            let r = Rect::new(r.x, r.y, r.w - 10.0 * s, r.h);
            let color = if self.hover == Hit::Column(i as u8) { TEXT } else { FAINT };
            c.text(self.font(12.0, Weight::Regular), &caption, r, color, if i == 3 { Align::Right } else { Align::Left });
        }
    }

    /// What is on the iPod, and at the right how full it is.
    fn paint_tabs(&self, c: &mut Canvas, l: &Places) {
        let Some(ipod) = self.ipod() else { return };
        let (s, counts, now) = (self.scale, self.shelf().counts, self.tab());
        let font = self.font(13.0, Weight::Regular);
        for (i, (view, r)) in self.tabs().iter().zip(&l.tabs).enumerate() {
            let (name, n) = match view {
                View::Songs => ("Songs", counts[0]),
                View::Albums => ("Albums", counts[1]),
                View::Artists => ("Artists", counts[2]),
                View::Playlists => ("Playlists", ipod.playlists.len()),
                _ => ("Folder", ipod.files.len()),
            };
            let on = *view == now;
            if on || self.hover == Hit::Tab(i as u8) {
                c.round(*r, 7.0 * s, if on { ACCENT.alpha(0.28) } else { HOVER });
            }
            let inner = r.inset(10.0 * s, 0.0);
            let wide = c.text(font, name, inner, if on { TEXT } else { SUBTLE }, Align::Left);
            let rest = Rect::new(inner.x + wide + 6.0 * s, r.y, inner.w - wide - 6.0 * s, r.h);
            c.text(font, &n.to_string(), rest, if on { BRIGHT } else { FAINT }, Align::Left);
        }
        let gauge = Rect::new(l.captions.right() - 130.0 * s, l.play_all.bottom() + 28.0 * s, 130.0 * s, (6.0 * s).round());
        if let Some((free, all)) = ipod.space.filter(|(_, all)| *all > 0)
            && l.tabs.last().is_none_or(|t| t.right() + 16.0 * s < gauge.x)
        {
            c.round(gauge, gauge.h / 2.0, rgb(50, 58, 86));
            let part = 1.0 - (free as f64 / all as f64).min(1.0) as f32;
            c.round(Rect::new(gauge.x, gauge.y, (gauge.w * part).max(gauge.h), gauge.h), gauge.h / 2.0, if part > 0.95 { rgb(230, 120, 60) } else { ACCENT });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&self, c: &mut Canvas, r: Rect, icon: Option<Icon>, text: &str, hit: Hit, strong: bool, off: bool) {
        let s = self.scale;
        let on = self.hover == hit;
        let (back, line, front) = match (strong, off) {
            (_, true) => (PANEL.alpha(0.4), LINE, FAINT),
            (true, _) => (ACCENT.alpha(if on { 0.42 } else { 0.28 }), ACCENT.alpha(0.6), rgb(150, 196, 255)),
            _ => (if on { BORDER } else { PANEL }, rgb(52, 62, 94), TEXT),
        };
        c.round(r, 7.0 * s, back);
        c.outline(r, 7.0 * s, line);
        let font = self.font(13.5, Weight::Semibold);
        let gap = if icon.is_some() { 20.0 * s } else { 0.0 };
        let wide = c.text.width(font, text) as f32 + gap;
        let x = r.x + ((r.w - wide) / 2.0).max(4.0 * s);
        if let Some(icon) = icon {
            c.icon(icon, Rect::new(x, r.y, 13.0 * s, r.h), 12.0 * s, front);
        }
        c.text(font, text, Rect::new(x + gap, r.y, r.right() - x - gap - 2.0 * s, r.h), front, Align::Left);
    }

    fn paint_rail(&mut self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        c.round(l.rail, 10.0 * s, RAIL);
        c.round(l.search, 8.0 * s, CARD);
        c.outline(l.search, 8.0 * s, if self.typing { ACCENT } else { BORDER });
        c.icon(Icon::Search, Rect::new(l.search.x, l.search.y, l.search.h, l.search.h), 14.0 * s, SUBTLE);
        let field = Rect::new(l.search.x + l.search.h, l.search.y, l.search.w - 2.0 * l.search.h + 6.0 * s, l.search.h);
        let font = self.font(14.0, Weight::Regular);
        if self.query.is_empty() && !self.typing {
            c.text(font, "Search", field, FAINT, Align::Left);
        } else {
            // The end is what is being typed: cut the beginning.
            let mut shown = self.query.as_str();
            while c.text.width(font, shown) as f32 > field.w - 3.0 * s {
                let mut rest = shown.chars();
                rest.next();
                shown = rest.as_str();
            }
            let wide = if shown.is_empty() { 0.0 } else { c.text.width(font, shown) as f32 };
            c.text(font, shown, field, TEXT, Align::Left);
            if self.typing {
                c.fill(Rect::new((field.x + wide + 1.0 * s).round(), field.y + 9.0 * s, s.max(1.0).round(), field.h - 18.0 * s), BRIGHT);
            }
        }
        if !self.query.is_empty() {
            let r = Rect::new(l.search.right() - l.search.h, l.search.y, l.search.h, l.search.h);
            c.icon(Icon::Clear, r, 14.0 * s, if self.hover == Hit::ClearSearch { TEXT } else { SUBTLE });
        }
        c.text(self.font(12.0, Weight::Regular), "LIBRARY", Rect::new(l.nav[0].x + 8.0 * s, l.nav[0].y - 26.0 * s, 120.0 * s, 20.0 * s), FAINT, Align::Left);
        let chosen = match self.view {
            _ if let Some(i) = self.on => Hit::Ipod(i as u8),
            View::Albums | View::Album(_) => Hit::Nav(1),
            View::Artists | View::Artist(_) => Hit::Nav(2),
            _ => Hit::Nav(0),
        };
        if let Some(r) = l.ipods.first() {
            let caption = if self.ipods.len() == 1 { "IPOD" } else { "IPODS" };
            c.text(self.font(12.0, Weight::Regular), caption, Rect::new(r.x + 8.0 * s, r.y - 26.0 * s, 120.0 * s, 20.0 * s), FAINT, Align::Left);
        }
        let nav = [(Icon::Note, "All songs"), (Icon::Disc, "Albums"), (Icon::Person, "Artists")].into_iter().zip(l.nav).enumerate();
        let nav = nav.map(|(i, ((icon, name), r))| (Hit::Nav(i as u8), r, icon, name, self.here.counts[i]));
        let ipods = self.ipods.iter().zip(&l.ipods).enumerate();
        let ipods = ipods.map(|(i, ((d, _), r))| (Hit::Ipod(i as u8), *r, Icon::Ipod, d.name.as_str(), if d.songs.is_empty() { d.files.len() } else { d.songs.len() }));
        for (hit, r, icon, name, songs) in nav.chain(ipods) {
            if chosen == hit {
                c.round(r, 7.0 * s, ACCENT.alpha(0.22));
                c.round(Rect::new(r.x, r.y + 6.0 * s, 3.0 * s, r.h - 12.0 * s), 1.5 * s, BRIGHT);
            } else if self.hover == hit {
                c.round(r, 7.0 * s, HOVER);
            }
            let tile = Rect::new(r.x + 9.0 * s, (r.y + (r.h - 19.0 * s) / 2.0).round(), 19.0 * s, 19.0 * s);
            c.round(tile, 5.0 * s, ACCENT);
            c.icon(icon, tile, 12.0 * s, rgb(255, 255, 255));
            c.text(font, name, Rect::new(r.x + 40.0 * s, r.y, r.w - 90.0 * s, r.h), TEXT, Align::Left);
            c.text(self.font(12.5, Weight::Regular), &songs.to_string(), Rect::new(r.right() - 60.0 * s, r.y, 50.0 * s, r.h), FAINT, Align::Right);
        }
        self.make_pictures();
        if let (Some(r), Some((_, big))) = (l.cover, &self.pictures) {
            c.image(big, r.x, r.y);
        }
        self.button(c, l.rescan, None, "Rescan", Hit::Rescan, false, !self.has_folder);
        self.button(c, l.folder, None, "Folder…", Hit::Folder, !self.has_folder, false);
    }

    fn make_pictures(&mut self) {
        let s = self.scale;
        if let (None, Some(cover)) = (&self.pictures, &self.cover) {
            let l = self.places();
            let make = |size: f32, radius| picture(cover, size as u32, radius);
            self.pictures = make(44.0 * s, 5.0 * s).zip(make(l.search.w, 8.0 * s));
        }
    }

    /// The strip at the top. It is painted alone when only the time has moved.
    pub fn paint_strip(&mut self, c: &mut Canvas) {
        let l = self.places();
        let s = self.scale;
        c.shade(l.strip, TOP, BOTTOM);
        if self.logo_picture.is_none() {
            self.logo_picture = picture(&self.logo, (22.0 * s).round() as u32, 0.0);
        }
        if let Some(logo) = &self.logo_picture {
            c.image(logo, l.logo.x, (l.strip.h - logo.height() as f32) / 2.0);
        }
        c.text(self.font(20.0, Weight::Semibold), "Mixtape", Rect::new(l.logo.x + 30.0 * s, 0.0, l.logo.w - 30.0 * s, l.strip.h), TEXT, Align::Left);
        for (hit, r) in &l.buttons {
            let on = self.hover == *hit;
            let (icon, size, color) = match hit {
                Hit::Shuffle => (Icon::Shuffle, 15.0, if self.now.shuffle { BRIGHT } else { FAINT }),
                Hit::Previous => (Icon::Previous, 15.0, SUBTLE),
                Hit::Play => (if self.now.playing { Icon::Pause } else { Icon::Play }, 16.0, TEXT),
                Hit::Next => (Icon::Next, 15.0, SUBTLE),
                _ => (if self.now.repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, 15.0, if self.now.repeat == Repeat::Off { FAINT } else { BRIGHT }),
            };
            if *hit == Hit::Play {
                c.circle(r.x + r.w / 2.0, r.y + r.h / 2.0, r.w / 2.0, if on { rgb(72, 80, 106) } else { rgb(50, 57, 80) });
            } else if on {
                c.round(*r, 7.0 * s, HOVER);
            }
            // A triangle's middle is not the middle of its box.
            let r = if icon == Icon::Play { Rect::new(r.x + 0.8 * s, r.y, r.w, r.h) } else { *r };
            c.icon(icon, r, size * s, if on && color == SUBTLE { TEXT } else { color });
        }
        self.paint_deck(c, &l);

        if self.hover == Hit::Sound || self.sounding {
            c.round(l.sound, 7.0 * s, HOVER);
        }
        let any = self.sound.eq || self.sound.fade || self.sound.even;
        c.icon(Icon::Sound, l.sound, 16.0 * s, if any { BRIGHT } else { SUBTLE });
        let quiet = self.now.muted || self.now.volume == 0.0;
        if self.hover == Hit::Mute {
            c.round(l.mute, 7.0 * s, HOVER);
        }
        c.icon(if quiet { Icon::Muted } else { Icon::Speaker }, l.mute, 17.0 * s, if quiet { FAINT } else { SUBTLE });
        let on = self.hover == Hit::Volume || self.held == Hit::Volume;
        self.slider(c, l.volume, if self.now.muted { 0.0 } else { self.now.volume }, if on { 6.0 } else { 5.0 });

        for (hit, r) in &l.window {
            let on = self.hover == *hit;
            if on {
                c.round(*r, 7.0 * s, if *hit == Hit::Close { rgb(196, 43, 48) } else { HOVER });
            }
            let icon = match hit {
                Hit::Minimize => Icon::Minimize,
                Hit::Maximize if self.maximized => Icon::Restore,
                Hit::Maximize => Icon::Maximize,
                _ => Icon::Close,
            };
            c.icon(icon, *r, 14.0 * s, if on { TEXT } else { SUBTLE });
        }
    }

    fn paint_deck(&mut self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        let d = l.deck;
        c.round(d, 9.0 * s, rgb(23, 29, 50));
        c.outline(d, 9.0 * s, BORDER);
        self.make_pictures();
        let art = Rect::new(d.x + 6.0 * s, d.y + 6.0 * s, 44.0 * s, 44.0 * s);
        match &self.pictures {
            Some((small, _)) => c.image(small, art.x, art.y),
            None => {
                c.round(art, 5.0 * s, PANEL);
                c.icon(Icon::Note, art, 22.0 * s, FAINT);
            }
        }
        let (title, second) = match &self.now.track {
            Some(t) => (t.title.as_str(), [t.artist.as_str(), t.album.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  ·  ")),
            None => ("Nothing playing", "Pick a song to start".into()),
        };
        let at = self.seeking.unwrap_or(self.now.at);
        let small = self.font(12.5, Weight::Regular);
        let mut wide = 0.0;
        if self.now.track.is_some() {
            // In a narrow window the title needs the room more than the song's length does.
            let time = if d.w < 250.0 * s { clock(at) } else { format!("{} / {}", clock(at), clock(self.now.seconds)) };
            wide = c.text(small, &time, Rect::new(d.right() - 124.0 * s, d.y + 5.0 * s, 110.0 * s, 20.0 * s), SUBTLE, Align::Right) + 14.0 * s;
        }
        let x = l.seek.x;
        c.text(self.font(14.0, Weight::Semibold), title, Rect::new(x, d.y + 5.0 * s, l.seek.w - wide, 20.0 * s), TEXT, Align::Left);
        c.text(small, &second, Rect::new(x, d.y + 23.0 * s, l.seek.w, 18.0 * s), SUBTLE, Align::Left);
        let on = self.hover == Hit::Seek || self.held == Hit::Seek;
        let part = if self.now.seconds > 0.0 { (at / self.now.seconds).clamp(0.0, 1.0) as f32 } else { 0.0 };
        self.slider(c, l.seek, part, if on { 5.0 } else { 0.0 });
    }

    fn slider(&self, c: &mut Canvas, r: Rect, part: f32, knob: f32) {
        let s = self.scale;
        let h = (3.0 * s).round();
        let line = Rect::new(r.x, (r.y + (r.h - h) / 2.0).round(), r.w, h);
        c.round(line, h / 2.0, rgb(62, 71, 100));
        c.round(Rect::new(line.x, line.y, r.w * part, h), h / 2.0, ACCENT);
        if knob > 0.0 {
            c.circle(line.x + r.w * part, line.y + h / 2.0, knob * s, rgb(255, 255, 255));
        }
    }

    fn paint_message(&self, c: &mut Canvas, l: &Places) {
        let Some((message, _)) = &self.message else { return };
        let s = self.scale;
        let font = self.font(13.5, Weight::Regular);
        let wide = (c.text.width(font, message) as f32 + 32.0 * s).min(l.card.w - 40.0 * s);
        let r = Rect::new((l.card.x + (l.card.w - wide) / 2.0).round(), l.card.bottom() - 54.0 * s, wide, 36.0 * s);
        c.round(r, 9.0 * s, PANEL);
        c.outline(r, 9.0 * s, rgb(70, 82, 120));
        c.text(font, message, r.inset(15.0 * s, 0.0), TEXT, Align::Centre);
    }

    /// The folder's name, for a message.
    pub fn folder_name(folder: &Path) -> String {
        folder.file_name().map_or(folder.to_string_lossy(), |n| n.to_string_lossy()).into_owned()
    }
}

/// "iPod mini (2nd gen)  ·  1.2 GB free of 4.0 GB".
fn about(d: &Ipod) -> String {
    let mut parts = vec![];
    if d.name != d.model {
        parts.push(d.model.clone());
    }
    parts.extend(d.space.map(|(free, all)| format!("{} free of {}", bytes(free), bytes(all))));
    parts.extend(d.system.clone());
    if let Some(of) = d.reading {
        parts.push(format!("reading its folder, {} of {of}", d.files.len()));
    }
    if d.damaged > 0 {
        parts.push("part of its list is damaged".into());
    }
    if d.gone > 0 {
        parts.push(format!("{} missing", count(d.gone, "file")));
    }
    if d.videos > 0 {
        parts.push(format!("{} not shown", count(d.videos, "video")));
    }
    parts.join("  ·  ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipod::tests::sample;

    fn ui() -> Ui {
        let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
        let song = |t: &str, a: &str, l: &str| Arc::new(Track::named(t, a, l));
        let mut all = vec![song("Őszi séta", "Árvíz", "Kék"), song("neon", "Verges", "Drive"), song("Exit", "Verges", "Drive"), song("Rain", "Verges", "Late"), song("Zöld", "Árvíz", "Kék")];
        all.extend((0..60).map(|i| song(&format!("s{i:02}"), "Mono", "Static")));
        ui.set_tracks(all);
        ui
    }

    fn titles(ui: &Ui) -> Vec<&str> {
        match &ui.rows {
            Rows::Songs(s) => s.iter().map(|t| t.title.as_str()).collect(),
            Rows::Groups(g) => g.iter().map(|g| g.name.as_str()).collect(),
        }
    }

    fn middle(r: Rect) -> (f32, f32) {
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    fn row(ui: &Ui, i: usize) -> (f32, f32) {
        let l = ui.places().list;
        (l.x + 100.0, l.y + ROW * (i as f32 + 0.5))
    }

    #[test]
    fn a_double_click_plays_the_list_as_it_is_seen() {
        let mut ui = ui();
        let mut acts = vec![];
        assert_eq!(titles(&ui)[..2], ["Őszi séta", "Zöld"]);
        let p = row(&ui, 1);
        ui.mouse_down(p, false, &mut acts);
        assert!(acts.is_empty() && ui.selected == Some(1));
        ui.mouse_down(p, true, &mut acts);
        assert!(matches!(&acts[..], [Act::Play(songs, 1)] if songs.len() == 65 && songs[1].title == "Zöld"));
        // The same caption twice: backwards. The selected song stays selected.
        let caption = middle(ui.places().columns[0]);
        (0..2).for_each(|_| ui.mouse_down(caption, false, &mut acts));
        assert_eq!((titles(&ui)[0], ui.sort, ui.selected), ("Zöld", (0, true), Some(0)));
    }

    #[test]
    fn searching_and_the_way_back() {
        let mut ui = ui();
        let mut acts = vec![];
        "ARVIZ kek".chars().for_each(|c| if c == ' ' { ui.key(Key::Space, &mut acts) } else { ui.typed(&c.to_string()) });
        assert_eq!(titles(&ui), ["Őszi séta", "Zöld"]);
        ui.key(Key::Enter, &mut acts);
        assert!(matches!(&acts[..], [Act::Play(songs, 0)] if songs.len() == 2));
        ui.key(Key::Backspace, &mut acts);
        ui.key(Key::Escape, &mut acts);
        assert_eq!(titles(&ui).len(), 65);

        ui.show(View::Artists);
        assert_eq!(titles(&ui), ["Árvíz", "Mono", "Verges"]);
        ui.key(Key::End, &mut acts);
        ui.key(Key::Enter, &mut acts);
        assert_eq!(titles(&ui), ["Exit", "neon", "Rain"]);
        let art = middle(ui.places().art);
        ui.mouse_down(art, false, &mut acts);
        assert_eq!((titles(&ui).len(), ui.selected, acts.len()), (3, Some(2), 1));
    }

    #[test]
    fn scrolling_stays_inside() {
        let mut ui = ui();
        let mut acts = vec![];
        ui.key(Key::End, &mut acts);
        let most = ui.most_scroll();
        assert!(ui.selected == Some(64) && ui.target == most && most > 0.0);
        ui.wheel(-50.0, &mut acts);
        assert_eq!(ui.target, most);
        while ui.step(Duration::from_millis(10)).is_some() {}
        assert_eq!(ui.scroll, most);
        // The handle, taken and moved to the very top.
        let l = ui.places().list;
        let handle = middle(ui.handle(l).unwrap());
        ui.mouse_down(handle, false, &mut acts);
        ui.mouse_moved((handle.0 - 300.0, 0.0), &mut acts);
        ui.mouse_up((0.0, 0.0), &mut acts);
        assert_eq!((ui.scroll, ui.target), (0.0, 0.0));
        ui.size.1 = 3000.0;
        ui.settle();
        assert!(ui.most_scroll() == 0.0 && ui.handle(ui.places().list).is_none() && acts.is_empty());
    }

    #[test]
    fn the_strip() {
        let mut ui = ui();
        let mut acts = vec![];
        let l = ui.places();
        ui.mouse_down(middle(l.seek), false, &mut acts); // nothing to seek in yet: the window is dragged
        assert!(matches!(acts.pop(), Some(Act::DragWindow)));
        ui.now.track = Some(ui.here.tracks[0].clone());
        ui.now.seconds = 200.0;
        ui.mouse_down(middle(l.seek), false, &mut acts);
        ui.mouse_moved((l.seek.right() + 50.0, 300.0), &mut acts);
        assert!(acts.is_empty());
        ui.mouse_up((0.0, 0.0), &mut acts);
        assert!(matches!(acts.pop(), Some(Act::Seek(at)) if at == 200.0));
        ui.mouse_down((l.volume.x, l.volume.y + 10.0), false, &mut acts);
        ui.mouse_up((0.0, 0.0), &mut acts);
        assert!(matches!(acts.pop(), Some(Act::Volume(v)) if v == 0.0));
        // Closing: only if the button is let go where it was pressed.
        let close = middle(l.window[2].1);
        ui.mouse_down(close, false, &mut acts);
        ui.mouse_up((300.0, 300.0), &mut acts);
        assert!(acts.is_empty());
        ui.mouse_down(close, false, &mut acts);
        ui.mouse_up(close, &mut acts);
        assert!(matches!(acts.pop(), Some(Act::Close)));
    }

    #[test]
    fn the_panel_for_the_sound() {
        let mut ui = ui();
        let mut acts = vec![];
        let button = middle(ui.places().sound);
        ui.mouse_down(button, false, &mut acts);
        ui.mouse_up(button, &mut acts);
        let l = ui.panel();
        assert!(ui.sounding && acts.is_empty());
        // Bass; then the last band up as far as it goes, and flat again with a double click.
        ui.mouse_down(middle(l.presets[1]), false, &mut acts);
        assert!(ui.sound.eq && ui.sound.bands[0] == 6.0);
        ui.mouse_down((middle(l.bands[9]).0, l.bottom), false, &mut acts);
        assert_eq!(ui.sound.bands[9], -12.0);
        ui.mouse_moved((middle(l.bands[0]).0, 0.0), &mut acts); // it stays with the band it began on
        ui.mouse_up((0.0, 0.0), &mut acts);
        assert_eq!((ui.sound.bands[9], ui.sound.bands[0]), (12.0, 6.0));
        ui.mouse_down(middle(l.bands[9]), true, &mut acts);
        assert_eq!(ui.sound.bands[9], 0.0);
        ui.mouse_down((l.seconds.right(), l.seconds.y + 5.0), false, &mut acts);
        ui.mouse_up((0.0, 0.0), &mut acts);
        ui.mouse_down(middle(l.even), false, &mut acts);
        ui.mouse_down(middle(l.fade), false, &mut acts);
        assert!((ui.sound.fade_seconds, ui.sound.even, ui.sound.fade) == (12.0, true, false));
        assert!(acts.len() >= 7 && acts.iter().all(|a| matches!(a, Act::Sound)));
        // A click on the list only closes it.
        acts.clear();
        let p = row(&ui, 1);
        ui.mouse_down(p, false, &mut acts);
        assert!(!ui.sounding && ui.selected.is_none() && acts.is_empty());
    }

    #[test]
    fn nothing_lies_over_another_in_any_size() {
        for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1936.0, 1048.0, 1.0), (1290.0, 720.0, 1.5), (1720.0, 960.0, 2.0)] {
            for ipods in 0..=4 {
                let mut ui = ui();
                (ui.size, ui.scale) = ((w, h), scale);
                ui.set_ipods((0..ipods).map(|i| Arc::new(sample(Path::new(&format!("{i}:/")), 3))).collect());
                ui.show_ipod(0);
                assert_eq!(ui.places().ipods.len().min(3), ipods.min(3));
                let l = ui.places();
                let bar: Vec<Rect> = [l.art].into_iter().chain(l.tabs.first().copied()).chain([l.captions, l.list]).collect();
                assert!(bar.windows(2).all(|p| p[0].bottom() <= p[1].y) && l.tabs.windows(2).all(|p| p[0].right() < p[1].x), "{w} {h} {scale}: {bar:?}");
                assert!(l.tabs.iter().all(|t| t.w >= 96.0 * scale && t.right() <= l.captions.right() && t.bottom() < l.captions.y) && l.tabs.len() == if ipods > 0 { 4 } else { 0 });
                let strip: Vec<Rect> = [l.logo].into_iter().chain(l.buttons.map(|b| b.1)).chain([l.deck, l.sound, l.mute, l.volume]).chain(l.window.map(|b| b.1)).collect();
                assert!(strip.windows(2).all(|p| p[0].right() <= p[1].x + 0.5) && strip.iter().all(|r| r.w > 0.0) && l.deck.w >= 150.0 * scale, "{w} {h} {scale}: {strip:?}");
                let rail: Vec<Rect> = [l.search].into_iter().chain(l.nav).chain(l.ipods.clone()).chain(l.cover).chain([l.rescan]).collect();
                assert!(rail.windows(2).all(|p| p[0].bottom() < p[1].y) && l.rescan.right() < l.folder.x, "{w} {h} {scale}: {rail:?}");
                assert!(l.card.right() < w && l.card.bottom() < h && l.list.h > 100.0 * scale && l.columns[3].right() <= l.list.right() + 0.5);
                assert!(l.art.right() + 80.0 * scale < l.play_all.x);
                let p = ui.panel();
                assert!(p.all.x > 0.0 && p.all.right() < w && p.all.bottom() < h && p.all.y >= l.strip.bottom());
                assert!(p.bands[9].right() <= p.all.right() - 17.0 * scale && p.bands[0].bottom() < p.fade.y && p.even.bottom() < p.all.bottom() - 10.0 * scale);
            }
        }
    }

    #[test]
    fn an_ipod() {
        let mut ui = ui();
        let mut acts = vec![];
        let ipod = |files| Arc::new(sample(Path::new("X:/"), files));
        ui.set_ipods(vec![ipod(4)]);
        assert_eq!((titles(&ui).len(), ui.places().tabs.len()), (65, 0)); // it is there, but not in the way
        ui.mouse_down(middle(ui.places().ipods[0]), false, &mut acts);
        assert_eq!(titles(&ui), ["p0", "p2", "p4", "p1", "p3", "p5"]);
        // Songs without a file are left out, and say so when one wants to hear them.
        ui.mouse_down(row(&ui, 3), true, &mut acts);
        assert!(matches!(&acts[..], [Act::Play(songs, 2)] if songs.len() == 4 && songs[2].title == "p1"));
        acts.clear();
        ui.mouse_down(row(&ui, 5), true, &mut acts);
        assert!(acts.is_empty() && ui.message.as_ref().is_some_and(|m| m.0.contains("p5")));

        // Its playlists: one with a song twice, in its own order.
        ui.mouse_down(middle(ui.places().tabs[3]), false, &mut acts);
        assert_eq!(titles(&ui), ["Party", "Empty"]);
        ui.mouse_down(row(&ui, 0), true, &mut acts);
        assert_eq!((titles(&ui), ui.is_inside()), (vec!["p3", "p0", "p3"], true));
        // Read again meanwhile, with the playlists the other way round and more files.
        let mut other = sample(Path::new("X:/"), 6);
        other.playlists.reverse();
        ui.set_ipods(vec![Arc::new(sample(Path::new("W:/"), 0)), Arc::new(other)]);
        assert_eq!((titles(&ui), ui.on, &ui.view), (vec!["p3", "p0", "p3"], Some(1), &View::Playlist(1)));
        ui.mouse_down(middle(ui.places().art), false, &mut acts);
        assert_eq!((ui.selected, &ui.view), (Some(1), &View::Playlists));
        ui.typed("par");
        ui.key(Key::Enter, &mut acts);
        assert_eq!(titles(&ui).len(), 3);
        // The songs of this computer may change unseen; and when the iPod goes they are back.
        ui.set_tracks(ui.here.tracks[..5].to_vec());
        assert_eq!(titles(&ui).len(), 3);
        ui.set_ipods(vec![]);
        assert_eq!((titles(&ui).len(), &ui.view, ui.on), (5, &View::Songs, None));
        // One with songs only in its folder, which are read a little later: they come into sight by themselves.
        let mut loose = sample(Path::new("X:/"), 0);
        (loose.songs, loose.playlists) = (vec![], vec![]);
        ui.set_ipods(vec![Arc::new(loose.clone())]);
        ui.show_ipod(0);
        assert_eq!(&ui.view, &View::Songs);
        (loose.files, loose.reading) = (ui.here.tracks[..2].to_vec(), Some(9));
        ui.set_ipods(vec![Arc::new(loose.clone())]);
        assert_eq!((titles(&ui).len(), &ui.view, about(&loose).ends_with("reading its folder, 2 of 9  ·  6 files missing")), (2, &View::Files, true));
        ui.open_tab(1);
        ui.set_ipods(vec![Arc::new(loose)]);
        assert_eq!(&ui.view, &View::Albums);
        assert!(acts.is_empty());
        assert_eq!([bytes(0), bytes(999_000_000), bytes(3_999_000_000), bytes(159_800_000_000)], ["0 MB", "999 MB", "4.0 GB", "160 GB"]);
    }

    #[test]
    fn times() {
        assert_eq!([clock(0.0), clock(59.9), clock(600.0), clock(3661.0), clock(-1.0)], ["0:00", "0:59", "10:00", "1:01:01", "0:00"]);
    }
}
