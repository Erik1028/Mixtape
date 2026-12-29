//! What is in the window: where it is, how it looks, and what a click or a key means. It knows no window and no
//! player; what they must do is returned as [`Act`]s.

use crate::care::{Care, Seen};
use crate::change::{Change, Edit, ListName};
use crate::copy::{self, Kind, Order};
use crate::draw::{Align, Canvas, Color, Icon, Rect, Shape, mix, picture, rgb};
use crate::ipod::{Ipod, List};
use crate::library::{Track, fold};
use crate::look::{Look, Style};
use crate::queue::Repeat;
use crate::settings::{OnDiscord, OnPhone, Sound};
use crate::smart::Smart;
use crate::text::{Font, Weight};
use crate::words::{count, dec, either, say, t};
use image::RgbaImage;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

mod carry;
mod choices;
mod chosen;
mod device;
mod dialog;
mod field;
mod files;
pub mod flow;
mod flyout;
mod grid;
mod kit;
mod looks;
mod menu;
pub mod mini;
mod motion;
pub(crate) mod old;
mod pad;
mod pages;
mod photos;
mod pictures;
mod prefs;
mod question;
mod queue;
mod rules;
mod screen;
mod stage;
mod strip;
mod thumbs;
use carry::Carry;
use dialog::Dialog;
pub use flyout::{Flyout, SLEEPS};
use flyout::PRESETS;
use grid::Fly;
use menu::Menu;
use motion::{Motion, Page, Thing, soft};
use question::Question;
use mixtape_core::pictures::Listed;
use photos::Viewer;
use queue::Drag;
use screen::Screen;
pub use stage::Stage;
use strip::Strip;
use thumbs::Thumbs;
pub use pictures::picture_key;
pub use thumbs::{Shown, Wish};

const WHITE: Color = rgb(255, 255, 255);

const ROW: f32 = 28.0;
/// From one star to the next.
const STAR: f32 = 16.0;
/// With covers.
const TALL: f32 = 48.0;
/// The strip at the top, with the buttons and the song.
pub const STRIP: f32 = 78.0;

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    /// What came last, and what is heard most.
    Home,
    /// How much was heard.
    Heard,
    Songs,
    Albums,
    Artists,
    /// One of them, by its key.
    Album(String),
    Artist(String),
    Playlists,
    Playlist(String),
    /// Only on an iPod that shows them.
    Videos,
    Photos,
    /// Only on an iPod: the songs in its "Music" folder, and what it is itself.
    Files,
    Device,
}

/// The pages of this computer, as they stand in the rail.
const NAV: [View; 6] = [View::Home, View::Songs, View::Albums, View::Artists, View::Playlists, View::Heard];
const PLAYLISTS: usize = 4;

/// What must be painted again.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Dirty {
    No,
    /// The picture of a video.
    Picture,
    /// The bars over the song's picture.
    Art,
    Strip,
    All,
}

/// Whose playlists or songs: this computer's, or those of the iPod there.
pub type Place = Option<PathBuf>;

/// Songs in one place: this computer's, or an iPod's.
#[derive(Default)]
struct Shelf {
    tracks: Vec<Arc<Track>>,
    /// Songs, albums, artists.
    counts: [usize; 3],
    /// One of them was played.
    is_heard: bool,
}

impl Shelf {
    fn new(tracks: Vec<Arc<Track>>) -> Shelf {
        let named = |albums: bool| groups(&tracks, albums).iter().filter(|g| !g.key.is_empty()).count();
        let counts = [tracks.len(), named(true), named(false)];
        let is_heard = tracks.iter().any(|t| t.plays > 0);
        Shelf { tracks, counts, is_heard }
    }
}

/// An album, an artist or a playlist in a list.
#[derive(Clone)]
pub struct Group {
    key: String,
    name: String,
    second: String,
    songs: usize,
    seconds: f64,
    /// Of an album, if its songs say it.
    year: u32,
    /// When the last of its songs came, in seconds since 1970.
    added: i64,
    /// One that has its picture.
    art: Option<Arc<Track>>,
}

enum Rows {
    Songs(Vec<Arc<Track>>),
    Groups(Vec<Group>),
    Photos(Vec<Listed>),
    Home(Vec<pages::Part>),
    Heard(pages::Heard),
    Device(device::Device),
}

impl Rows {
    fn len(&self) -> usize {
        match self {
            Rows::Songs(s) => s.len(),
            Rows::Groups(g) => g.len(),
            Rows::Photos(p) => p.len(),
            Rows::Home(_) | Rows::Heard(_) | Rows::Device(_) => 0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Act {
    Play(Vec<Arc<Track>>, usize),
    /// The picture of the video that is there, once more.
    Film,
    /// The whole list, in any order.
    PlayShuffled(Vec<Arc<Track>>),
    /// Heard after the present song: before those that wait already, or after them.
    Queue(Vec<Arc<Track>>, bool),
    /// The same, before the how manyth of those that wait.
    QueueAt(Vec<Arc<Track>>, usize),
    /// Nothing waits any more; or one of those that wait doesn't; or it comes to another place among them.
    QueueClear,
    QueueDrop(usize),
    QueueMove(usize, usize),
    /// Hear one now: of those that wait, or of what comes after them.
    QueuePlay(usize, bool),
    /// The queue at the side was opened or closed.
    Side,
    /// Pause in so many minutes, or never.
    Sleep(u32),
    /// The words of the song that plays are to be seen: look for them. Or for others, or these are the ones.
    /// Look for the words of the song that plays; or once more, by the menu.
    Words(bool),
    WordsOthers,
    WordsChoose(String),
    /// They come so many seconds later than they say.
    WordsShift(f64),
    /// Whether they may be looked for on the internet has changed.
    Online,
    /// The same for covers, or what Discord is told.
    Internet,
    /// Whether a phone may come in has changed; or it is to need another key.
    Phone,
    NewLink,
    /// Other pictures for playlists: keep them.
    Pictures,
    /// "hu" or "en".
    Language(&'static str),
    /// The small window instead of the big one, or the other way.
    Mini,
    /// Rows are high or low now.
    Look,
    /// Choose the program that converts songs; show the folder of the settings.
    Converter,
    Data,
    /// Show the file in its folder.
    Reveal(PathBuf),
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
    /// These too are music folders; this one isn't any more.
    AddFolders(Vec<PathBuf>),
    LeaveOut(PathBuf),
    /// Read these files and folders: they are to go to this iPod.
    Read(PathBuf, Vec<PathBuf>),
    Rescan,
    /// These songs onto the iPod there.
    Copy(PathBuf, Order),
    /// These songs of the iPod there into this folder.
    Fetch(PathBuf, PathBuf, Order),
    /// Photos or videos for the iPod there: files are chosen, or all that is in a folder; and these are they.
    ChooseMore(PathBuf, Kind, bool),
    AddMore(PathBuf, Kind, Vec<PathBuf>),
    /// Covers or lyrics for the songs on the iPod there.
    Renew(PathBuf, Kind),
    StopCopying,
    Eject(PathBuf),
    /// Something for that iPod that takes a while; what comes of it is for [`Ui::told`].
    Care(PathBuf, Care),
    /// Its drive in the Explorer; and a text file that says what it is.
    Explore(PathBuf),
    Report(PathBuf),
    /// So many stars for a song of this computer.
    Rate(Arc<Track>, u8),
    /// To a playlist, or to what an iPod says of its songs.
    Change(Place, Change),
    /// Text for the clipboard.
    Clip(String),
    DragWindow,
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hit {
    #[default]
    None,
    /// The strip where there is nothing else: the window hangs on it.
    Strip,
    /// A menu of the old look.
    Top(u8),
    Shuffle,
    Previous,
    Play,
    Next,
    Repeat,
    Seek,
    /// The picture of the song that plays.
    Art,
    Lyrics,
    Queue,
    Wand,
    /// The song that plays: to a playlist, and how many stars it gets.
    AddPlaying,
    Stars(u8),
    Sound,
    Mute,
    Volume,
    Settings,
    Mini,
    Minimize,
    Maximize,
    Close,
    /// What opens under a button: where there is nothing, and what is on it.
    Panel,
    EqOn,
    Preset(u8),
    Band(u8),
    FadeOn,
    FadeSeconds,
    EvenOn,
    MonoOn,
    /// Lyrics may be looked for on the internet.
    WordsOn,
    /// The settings: where there is nothing, their pages, and what is on these besides what is elsewhere, too.
    Prefs,
    PrefsPage(u8),
    /// Backgrounds, accents, and all colors side by side.
    Ground(u8),
    Accent(u8),
    Hues,
    /// The looks: modern, of Windows 95, cyber; and the old one's 256 colors.
    Style(u8),
    Coarse,
    PrefsClose,
    Covers,
    FindCovers,
    OnDiscord,
    DiscordId,
    DiscordCover,
    OnPhone,
    NewLink,
    /// One of the drawn pictures; the first one is none.
    Picture(u8),
    /// 0 is English, 1 Hungarian.
    Language(u8),
    Sharp,
    TakesWords,
    Converter,
    Data,
    /// Cover Flow: its button on the strip, that of a page, and what is on it.
    Flows,
    OpenFlow,
    Flow,
    FlowMode(u8),
    FlowPlaying,
    FlowClose,
    /// On the stage: where there is nothing, a line, and its buttons.
    Stage,
    StageClose,
    StageMore,
    Word(u16),
    Shift(u8),
    Sleep(u8),
    /// The queue: what is next or what was, empty it, and its songs: they were wished for (and the cross to take one
    /// out), they just come, or they were heard.
    QueueTab(u8),
    QueueClear,
    QueueDrop(u16),
    Waits(u16),
    Comes(u16),
    Heard(u16),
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
    /// Copy what is in the list to the iPod, or from it to this computer; or eject the one that is shown.
    ToIpod,
    ToHere,
    Eject,
    NewList,
    /// A large photo: where there is nothing, to the one before or after it, and away with it.
    Viewer,
    ViewerStep(bool),
    ViewerClose,
    /// A video: its picture, over the whole screen and back, and away with it.
    Screen,
    ScreenFull,
    ScreenClose,
    /// Those of the smart playlist that is shown; in their dialog: all or any, the order, one more, and of the how
    /// manyth what it is about, how it compares, and away with it.
    Rules,
    AllOrAny,
    RuleSort,
    RuleAdd,
    RuleField(u8),
    RuleIs(u8),
    RuleOut(u8),
    /// Covers or rows.
    Look,
    /// The question before copying: where there is nothing, only the selected, all, none.
    Question,
    CopyOne,
    CopyAll,
    Cancel,
    /// In a question about several things: one of them, what it is about, and away with it.
    Choice(u16),
    ChoiceMore(u16),
    ChoiceOut(u16),
    /// In other questions: a line to write in, one of five stars, "do it", and something else first.
    Field(u8),
    Star(u8),
    Go,
    Other,
    StopCopying,
    /// The menu of the right button: an item, and where nothing can be chosen.
    Menu(u16),
    MenuEdge,
    Column(u8),
    Row(usize),
    /// On a page that is no list: the how manyth thing.
    Spot(u16),
    /// On the playing card: the artist, the album, and how long the song is.
    ToArtist,
    ToAlbum,
    Time,
    /// The bar for several songs: a button, and where there is none.
    Bar(u8),
    BarRoom,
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
    Menu,
    Tab,
    Delete,
    /// F2.
    Edit,
    /// Over the whole screen, and back.
    Full,
    All,
    Copy,
    Cut,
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

/// What is being copied now.
#[derive(Default)]
pub struct Progress {
    pub kind: Kind,
    /// The iPod's name; None if it goes to this computer.
    pub to: Option<String>,
    /// The iPod, either way.
    pub root: PathBuf,
    /// Of so many; 0 as long as nobody knows. And so much of the one that is on its way, up to 1.
    pub done: usize,
    pub of: usize,
    pub part: f32,
    pub title: String,
    pub stopping: bool,
}

struct Places {
    rail: Rect,
    search: Rect,
    nav: [Rect; 6],
    /// As many as there is room for, which is two at least.
    ipods: Vec<Rect>,
    cover: Option<Rect>,
    rescan: Rect,
    folder: Rect,
    card: Rect,
    art: Rect,
    tabs: Vec<Rect>,
    /// They say how many there are.
    with_numbers: bool,
    play_all: Rect,
    shuffle_all: Rect,
    /// "To iPod" or "eject", if one of them is there.
    third: Option<(Hit, Rect)>,
    /// "To PC", left of "eject".
    to_here: Option<Rect>,
    new_list: Option<Rect>,
    /// Of a smart playlist, left of all the other buttons.
    rules: Option<Rect>,
    look: Option<Rect>,
    /// Cover Flow, left of all the others.
    flow: Option<Rect>,
    /// The way back, left of the picture.
    back: Option<Rect>,
    /// How far the copying is, under the list.
    copying: Option<Rect>,
    stop: Rect,
    captions: Rect,
    list: Rect,
    /// Title, artist, album, time; and where there is room for them, stars and plays, left of the time.
    columns: [Rect; 6],
    /// The queue at the right.
    side: Option<Rect>,
}

pub struct Ui {
    pub scale: f32,
    pub size: (f32, f32),
    pub maximized: bool,
    pub now: Now,
    pub sound: Sound,
    /// What is open under a button of the strip.
    pub flyout: Option<Flyout>,
    /// The queue stands at the right, if the window is wide.
    pub side: bool,
    /// Songs that were wished for, some that come after them, and those that were heard, the last one first.
    pub waiting: Vec<Arc<Track>>,
    pub coming: Vec<Arc<Track>>,
    pub heard: Vec<Arc<Track>>,
    /// It shows those that were heard.
    past: bool,
    queue_scroll: (f32, f32),
    drag: Option<Drag>,
    /// After so many minutes it pauses, and when that is.
    pub sleeps: Option<(u32, Instant)>,
    /// This page of the settings is open.
    pub prefs: Option<u8>,
    /// It is the small window.
    mini: bool,
    /// High rows, with covers.
    pub tall: bool,
    /// Albums and artists are cards.
    pub cards: bool,
    flies: Option<Fly>,
    /// How much is left of a song, not how long it is.
    pub left: bool,
    /// Where artist, album and time of the playing song were painted.
    links: [Rect; 3],
    /// The selected card was come to by keys: it has to be seen which one it is.
    keyed: bool,
    /// How far the list was scrolled that the present page was opened from.
    came_from: f32,
    /// The page that it was opened from, if that isn't the list it is in.
    opened_on: Option<(Option<usize>, View)>,
    /// The day for which the start page was made.
    made_on: i64,
    /// The lyrics are open.
    pub stage: Option<Stage>,
    flow: Option<flow::Flow>,
    /// A photo is seen large.
    viewer: Option<Viewer>,
    /// A video plays.
    screen: Option<Screen>,
    /// Songs, albums or artists.
    pub flow_mode: u8,
    /// They may be looked for on the internet.
    pub online: bool,
    /// Those covers, too; and what Discord is told.
    pub finds_covers: bool,
    pub discord: OnDiscord,
    pub discord_is: crate::discord::State,
    /// The names of the background and the accent, and what follows from them.
    pub colors: [String; 2],
    /// Things may move: Windows says so.
    moves: bool,
    /// The pictures that are there were made for 256 colors.
    finish: bool,
    pub look: Look,
    motion: Motion,
    leaving: Option<Page>,
    /// How strong the tones are, and how far the bars have swayed.
    bars: [f32; 4],
    phase: f32,
    thumbs: RefCell<Thumbs>,
    question: Option<Question>,
    dialog: Option<Dialog>,
    /// Notes that are being written, though nobody waits for them: one comes back if that fails.
    aside: Vec<(PathBuf, Care, Box<Dialog>)>,
    /// Those that weren't written. They come back as soon as nothing else is asked.
    unwritten: Vec<Box<Dialog>>,
    menu: Option<Menu>,
    /// These keys are held.
    pub shift: bool,
    pub control: bool,
    pub copying: Option<Progress>,
    /// The iPods whose lists are being changed.
    pub changing: Vec<PathBuf>,
    /// The smart playlists that are known, of whatever iPod.
    pub smarts: Vec<Smart>,
    /// Songs that an iPod doesn't know can be converted.
    pub can_convert: bool,
    /// With this.
    pub converter: Option<PathBuf>,
    /// Videos are made 640 by 480 for an iPod, not 320 by 240.
    pub sharp: bool,
    /// Songs that go to an iPod bring their words along.
    pub takes_words: bool,
    pub phone: OnPhone,
    /// Where this computer is in the home's network, and why the phone can't come in; and whether its code was used up
    /// since the page was opened.
    pub phone_at: Option<std::net::Ipv4Addr>,
    pub phone_trouble: Option<String>,
    pub phone_used: bool,
    /// Where the settings are.
    pub data: PathBuf,
    here: Shelf,
    /// The playlists of this computer.
    lists: Vec<List>,
    ipods: Vec<(Arc<Ipod>, Shelf)>,
    /// The iPod that was looked at last.
    chosen: PathBuf,
    /// Which of the iPods is shown; None is this computer.
    on: Option<usize>,
    view: View,
    rows: Rows,
    pub sort: (u8, bool),
    /// Which drawn pictures playlists have.
    pub list_pictures: BTreeMap<String, u32>,
    /// That of the playlist that is open.
    pictured: Option<Arc<Track>>,
    query: String,
    typing: bool,
    selected: Option<usize>,
    /// All that are selected, if they are several songs; `selected` is one of them. And where a range begins.
    several: BTreeSet<usize>,
    anchor: Option<usize>,
    /// Where the bar for them and its buttons were painted.
    bar_spots: RefCell<Vec<(u8, Rect)>>,
    /// The names of the menus in the old look, as they were last painted.
    tops: [Rect; 5],
    /// Songs that are dragged, or may be soon.
    carry: Option<Carry>,
    /// Files of another program are held over the window.
    files_over: bool,
    /// What is being written to iPods, the first first.
    waits: Vec<carry::Wait>,
    /// The selected row is on its way out of the list.
    taken: bool,
    /// The buttons over which light goes in the Cyber look, as they were painted last.
    marks: RefCell<HashSet<Hit>>,
    /// So long the list stays where it is, though it has become shorter.
    rests: Option<Instant>,
    /// Of the cards.
    top: Option<grid::Top>,
    /// Songs that were dropped for an iPod, until there is room for the question.
    files_read: Vec<(PathBuf, Vec<Arc<Track>>)>,
    scroll: f32,
    target: f32,
    pub hover: Hit,
    /// The star under the mouse: in which row, and the how manyth.
    over_star: Option<(usize, u8)>,
    held: Hit,
    /// The button under the mouse while its left button is down.
    pressed: Hit,
    /// Where the mouse rests, and since when. A button that was clicked says nothing more.
    tip: (Hit, Option<Instant>),
    mouse: (f32, f32),
    /// Where in the scrollbar's handle it was taken.
    grip: f32,
    seeking: Option<f64>,
    pub cover: Option<RgbaImage>,
    pictures: Option<(Pixmap, Pixmap)>,
    /// Those of the song before, while they go.
    old_pictures: Option<(Pixmap, Pixmap)>,
    covers: u64,
    logo: RgbaImage,
    logo_picture: Option<Pixmap>,
    /// Files read so far, of how many.
    pub scanning: Option<(usize, usize)>,
    /// The music folders. What comes from an iPod goes into the first one.
    pub folders: Vec<PathBuf>,
    message: Option<(String, Instant)>,
}

/// What the songs that name none are under.
const NO_ALBUM: &str = "Unknown album";
const NO_ARTIST: &str = "Unknown artist";

pub fn album_key(t: &Track) -> String {
    key_of_album(&t.album, &t.album_artist)
}

pub fn key_of_album(name: &str, artist: &str) -> String {
    format!("{}\u{1}{}", fold(name), fold(artist))
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s < 3600 { format!("{}:{:02}", s / 60, s % 60) } else { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
}

fn groups(tracks: &[Arc<Track>], albums: bool) -> Vec<Group> {
    let mut all: BTreeMap<String, (Group, Vec<&str>)> = BTreeMap::new();
    let no_name = t(if albums { NO_ALBUM } else { NO_ARTIST });
    for t in tracks {
        let (name, second, key) = if albums { (&t.album, &t.album_artist, album_key(t)) } else { (&t.album_artist, &t.album, fold(&t.album_artist)) };
        // Those that name none are together, whoever sings them.
        let key = if name.is_empty() { String::new() } else { key };
        let new = || {
            let (name, second) = if name.is_empty() { (no_name.into(), String::new()) } else { (name.clone(), second.clone()) };
            Group { key: key.clone(), name, second, songs: 0, seconds: 0.0, year: 0, added: 0, art: Some(t.clone()) }
        };
        let (g, seen) = all.entry(key.clone()).or_insert_with(|| (new(), vec![]));
        g.songs += 1;
        g.year = if g.year == 0 && albums { t.year() } else { g.year };
        g.seconds += t.seconds;
        g.added = g.added.max(t.added);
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
    let nameless = all.remove("");
    all.into_values().chain(nameless).map(named).collect()
}

/// 1 GB is 1000 MB, as on the iPod's box.
fn bytes(n: u64) -> String {
    let gb = n as f64 / 1e9;
    if gb >= 99.95 { dec(gb, 0) + " GB" } else if gb >= 1.0 { dec(gb, 1) + " GB" } else { dec(gb * 1000.0, 0) + " MB" }
}

impl Ui {
    pub fn new(scale: f32, size: (f32, f32), sort: (u8, bool)) -> Ui {
        let look = Look::new("Midnight", "Blue");
        Ui {
            list_pictures: BTreeMap::new(),
            pictured: None,
            colors: ["Midnight".into(), "Blue".into()], moves: false, finish: true, look, scale, size, maximized: false, now: Now::default(), sound: Sound::default(), flyout: None, side: false, waiting: vec![], coming: vec![], heard: vec![], past: false, queue_scroll: (0.0, 0.0), drag: None, sleeps: None, prefs: None, mini: false, tall: false, cards: false, flies: None, left: false, links: Default::default(), keyed: false, came_from: 0.0, opened_on: None, made_on: 0, stage: None, flow: None, viewer: None, screen: None, flow_mode: 1, online: true, finds_covers: true, discord: OnDiscord::default(), discord_is: Default::default(), motion: Motion::new(), leaving: None, bars: [0.0; 4], phase: 0.0, thumbs: RefCell::default(), question: None, dialog: None, aside: vec![], unwritten: vec![], menu: None, shift: false, control: false, copying: None, changing: vec![], smarts: vec![], can_convert: false, converter: None, sharp: false, takes_words: true, phone: OnPhone::default(), phone_at: None, phone_trouble: None, phone_used: false, data: PathBuf::new(), here: Shelf::default(), lists: vec![], ipods: vec![], chosen: PathBuf::new(), on: None, view: View::Songs, rows: Rows::Songs(vec![]), sort,
            query: String::new(), typing: false, selected: None, several: BTreeSet::new(), anchor: None, bar_spots: RefCell::default(), tops: Default::default(), carry: None, files_over: false, waits: vec![], taken: false, marks: RefCell::default(), rests: None, top: None, files_read: vec![], scroll: 0.0, target: 0.0, hover: Hit::None, over_star: None, held: Hit::None, pressed: Hit::None, tip: (Hit::None, None), mouse: (0.0, 0.0), grip: 0.0, seeking: None,
            cover: None, pictures: None, old_pictures: None, covers: 0, logo: strip::logo(look.accent), logo_picture: None, scanning: None, folders: vec![], message: None,
        }
    }

    // ---- what is shown ----

    pub fn set_tracks(&mut self, tracks: Vec<Arc<Track>>) {
        self.here = Shelf::new(tracks);
        if self.scanning.is_none() {
            self.thumbs.borrow_mut().look_again();
        }
        if self.on.is_none() {
            self.refill(true);
        }
        self.renew_flow(self.flow_mode);
    }

    /// The playlists of this computer.
    pub fn set_lists(&mut self, lists: Vec<List>) {
        self.lists = lists;
        if self.on.is_none() {
            self.find_list();
            self.refill(true);
        }
    }

    /// The same songs, but something else is known of them.
    pub fn renew(&mut self, songs: &HashMap<&Path, &Arc<Track>>) {
        let rows = if let Rows::Songs(rows) = &mut self.rows { Some(rows) } else { None };
        for t in self.here.tracks.iter_mut().chain(self.lists.iter_mut().flat_map(|l| &mut l.songs)).chain(rows.into_iter().flatten()) {
            if let Some(new) = songs.get(t.path.as_path()) {
                *t = Arc::clone(new);
            }
        }
        if self.on.is_none() && (self.is_page() || self.is_sorted() && self.sort.0 > 3) {
            self.refill(true);
        }
    }

    /// The one that is shown may be gone; or, on an iPod, the last song of the album or artist.
    fn find_list(&mut self) {
        let gone = match &self.view {
            View::Playlist(key) => self.list(key).is_none(),
            view @ (View::Album(_) | View::Artist(_)) => self.on.is_some() && self.songs_in(view).is_empty(),
            _ => false,
        };
        if gone {
            self.view = self.tab();
            self.choose(None);
        }
    }

    /// The playlists of what is shown: this computer's or the iPod's.
    fn lists(&self) -> &[List] {
        self.ipod().map_or(&self.lists, |i| &i.playlists)
    }

    fn list(&self, key: &str) -> Option<&List> {
        self.lists().iter().find(|l| l.key() == key)
    }

    /// Whose they are.
    fn place(&self) -> Place {
        self.ipod().map(|i| i.root.clone())
    }

    /// The iPods that are connected now.
    pub fn set_ipods(&mut self, ipods: Vec<Arc<Ipod>>) {
        // What was asked was about how it was then; that there is a little more or less room now doesn't matter.
        if let Some(mut q) = self.question.take() && let Some(same) = ipods.iter().find(|i| i.lists_the_same(&q.ipod)) {
            q.ipod = same.clone();
            self.question = Some(q);
        }
        let shown = self.on.map(|i| self.ipods[i].0.clone());
        let carried = self.carried_from();
        self.waits.retain(|w| w.is_open(&ipods));
        let mut before = std::mem::take(&mut self.ipods);
        let shelf = |ipod: Arc<Ipod>| match before.iter().position(|(b, _)| Arc::ptr_eq(b, &ipod)) {
            Some(i) => before.swap_remove(i),
            None => {
                let shelf = Shelf::new(ipod.songs.clone());
                (ipod, shelf)
            }
        };
        self.ipods = ipods.into_iter().map(shelf).collect();
        self.thumbs.borrow_mut().look_again();
        self.renew_flow(self.flow_mode);
        self.leaving = None;
        self.check_carry(carried);
        self.check_dialog();
        self.hover = Hit::None;
        let Some(shown) = shown else {
            self.opened_on.take_if(|o| o.0.is_some());
            if self.view == View::Home {
                self.refill(true);
            }
            return;
        };
        self.on = self.ipods.iter().position(|(i, _)| i.root == shown.root);
        // The page that an album was opened from is on the same iPod, or here.
        if let Some((Some(on), _)) = &mut self.opened_on && let Some(i) = self.on {
            *on = i;
        }
        self.find_list();
        let Some((ipod, _)) = self.on.map(|i| &self.ipods[i]) else { return self.show(View::Songs) };
        let (none, first) = (ipod.songs.is_empty(), shown.files.is_empty() && !ipod.files.is_empty());
        let tabs = self.tabs();
        self.opened_on.take_if(|o| o.0.is_some() && !tabs.contains(&o.1));
        if !tabs.contains(&self.tab()) {
            self.view = View::Songs;
        } else if none && first && self.view == View::Songs {
            self.view = View::Files; // the only ones there are, and they have just been read
        }
        self.refill(true);
    }

    /// Songs, albums or artists that can be looked through by their covers.
    fn has_covers(&self) -> bool {
        self.rows.len() > 0 && matches!(self.view, View::Songs | View::Albums | View::Artists | View::Album(_) | View::Artist(_) | View::Playlist(_)) && !self.shelf().tracks.is_empty()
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
        let more = [(View::Playlists, ipod.playlists.is_empty() && ipod.refuses.is_some()), (View::Videos, !ipod.shows_videos), (View::Photos, ipod.photos.is_none() && ipod.no_photos.is_none()), (View::Files, ipod.files.is_empty()), (View::Heard, !self.shelf().is_heard), (View::Device, false)];
        [View::Songs, View::Albums, View::Artists].into_iter().chain(more.into_iter().filter(|m| !m.1).map(|m| m.0)).collect()
    }

    /// What it is called and how wide that is, how many there are, and how wide that is.
    fn tab_text(&self, view: &View) -> (&'static str, f32, Option<usize>, f32) {
        let (counts, ipod) = (self.shelf().counts, self.ipod());
        let (name, wide, n) = match view {
            View::Songs => (t("Songs"), 35.0, Some(counts[0])),
            View::Albums => (t("Albums"), either(42.0, 53.0), Some(counts[1])),
            View::Artists => (t("Artists"), either(39.0, 47.0), Some(counts[2])),
            View::Playlists => (t("Playlists\u{4}tab"), either(49.0, 35.0), Some(ipod.map_or(0, |i| i.playlists.len()))),
            View::Videos => (t("Videos"), either(41.0, 42.0), Some(ipod.map_or(0, |i| i.videos.len()))),
            View::Photos => (t("Photos"), either(40.0, 35.0), Some(ipod.and_then(|i| i.photos.as_ref()).map_or(0, |a| a.list.len()))),
            View::Heard => (t("Listening"), either(53.0, 55.0), None),
            View::Device => ("iPod", 27.0, None),
            _ => (t("Folder\u{4}tab"), either(39.0, 43.0), Some(ipod.map_or(0, |i| i.files.len()))),
        };
        (name, wide, n, n.map_or(0.0, |n| 6.0 + 7.4 * n.to_string().len() as f32))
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
        self.covers += 1;
        self.old_pictures = self.pictures.take().filter(|_| !self.motion.calm);
        self.cover = cover;
        self.look = self.look.tinted(self.cover.as_ref());
    }

    pub fn say(&mut self, message: String) {
        self.message = Some((message, Instant::now().max(self.motion.clock)));
    }

    /// The songs as listed under "All songs".
    pub fn all_songs(&self) -> Vec<Arc<Track>> {
        self.sorted(self.here.tracks.clone())
    }

    /// A few other songs of the same album.
    pub fn album_of(&self, track: &Track) -> Vec<Arc<Track>> {
        let shelf = self.home_of(track).map_or(&self.here, |i| &self.ipods[i].1);
        let same = |t: &&Arc<Track>| t.album == track.album && t.album_artist == track.album_artist && t.path != track.path && !t.gone;
        shelf.tracks.iter().filter(same).filter(|_| !track.album.is_empty()).take(6).cloned().collect()
    }

    /// What is shown.
    pub fn page(&self) -> (Option<usize>, View) {
        (self.on, self.view.clone())
    }

    /// One of the lists of this computer.
    pub fn show(&mut self, view: View) {
        self.turn_to(None, view, false);
    }

    pub fn show_ipod(&mut self, i: usize) {
        if i < self.ipods.len() {
            let ipod = &self.ipods[i].0;
            self.chosen = ipod.root.clone();
            let view = if ipod.songs.is_empty() && !ipod.files.is_empty() { View::Files } else { View::Songs };
            self.turn_to(Some(i), view, false);
        }
    }

    pub fn open_tab(&mut self, i: u8) {
        if let Some(view) = self.tabs().get(i as usize) {
            self.turn(view.clone());
        }
    }

    pub fn open_page(&mut self, view: View) {
        if self.tabs().contains(&view) {
            self.turn(view);
        }
    }

    /// The iPod that is shown.
    pub fn root(&self) -> Option<PathBuf> {
        self.ipod().map(|i| i.root.clone())
    }

    fn turn(&mut self, view: View) {
        self.turn_to(self.on, view, false);
    }

    fn turn_to(&mut self, on: Option<usize>, view: View, back: bool) {
        self.close_stage();
        self.close_flow();
        self.close_viewer();
        self.close_screen();
        self.leave(on, &view, back);
        (self.on, self.view, self.flies, self.opened_on) = (on, view, None, None);
        if self.is_page() {
            self.query.clear();
            self.typing = false;
        }
        self.refill(false);
    }

    pub fn sorted(&self, mut songs: Vec<Arc<Track>>) -> Vec<Arc<Track>> {
        let (column, backwards) = self.sort;
        if column > 3 {
            // The highest first; those that are equal as in the other lists.
            let n = |t: &Track| if column == 4 { self.stars_of(t) as u32 } else { t.plays };
            songs.sort_by_cached_key(|t| (if backwards { u32::MAX - n(t) } else { n(t) }, fold(&t.artist), fold(&t.album), t.place, fold(&t.title)));
            return songs;
        }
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

    /// In another language now: what keeps texts is made again.
    pub fn respoken(&mut self) {
        (self.menu, self.flyout) = (None, None);
        self.refill(true);
        self.recolor_flow();
    }

    /// Build the list again; `stay` where it is, with the same row selected.
    fn refill(&mut self, stay: bool) {
        let held = self.held_names().filter(|_| stay);
        let many = self.rows.len();
        let selected = self.selected.and_then(|i| self.name_of(i).map(|name| (i, name)));
        let rows = if stay && !self.several.is_empty() { self.chosen_rows() } else { vec![] };
        let several = self.names(&rows);
        let first = rows.first().copied();
        let words: Vec<String> = fold(&self.query).split_whitespace().map(String::from).collect();
        let found = |s: &str| words.iter().all(|w| s.contains(w.as_str()));
        self.rows = match &self.view {
            View::Home => {
                self.made_on = crate::days::day(crate::days::now());
                Rows::Home(self.make_home())
            }
            View::Heard => Rows::Heard(self.make_heard()),
            View::Device => Rows::Device(self.make_device()),
            View::Songs => Rows::Songs(self.sorted(self.shelf().tracks.iter().filter(|t| found(&t.words)).cloned().collect())),
            view @ (View::Album(_) | View::Artist(_) | View::Playlist(_)) => Rows::Songs(self.songs_in(view).into_iter().filter(|t| found(&t.words)).collect()),
            View::Files => Rows::Songs(self.sorted(self.ipod().map_or(vec![], |d| d.files.iter().filter(|t| found(&t.words)).cloned().collect()))),
            View::Videos => {
                let mut videos: Vec<_> = self.ipod().map_or(vec![], |d| d.videos.iter().filter(|t| found(&t.words)).cloned().collect());
                videos.sort_by_cached_key(|t| fold(&t.title));
                Rows::Songs(videos)
            }
            // They have no names; but the day may be known.
            View::Photos => {
                let day = |l: &Listed| l.taken.map(|unix| fold(&self.day_of_photo(unix))).unwrap_or_default();
                Rows::Photos(self.ipod().and_then(|i| i.photos.as_ref()).map_or(vec![], |a| a.list.iter().filter(|l| words.is_empty() || found(&day(l))).copied().collect()))
            }
            View::Playlists => {
                let place = self.place();
                let lost = |l: &List| match self.smart(&place, l.pid) {
                    Some(smart) => smart.said(),
                    None if l.lost > 0 => say!("{} not found", l.lost),
                    None => String::new(),
                };
                let group = |l: &List| Group { key: l.key(), name: l.name.clone(), second: lost(l), year: 0, added: 0, songs: l.songs.len(), seconds: l.songs.iter().map(|t| t.seconds).sum(), art: self.picture_of(l).or_else(|| l.songs.iter().find(|t| !t.gone).cloned()) };
                Rows::Groups(self.lists().iter().filter(|l| found(&fold(&l.name))).map(group).collect())
            }
            v => Rows::Groups(groups(&self.shelf().tracks, *v == View::Albums).into_iter().filter(|g| found(&fold(&format!("{} {}", g.name, g.second)))).collect()),
        };
        self.pictured = match &self.view {
            View::Playlist(key) => self.list(key).and_then(|l| self.picture_of(l)),
            _ => None,
        };
        self.take_again(held);
        if stay && self.taken && self.rows.len() < many {
            self.choose(self.selected.map(|i| i.min(self.rows.len().wrapping_sub(1))).filter(|i| *i < self.rows.len()));
            self.target = self.target.min(self.most_scroll());
            self.scroll = self.scroll.min(self.most_scroll());
        } else if stay && !several.is_empty() {
            let now: BTreeSet<usize> = self.find_again(&several).into_iter().flatten().collect();
            let at = rows.iter().position(|i| Some(*i) == self.selected).and_then(|n| self.find_again(&several[n..=n])[0]);
            // All were taken out: what is at their place now.
            let at = at.or(now.first().copied()).or(first.map(|i| i.min(self.rows.len().wrapping_sub(1)))).filter(|i| *i < self.rows.len());
            self.choose(at);
            if now.len() > 1 {
                self.several = now;
            }
            self.target = self.target.min(self.most_scroll());
            self.scroll = self.scroll.min(self.most_scroll());
        } else if stay {
            // The same row; or where the same thing is now; or, where something can be taken out, what has taken its place.
            self.selected = selected.and_then(|(i, name)| {
                let is = |i: &usize| self.name_of(*i).as_ref() == Some(&name);
                let next = (self.on.is_some() || matches!(self.view, View::Playlists | View::Playlist(_))).then(|| i.min(self.rows.len().wrapping_sub(1)));
                Some(i).filter(is).or_else(|| (0..self.rows.len()).find(is)).or(next.filter(|i| *i < self.rows.len()))
            });
            self.anchor = self.selected;
            self.target = self.target.min(self.most_scroll());
            self.scroll = self.scroll.min(self.most_scroll());
        } else {
            self.choose(None);
            (self.scroll, self.target) = (0.0, 0.0);
        }
        // The large one is a selected one.
        if self.has_viewer() && (self.view != View::Photos || self.selected.is_none()) {
            self.close_viewer();
        }
    }

    /// "Jul 19, 2024".
    pub(super) fn day_of_photo(&self, unix: i64) -> String {
        crate::days::said(crate::days::day(unix), crate::days::day(crate::days::now()))
    }

    /// What a row is known by.
    fn name_of(&self, i: usize) -> Option<PathBuf> {
        match &self.rows {
            Rows::Songs(s) => s.get(i).map(|t| t.path.clone()),
            Rows::Groups(g) => g.get(i).map(|g| g.key.clone().into()),
            Rows::Photos(p) => p.get(i).map(chosen::name_of_photo),
            _ => None,
        }
    }

    /// The songs of an album, an artist or a playlist, in their order.
    fn songs_in(&self, view: &View) -> Vec<Arc<Track>> {
        self.songs_on(self.on, view)
    }

    fn songs_on(&self, on: Option<usize>, view: &View) -> Vec<Arc<Track>> {
        let songs = |keep: &dyn Fn(&Track) -> bool| on.map_or(&self.here, |i| &self.ipods[i].1).tracks.iter().filter(|t| keep(t)).cloned().collect::<Vec<_>>();
        match view {
            View::Album(key) => {
                let mut songs = songs(&|t| if key.is_empty() { t.album.is_empty() } else { album_key(t) == *key });
                songs.sort_by_cached_key(|t| (t.place, fold(&t.title)));
                songs
            }
            View::Artist(key) => {
                let mut songs = songs(&|t| fold(&t.album_artist) == *key);
                songs.sort_by_cached_key(|t| (fold(&t.album), t.place, fold(&t.title)));
                songs
            }
            // As it was put together.
            View::Playlist(key) => self.list(key).map_or(vec![], |l| self.as_it_will_be(l.pid, l.songs.clone())),
            _ => vec![],
        }
    }

    /// What a row of the present list of albums, artists or playlists opens.
    fn inside(&self, key: &str) -> View {
        match self.view {
            View::Albums => View::Album(key.into()),
            View::Playlists => View::Playlist(key.into()),
            _ => View::Artist(key.into()),
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        let by = scale / self.scale;
        let first = self.scroll / self.row_height();
        self.scale = scale;
        self.came_from *= by;
        if !self.is_grid() {
            self.scroll = first * self.row_height();
            self.target = self.scroll;
        }
        (self.pictures, self.old_pictures, self.logo_picture) = (None, None, None);
        self.measure_dialogs();
        self.close_menu();
        self.settle();
    }

    /// Letters are as wide as their font: those of the lines that can be written in are looked at again.
    fn measure_dialogs(&mut self) {
        self.dialog.iter_mut().for_each(Dialog::measure);
        self.aside.iter_mut().map(|a| &mut a.2).chain(&mut self.unwritten).for_each(|d| d.measure());
    }

    /// The window has another size: stay inside the list. The big picture may have another place, too.
    pub fn settle(&mut self) {
        self.keep_place();
        self.target = self.target.clamp(0.0, self.most_scroll());
        self.scroll = self.target;
        self.queue_scroll.1 = self.queue_scroll.1.min(self.most_queue_scroll());
        self.queue_scroll.0 = self.queue_scroll.1;
    }

    // ---- where things are ----

    fn places(&self) -> Places {
        let s = |v: f32| (v * self.scale).round();
        let (w, h) = self.size;
        let m = s(14.0);
        let old = self.look.is_classic();
        let (m, top, low) = if old { (s(4.0), self.above(), self.status().h + s(3.0)) } else { (m, self.above(), m) };
        let rail = Rect::new(m, top, s(222.0), h - top - low);
        let inside = rail.inset(s(12.0), s(12.0));
        let search = Rect::new(inside.x, inside.y, inside.w, s(34.0));
        // The rows come nearer to each other for the picture of the song; if it has no room even so, for as many iPods as can be.
        let need = |row: f32, gap: f32, ipods: usize| 42.0 + 6.0 * row + gap + if ipods > 0 { gap + ipods as f32 * row } else { 0.0 };
        let fit = |room: f32, ipods: usize, row: f32, gap: f32| {
            let (least, most) = (need(row, gap, ipods), need(34.0, 42.0, ipods));
            let part = ((room / self.scale - least) / (most - least)).min(1.0);
            (part >= 0.0).then(|| (((row + (34.0 - row) * part) * self.scale).floor(), ((gap + (42.0 - gap) * part) * self.scale).floor()))
        };
        let (row, gap) = fit(inside.h - inside.w - s(56.0), self.ipods.len(), 30.0, 32.0).or_else(|| (0..=self.ipods.len()).rev().find_map(|n| fit(inside.h - s(34.0), n, 26.0, 26.0))).unwrap_or((s(26.0), s(26.0)));
        let rail_row = |y: f32| Rect::new(inside.x, y, inside.w, row - s(4.0));
        let home = rail_row(search.bottom() + s(8.0));
        let nav = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|i| if i == 0.0 { home } else { rail_row(home.bottom() + gap + (i - 1.0) * row) });
        let half = (inside.w - s(8.0)) / 2.0;
        let ipod = |i: usize| rail_row(nav[5].bottom() + gap + i as f32 * row);
        let rescan = Rect::new(inside.x, inside.bottom() - s(30.0), half.floor(), s(30.0));
        let folder = Rect::new(inside.right() - half.floor(), rescan.y, half.floor(), s(30.0));
        let cover = Rect::new(inside.x, rescan.y - s(12.0) - inside.w, inside.w, inside.w);
        let ipods: Vec<Rect> = (0..self.ipods.len()).map(ipod).take_while(|r| r.bottom() < rescan.y).collect();
        let cover = (cover.y > ipods.last().unwrap_or(&nav[5]).bottom() + s(13.0)).then_some(cover);
        let (search, nav, ipods, cover, rescan, folder) = if old {
            let t = self.tree(rail);
            (t.search, t.nav, t.ipods, t.cover, t.rescan, t.folder)
        } else {
            (search, nav, ipods, cover, rescan, folder)
        };

        // It comes in from the right, and the list makes room for it.
        let aside = (s(320.0) + m) * self.motion.at(Thing::Side, self.has_side() as u8 as f32);
        let side = (aside > 0.0).then(|| Rect::new((w - aside).round(), rail.y, s(320.0), rail.h));
        let card = Rect::new(rail.right() + m, rail.y, (w - rail.right() - 2.0 * m - aside).round(), rail.h);
        let back = self.is_inside().then(|| Rect::new(card.x + s(14.0), card.y + s(10.0), s(30.0), s(42.0)));
        let art = Rect::new(back.map_or(card.x + s(20.0), |b| b.right() + s(6.0)), card.y + s(10.0), s(42.0), s(42.0));
        let button = |n: f32| Rect::new(card.right() - s(20.0) - n * s(96.0) - (n - 1.0) * s(10.0), card.y + s(15.0), s(96.0), s(32.0));
        let wider = if self.is_no_music() { s(22.0) } else { 0.0 };
        let new_list = (self.view == View::Playlists || self.is_no_music()).then(|| button(1.0)).map(|r| Rect::new(r.x - wider, r.y, r.w + wider, r.h));
        let look = self.can_be_grid().then(|| Rect::new(card.right() - s(20.0) - s(36.0), card.y + s(15.0), s(36.0), s(32.0)));
        let third = match self.on {
            Some(_) => Some((Hit::Eject, Rect::new(new_list.filter(|_| self.is_no_music()).unwrap_or(button(2.0)).x - s(46.0), card.y + s(15.0), s(36.0), s(32.0)))),
            None => (!self.ipods.is_empty() && self.rows.len() > 0).then(|| (Hit::ToIpod, button(if self.has_play() { 3.0 } else { 2.0 }))),
        };
        // Left of the small button there is room for it.
        let third = third.map(|(hit, r)| (hit, look.filter(|_| hit == Hit::ToIpod).map_or(r, |l| Rect::new(l.x - s(10.0) - r.w, r.y, r.w, r.h))));
        // Without its text where the window is small: how full the iPod is says more.
        let to_here = third.filter(|(hit, _)| *hit == Hit::Eject && self.rows.len() > 0 && !self.is_no_music()).map(|(_, r)| {
            let wide = if card.w >= s(700.0) { s(96.0) } else { s(36.0) };
            Rect::new(r.x - s(10.0) - wide, r.y, wide, r.h)
        });
        let rules = to_here.or(third.map(|t| t.1)).filter(|_| self.smart_here().is_some()).map(|r| Rect::new(r.x - s(46.0), r.y, s(36.0), r.h));
        // On a narrow card the name of an iPod needs the room more.
        let flow = (self.has_covers() && (self.on.is_none() || card.w >= s(760.0))).then(|| {
            let first = if self.has_play() { button(2.0) } else { new_list.or(look).unwrap_or(button(1.0)) };
            let left = [rules, to_here, third.map(|t| t.1)].into_iter().flatten().map(|r| r.x).fold(first.x, f32::min);
            Rect::new(left - s(46.0), card.y + s(15.0), s(36.0), s(32.0))
        });
        let tabs: Vec<_> = self.tabs().iter().map(|v| self.tab_text(v)).collect();
        let line = Rect::new(card.x + s(16.0), card.y + s(62.0), card.w - s(32.0), if tabs.is_empty() { 0.0 } else { s(36.0) });
        // As wide as their texts, and a little more if there is room, also for how full it is. The numbers go first.
        let (names, numbers): (f32, f32) = (tabs.iter().map(|t| t.1 + 24.0).sum(), tabs.iter().map(|t| t.3).sum());
        let (room, n) = (line.w / self.scale, tabs.len() as f32);
        let with_numbers = names + numbers <= room;
        let spare = room - names - if with_numbers { numbers } else { 0.0 };
        let more = (if spare > 146.0 { spare - 146.0 } else { spare } / n.max(1.0)).clamp(-6.0, 26.0);
        let mut x = line.x;
        let tabs = tabs.iter().map(|t| {
            let wide = s(t.1 + 24.0 + if with_numbers { t.3 } else { 0.0 } + more);
            x += wide;
            Rect::new(x - wide, line.y, wide - s(4.0), s(30.0))
        });
        let tabs = tabs.collect();
        let captions = Rect::new(line.x, line.bottom(), line.w, if self.is_grid() || self.is_page() { 0.0 } else { s(34.0) });
        let list = Rect::new(captions.x, captions.bottom(), captions.w, card.bottom() - s(if self.copying.is_some() { 62.0 } else { 10.0 }) - if self.has_bar() { s(chosen::ROOM) } else { 0.0 } - captions.bottom());
        // In the old look they lie in a field of their own, with a scrollbar in it.
        let (captions, list) = if old {
            let low = card.bottom() - s(if self.copying.is_some() { 60.0 } else { 3.0 }) - if self.has_bar() { s(chosen::ROOM) } else { 0.0 };
            let edge = 2.0 * self.scale.floor().max(1.0);
            let field = Rect::new(card.x + s(2.0), line.bottom(), card.w - s(4.0), low - line.bottom()).inset(edge, edge);
            let captions = Rect::new(field.x, field.y, field.w - s(old::BAR), if captions.h > 0.0 { s(26.0) } else { 0.0 });
            (captions, Rect::new(captions.x, captions.bottom(), captions.w, field.bottom() - captions.bottom()))
        } else {
            (captions, list)
        };
        let copying = self.copying.as_ref().map(|_| Rect::new(card.x + s(16.0), card.bottom() - s(54.0), card.w - s(32.0), s(44.0)));
        let stop = Rect::new(card.right() - s(96.0), card.bottom() - s(47.0), s(74.0), s(30.0));
        let lead = s(if self.tall { 58.0 } else { 34.0 });
        // Files in an iPod's folder are in no list that could say this of them.
        let more = self.has_play() && self.view != View::Files;
        let (stars, plays) = (if more && captions.w >= s(600.0) { s(96.0) } else { 0.0 }, if more && captions.w >= s(690.0) { s(either(60.0, 82.0)) } else { 0.0 });
        let room = captions.w - lead - s(16.0) - s(64.0) - stars - plays;
        let mut x = captions.x + lead;
        let [title, artist, album, stars, plays, time] = [(room * 0.38).floor(), (room * 0.27).floor(), (room * 0.35).floor(), stars, plays, s(64.0)].map(|w| {
            let r = Rect::new(x, captions.y, w, captions.h);
            x += w;
            r
        });
        let columns = [title, artist, album, time, stars, plays];
        Places { rail, search, nav, ipods, cover, rescan, folder, card, art, tabs, play_all: button(2.0), shuffle_all: button(1.0), third, to_here, new_list, rules, look, flow, with_numbers, back, copying, stop, captions, list, columns, side }
    }

    fn row_height(&self) -> f32 {
        (if self.tall { TALL } else { ROW } * self.scale).round()
    }

    /// How high all of the list is.
    fn content(&self, list: Rect) -> f32 {
        if self.is_page() { self.laid_out(list).1 } else if self.is_grid() { self.grid_height(list) } else { self.rows.len() as f32 * self.row_height() }
    }

    fn most_scroll(&self) -> f32 {
        let list = self.places().list;
        (self.content(list) - list.h).max(0.0)
    }

    /// Where a row or a card is now.
    fn spot(&self, list: Rect, i: usize) -> Rect {
        if self.is_grid() {
            return self.card(list, i);
        }
        let h = self.row_height();
        Rect::new(list.x, (list.y + i as f32 * h - self.scroll).round(), list.w, h)
    }

    fn row_at(&self, list: Rect, p: (f32, f32)) -> Option<usize> {
        if !list.has(p) {
            return None;
        }
        if self.is_grid() {
            return self.card_at(list, p);
        }
        Some(((p.1 - list.y + self.scroll) / self.row_height()) as usize).filter(|i| *i < self.rows.len())
    }

    /// Those that can be seen now, or a part of them.
    fn seen(&self, list: Rect) -> std::ops::Range<usize> {
        let (high, across) = if self.is_grid() { let g = self.grid(list); (g.down, g.columns) } else { (self.row_height(), 1) };
        // Above the first cards there is a little room.
        let first = ((self.scroll / high) as usize * across).saturating_sub(if across > 1 { across } else { 0 });
        let many = ((list.h / high) as usize + if across > 1 { 3 } else { 2 }) * across;
        first.min(self.rows.len())..(first + many).min(self.rows.len())
    }

    /// The scrollbar's handle, if there is more than fits.
    fn handle(&self, list: Rect) -> Option<Rect> {
        let all = self.content(list);
        let s = self.scale;
        if self.look.is_classic() {
            let track = self.track(list);
            let long = (track.h * list.h / all).max(10.0 * s).round();
            return (all > list.h && track.h > long).then(|| Rect::new(list.right(), (track.y + (track.h - long) * self.scroll / self.most_scroll()).round(), old::BAR * s, long));
        }
        let long = (list.h * list.h / all).max(36.0 * s);
        (all > list.h).then(|| Rect::new(list.right() + 3.0 * s, list.y + (list.h - long) * self.scroll / self.most_scroll(), 7.0 * s, long))
    }

    fn hit(&self, p: (f32, f32)) -> Hit {
        if self.mini {
            return self.mini_hit(p);
        }
        let l = self.places();
        let s = self.scale;
        if let Some(menu) = &self.menu {
            return self.menu_hit(menu, p).unwrap_or(Hit::None);
        }
        // The strip works all the same, as far as it can be seen.
        let on_strip = p.1 < self.above();
        if let Some(d) = &self.dialog && let Some(hit) = self.dialog_hit(d, p).or((!on_strip).then_some(Hit::None)) {
            return hit;
        }
        if let Some(hit) = self.prefs.and_then(|page| self.prefs_hit(page, p).or((!on_strip).then_some(Hit::None))) {
            return hit;
        }
        if let Some(q) = &self.question {
            let a = self.asked(q);
            return match () {
                () if a.cancel.has(p) || self.close_box(a.all).has(p) => Hit::Cancel,
                () if a.every.has(p) => Hit::CopyAll,
                () if a.one.is_some_and(|r| r.has(p)) => Hit::CopyOne,
                () if a.all.has(p) => Hit::Question,
                () => Hit::None,
            };
        }
        if let Some(hit) = self.flyout.and_then(|f| self.flyout_hit(f, p)) {
            return hit;
        }
        if on_strip {
            return self.strip_hit(p);
        }
        if self.has_screen() {
            return self.screen_hit(p);
        }
        if self.has_viewer() {
            return self.viewer_hit(p);
        }
        if l.rail.has(p) {
            let clear = Rect::new(l.search.right() - l.search.h, l.search.y, l.search.h, l.search.h);
            return match () {
                () if clear.has(p) && !self.query.is_empty() => Hit::ClearSearch,
                () if l.search.has(p) => Hit::Search,
                () if l.rescan.has(p) => Hit::Rescan,
                () if l.folder.has(p) => Hit::Folder,
                () => {
                    let of = |all: &[Rect]| all.iter().position(|r| r.has(p)).map(|i| i as u8);
                    of(&l.nav).map(Hit::Nav).or_else(|| of(&l.ipods).map(Hit::Ipod)).unwrap_or(Hit::None)
                }
            };
        }
        if let Some(side) = l.side.filter(|r| r.has(p)) {
            return self.queue_hit(side, p);
        }
        if !l.card.has(p) {
            return Hit::None;
        }
        if self.has_stage() && !l.copying.is_some_and(|r| r.has(p)) {
            return self.stage_hit(p);
        }
        if self.has_flow() && !l.copying.is_some_and(|r| r.has(p)) {
            return self.flow_hit(p);
        }
        if let Some(i) = l.tabs.iter().position(|r| r.has(p)) {
            return Hit::Tab(i as u8);
        }
        if let Some((hit, _)) = l.third.filter(|(_, r)| r.has(p)) {
            return hit;
        }
        if l.to_here.is_some_and(|r| r.has(p)) {
            return Hit::ToHere;
        }
        if l.new_list.is_some_and(|r| r.has(p)) {
            return Hit::NewList;
        }
        if l.rules.is_some_and(|r| r.has(p)) {
            return Hit::Rules;
        }
        if l.look.is_some_and(|r| r.has(p)) {
            return Hit::Look;
        }
        if l.flow.is_some_and(|r| r.has(p)) {
            return Hit::OpenFlow;
        }
        if l.copying.is_some_and(|r| r.has(p)) {
            return if l.stop.has(p) { Hit::StopCopying } else { Hit::None };
        }
        if let Some(hit) = self.bar_hit(p) {
            return hit;
        }
        let songs = self.has_play() && matches!(&self.rows, Rows::Songs(s) if s.iter().any(|t| !t.gone));
        if l.play_all.has(p) && songs {
            return Hit::PlayAll;
        }
        if l.shuffle_all.has(p) && songs {
            return Hit::ShuffleAll;
        }
        if l.back.is_some_and(|b| b.has(p) || l.art.has(p)) {
            return Hit::Back;
        }
        if l.captions.has(p) && self.is_sorted() && songs {
            let heads = if self.look.is_classic() { self.heads(&l) } else { l.columns.into_iter().enumerate().collect() };
            return heads.iter().find(|(_, r)| r.has(p)).map_or(Hit::None, |(i, _)| Hit::Column(*i as u8));
        }
        if self.handle(l.list).is_some() && p.0 >= l.list.right() - 2.0 * s && p.1 >= l.list.y {
            return Hit::Scrollbar;
        }
        if self.is_page() {
            return self.spot_at(l.list, p).map_or(Hit::None, |i| Hit::Spot(i as u16));
        }
        self.row_at(l.list, p).map_or(Hit::None, Hit::Row)
    }

    /// In an album, an artist or a playlist: there is a way back.
    fn is_inside(&self) -> bool {
        self.view != self.tab()
    }

    /// All that is in the list can be played one after the other.
    fn has_play(&self) -> bool {
        matches!(self.rows, Rows::Songs(_)) && self.view != View::Videos
    }

    /// What is under a card opens by one click; of photos several can be chosen first.
    fn opens_by_click(&self) -> bool {
        self.is_grid() && self.view != View::Photos
    }

    /// The captions sort the list.
    fn is_sorted(&self) -> bool {
        matches!(self.view, View::Songs | View::Files)
    }

    // ---- the mouse ----

    /// True if something looks different now.
    pub fn mouse_moved(&mut self, p: (f32, f32), acts: &mut Vec<Act>) -> bool {
        if self.mouse != p {
            self.stir();
        }
        self.mouse = p;
        if self.held != Hit::None {
            return self.dragged(p, acts);
        }
        // Another name in the row of menus: that one opens.
        if let Some(open) = self.menu.as_ref().and_then(|m| m.top) && let Some(i) = self.top_at(p).filter(|i| *i != open) {
            self.open_top(i);
            return true;
        }
        let was = (self.hover, self.over_star);
        self.look_under(p);
        was != (self.hover, self.over_star)
    }

    fn look_under(&mut self, p: (f32, f32)) {
        self.hover = self.hit(p);
        self.over_star = if matches!(self.hover, Hit::Row(_)) { self.star_at(p) } else { None };
    }

    /// The star at this place: in which row, and the how manyth.
    fn star_at(&self, p: (f32, f32)) -> Option<(usize, u8)> {
        let l = self.places();
        let n = (p.0 - l.columns[4].x) / (STAR * self.scale);
        let i = self.row_at(l.list, p).filter(|_| l.columns[4].w > 0.0 && (0.0..5.0).contains(&n))?;
        Some((i, n as u8 + 1))
    }

    /// Also those that are still being written to an iPod.
    pub fn stars_of(&self, t: &Track) -> u8 {
        if t.more.is_some() { self.stars_soon(t).unwrap_or(t.stars) } else { t.stars }
    }

    /// The same star again: none.
    fn rate(&mut self, song: Arc<Track>, n: u8, acts: &mut Vec<Act>) {
        let n = if self.stars_of(&song) == n { 0 } else { n };
        match self.home_of(&song).map(|i| self.ipods[i].0.root.clone()) {
            None => acts.push(Act::Rate(song, n)),
            Some(root) if song.more.is_some() && self.may_change(&Some(root.clone())) => acts.push(Act::Change(Some(root), Change::Edit(vec![song], Edit { stars: Some(n), ..Edit::default() }))),
            Some(_) => {}
        }
    }

    pub fn mouse_left(&mut self) -> bool {
        if self.held != Hit::None {
            return false;
        }
        self.mouse = (-1.0, -1.0);
        std::mem::take(&mut self.hover) != Hit::None
    }

    fn dragged(&mut self, p: (f32, f32), acts: &mut Vec<Act>) -> bool {
        let l = self.places();
        match self.held {
            Hit::Seek => {
                let line = self.strip().seek;
                self.seeking = Some(((p.0 - line.x) / line.w).clamp(0.0, 1.0) as f64 * self.now.seconds);
            }
            Hit::Volume => acts.extend(self.strip().volume.map(|line| Act::Volume(((p.0 - line.x) / line.w).clamp(0.0, 1.0)))),
            Hit::Waits(_) => self.drag_queue(p),
            Hit::Row(_) => return self.drag_songs(p),
            Hit::Scrollbar => {
                if let Some(handle) = self.handle(l.list) {
                    let track = self.track(l.list);
                    let part = (p.1 - self.grip - track.y) / (track.h - handle.h);
                    self.scroll = part.clamp(0.0, 1.0) * self.most_scroll();
                    self.target = self.scroll;
                }
            }
            Hit::Band(i) => {
                let panel = self.equalizer();
                let part = 1.0 - ((p.1 - panel.top) / (panel.bottom - panel.top)).clamp(0.0, 1.0);
                // Half decibels, and flat is easy to find.
                let db = ((part * 24.0 - 12.0) * 2.0).round() / 2.0;
                self.set_band(i, if db.abs() < 0.6 { 0.0 } else { db }, acts);
            }
            Hit::FadeSeconds => {
                let line = self.wand().seconds;
                self.set_fade(1.0 + (p.0 - line.x) / line.w * 11.0, acts);
            }
            Hit::Hues => self.drag_hue(p.0, acts),
            Hit::Flow => self.drag_flow(p),
            Hit::Field(i) => self.drag_field(i as usize, p),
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
        if self.menu.is_some() {
            return self.click_menu(p, acts);
        }
        if let Some(i) = self.top_at(p) {
            return self.open_top(i);
        }
        let hit = self.hit(p);
        self.hover = hit;
        self.pressed = if matches!(hit, Hit::Strip | Hit::Row(_)) { Hit::None } else { hit };
        self.tip = (hit, None);
        self.keyed = false;
        if self.dialog.is_some() && (!Ui::is_on_strip(hit) || Ui::opens(hit)) {
            return self.click_dialog(p, double, acts);
        }
        if self.question.is_some() {
            match hit {
                Hit::CopyAll => self.answer(false, acts),
                Hit::CopyOne => self.answer(true, acts),
                Hit::Question => {}
                _ => self.question = None,
            }
            self.hover = self.hit(p);
            return;
        }
        if self.prefs.is_some() {
            if hit == Hit::Hues {
                self.held = hit;
                self.dragged(p, acts);
                return;
            }
            if !Ui::is_on_strip(hit) {
                self.click_prefs(hit, acts);
                self.hover = self.hit(p);
                return;
            }
            if Ui::opens(hit) || hit == Hit::Art {
                self.prefs = None;
                if hit == Hit::Settings {
                    return;
                }
            }
        }
        // Beside what is open: a click closes it and does nothing else, except on the strip.
        if self.flyout.is_some_and(|f| self.flyout_hit(f, p).is_none()) && !Ui::is_on_strip(hit) {
            self.flyout = None;
            self.hover = self.hit(p);
            return;
        }
        self.typing = matches!(hit, Hit::Search | Hit::ClearSearch) || self.typing && matches!(hit, Hit::Strip);
        self.click(hit, p, double, acts);
    }

    /// What a click there does. A menu may want the same.
    pub(super) fn click(&mut self, hit: Hit, p: (f32, f32), double: bool, acts: &mut Vec<Act>) {
        match hit {
            Hit::Top(i) => self.open_top(i),
            Hit::Sound => self.open_flyout(Flyout::Sound),
            Hit::Wand => self.open_flyout(Flyout::Wand),
            // It can't be seen beside these.
            Hit::Lyrics | Hit::Flows | Hit::OpenFlow if self.has_screen() => {
                self.close_screen();
                self.click(hit, p, double, acts);
            }
            Hit::Queue if self.is_wide() && self.has_screen() => {
                self.close_screen();
                self.click(hit, p, double, acts);
            }
            Hit::Screen | Hit::ScreenFull | Hit::ScreenClose => self.click_screen(hit, double, acts),
            Hit::Queue if self.is_wide() => {
                self.flyout = None;
                self.side = !self.side;
                (self.queue_scroll, self.past) = ((0.0, 0.0), false);
                acts.push(Act::Side);
            }
            Hit::Queue => self.open_flyout(Flyout::Queue),
            Hit::AddPlaying => {
                let r = self.strip().tool(hit);
                self.flyout = None;
                if let Some(song) = self.now.track.clone() {
                    self.menu_of_lists((r.x, r.bottom() + 4.0 * self.scale), false, vec![song]);
                }
            }
            Hit::Stars(n) => {
                if let Some(song) = self.now.track.clone() {
                    self.rate(song, n, acts);
                }
            }
            Hit::Art if self.mini => acts.push(Act::Mini),
            Hit::Art if self.has_screen() => drop(self.close_screen()),
            Hit::Art if self.now.track.as_ref().is_some_and(|t| t.film) => acts.push(Act::Film),
            Hit::Lyrics | Hit::Art => self.open_stage(acts),
            Hit::Flows | Hit::OpenFlow => self.open_flow(),
            Hit::Flow | Hit::FlowMode(_) | Hit::FlowPlaying | Hit::FlowClose => self.click_flow(hit, p, double, acts),
            Hit::ToArtist | Hit::ToAlbum => {
                self.flyout = None;
                self.go_to_playing(hit == Hit::ToAlbum);
            }
            Hit::Time => {
                self.left = !self.left;
                acts.push(Act::Look);
            }
            Hit::Settings => self.open_prefs(),
            Hit::Mini => acts.push(Act::Mini),
            Hit::Prefs | Hit::PrefsPage(_) | Hit::Ground(_) | Hit::Accent(_) | Hit::Hues | Hit::Style(_) | Hit::Coarse | Hit::PrefsClose | Hit::Covers | Hit::Converter | Hit::Data | Hit::FindCovers | Hit::OnDiscord | Hit::DiscordId | Hit::DiscordCover | Hit::Sharp | Hit::TakesWords | Hit::OnPhone | Hit::NewLink | Hit::Language(_) | Hit::Picture(_) => {}
            Hit::Panel => {}
            Hit::Stage | Hit::StageClose | Hit::StageMore | Hit::Word(_) | Hit::Shift(_) | Hit::WordsOn => self.click_stage(hit, acts),
            Hit::QueueTab(_) | Hit::QueueClear | Hit::QueueDrop(_) | Hit::Waits(_) | Hit::Comes(_) | Hit::Heard(_) => self.click_queue(hit, double, p, acts),
            Hit::Sleep(i) => acts.push(Act::Sleep(SLEEPS[i as usize])),
            Hit::MonoOn => {
                self.sound.mono = !self.sound.mono;
                acts.push(Act::Sound);
            }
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
                let track = self.track(list);
                if p.1 < track.y || p.1 >= track.bottom() {
                    // An arrow of the old look: one row.
                    let by = if self.is_grid() || self.is_page() { 60.0 * self.scale } else { self.row_height() };
                    self.target = (self.target + if p.1 < track.y { -by } else { by }).clamp(0.0, self.most_scroll());
                } else if let Some(handle) = self.handle(list) {
                    // Beside the handle: it comes to the mouse.
                    self.grip = if p.1 >= handle.y && p.1 < handle.bottom() { p.1 - handle.y } else { handle.h / 2.0 };
                    self.held = hit;
                    self.dragged(p, acts);
                }
            }
            // It opens when the button is let go on it.
            Hit::Row(i) if self.opens_by_click() => {
                self.choose(Some(i));
                self.take(i, p, false);
            }
            Hit::Row(_) if let Some((i, n)) = self.star_at(p).filter(|_| !self.shift && !self.control) => {
                if let Rows::Songs(songs) = &self.rows && !double && let Some(song) = songs.get(i).cloned() {
                    self.rate(song, n, acts);
                }
            }
            Hit::Row(i) => {
                // The list may have changed since the first half of a double click: it was meant for the row that is selected.
                let now = Instant::now().max(self.motion.clock);
                let i = if double && self.rests.is_some_and(|until| until > now) { self.selected.unwrap_or(i) } else { i };
                self.rests = Some(now + Duration::from_millis(500));
                let many = self.can_be_several();
                // One of several may be the one they are dragged by: they stay selected until the button is let go.
                let waits = !double && !self.shift && !self.control && self.several.contains(&i);
                match () {
                    () if many && self.shift => self.choose_to(i, self.control),
                    () if many && self.control => self.choose_too(i),
                    () if waits => {}
                    () => self.choose(Some(i)),
                }
                if double {
                    self.open(i, acts);
                } else if self.is_chosen(i) {
                    self.take(i, p, waits);
                }
            }
            Hit::Bar(which) => self.click_bar(which, acts),
            Hit::BarRoom => {}
            Hit::Strip => acts.push(if !double { Act::DragWindow } else if self.mini { Act::Mini } else { Act::Maximize }),
            Hit::Shuffle => acts.push(Act::Shuffle),
            Hit::Previous => acts.push(Act::Step(false)),
            Hit::Next => acts.push(Act::Step(true)),
            Hit::Play => self.play_or_pause(acts),
            Hit::Repeat => acts.push(Act::Repeat),
            Hit::Mute => acts.push(Act::Mute),
            Hit::ClearSearch => {
                self.close_flow();
                self.query.clear();
                self.refill(false);
            }
            Hit::Nav(i) => self.show(NAV[i as usize].clone()),
            // It opens when the button is let go.
            Hit::Spot(_) => self.held = if double { Hit::None } else { hit },
            Hit::Ipod(i) => self.show_ipod(i as usize),
            Hit::Tab(i) => self.open_tab(i),
            Hit::Back => self.back(),
            Hit::Rescan => acts.push(Act::Rescan),
            Hit::Folder => self.click_folder(self.places().folder, true, acts),
            Hit::PlayAll => acts.push(Act::Play(self.there(), 0)),
            Hit::ShuffleAll => acts.push(Act::PlayShuffled(self.there())),
            Hit::ToIpod => self.ask(),
            Hit::ToHere => self.ask_home(),
            Hit::Viewer if double => drop(self.close_viewer()),
            Hit::Viewer => {}
            Hit::ViewerStep(on) => self.step_viewer(if on { 1 } else { -1 }),
            Hit::ViewerClose => drop(self.close_viewer()),
            Hit::NewList if self.on.is_some() => {
                let r = self.places().new_list.unwrap_or_default();
                let at = (r.x, r.bottom() + 6.0 * self.scale);
                if self.is_no_music() { self.menu_of_more(at) } else { self.menu_of_new(at) }
            }
            Hit::NewList => self.ask_new_list(self.place(), vec![]),
            Hit::Rules => self.edit_rules(),
            Hit::Look => self.change_look(acts),
            Hit::Eject => {
                if let Some(root) = self.ipod().map(|i| i.root.clone()) {
                    self.eject(root, acts);
                }
            }
            Hit::StopCopying => {
                if let Some(copying) = &mut self.copying {
                    copying.stopping = true;
                    acts.push(Act::StopCopying);
                }
            }
            Hit::Question | Hit::CopyOne | Hit::CopyAll | Hit::Cancel | Hit::Field(_) | Hit::Star(_) | Hit::Go | Hit::Other | Hit::Menu(_) | Hit::MenuEdge => {}
            Hit::AllOrAny | Hit::RuleSort | Hit::RuleAdd | Hit::RuleField(_) | Hit::RuleIs(_) | Hit::RuleOut(_) => {}
            Hit::Choice(_) | Hit::ChoiceMore(_) | Hit::ChoiceOut(_) => {}
            Hit::Column(i) => {
                // Of stars and plays the most come first.
                self.sort = (i, if self.sort.0 == i { !self.sort.1 } else { i > 3 });
                self.refill(true);
            }
            // These wait until the button is let go, still there.
            Hit::Minimize | Hit::Maximize | Hit::Close => self.held = hit,
            // What is typed there is looked for in the list, which has to be seen then.
            Hit::Search => self.close_flow(),
            Hit::None => {}
        }
    }

    fn is_on_strip(hit: Hit) -> bool {
        matches!(hit, Hit::Strip | Hit::Shuffle | Hit::Previous | Hit::Play | Hit::Next | Hit::Repeat | Hit::Seek | Hit::Time | Hit::Art | Hit::Volume | Hit::Mute | Hit::AddPlaying | Hit::Stars(_) | Hit::Minimize | Hit::Maximize | Hit::Close) || Ui::opens(hit)
    }

    /// Something else comes to be seen.
    fn opens(hit: Hit) -> bool {
        matches!(hit, Hit::Lyrics | Hit::Flows | Hit::Queue | Hit::Wand | Hit::Sound | Hit::Settings | Hit::Mini | Hit::ToArtist | Hit::ToAlbum)
    }

    fn open_flyout(&mut self, flyout: Flyout) {
        self.flyout = Some(flyout).filter(|f| self.flyout != Some(*f));
        (self.queue_scroll, self.past) = ((0.0, 0.0), false);
    }

    /// Something lies over the window that may reach over the strip, too: then that can't be painted alone.
    pub fn is_covered(&self) -> bool {
        self.is_dimmed() || self.is_tipped() || self.motion.moves(Thing::Tip)
    }

    /// The song's picture may be under something.
    pub fn is_dimmed(&self) -> bool {
        self.files_over || self.is_carrying() || self.menu.is_some() || self.is_asking()
    }

    /// Something is open that waits for an answer.
    pub fn is_asking(&self) -> bool {
        self.dialog.is_some() || self.question.is_some() || self.prefs.is_some()
    }

    /// Letters go into a line of a question.
    pub fn is_writing(&self) -> bool {
        self.dialog.is_some() && self.menu.is_none()
    }

    /// Enter is a letter like any other there.
    pub fn is_in_text(&self) -> bool {
        self.is_writing() && !self.control && self.dialog.as_ref().is_some_and(|d| d.pad.is_some() && d.focus == d.lines.len())
    }

    /// Nothing else can be done with this iPod now: songs are copied to it or from it.
    fn is_copied(&self, root: &Path) -> Option<String> {
        let copying = self.copying.as_ref().filter(|c| c.root == root)?;
        Some(match (copying.kind, copying.to.is_some()) {
            (Kind::Songs, true) => t("Songs are still being copied to it"),
            (Kind::Songs, false) => t("Songs are still being copied from it"),
            (Kind::Films, _) => t("Videos are still being copied to it"),
            (Kind::Photos, _) => t("Photos are still being copied to it"),
            (Kind::Covers, _) => t("Its songs are still getting their covers"),
            (Kind::Words, _) => t("Its songs are still getting their lyrics"),
        }.into())
    }

    /// Nor can it be taken away, or get another list, while its own is being written.
    fn is_written(&self, root: &Path) -> Option<String> {
        self.is_copied(root).or_else(|| self.changing.iter().any(|c| c == root).then(|| t("Its list is still being written").into()))
    }

    fn eject(&mut self, root: PathBuf, acts: &mut Vec<Act>) {
        match self.is_written(&root) {
            Some(why) => self.say(why),
            None => acts.push(Act::Eject(root)),
        }
    }

    pub fn mouse_up(&mut self, p: (f32, f32), acts: &mut Vec<Act>) {
        let held = std::mem::take(&mut self.held);
        self.pressed = Hit::None;
        self.drop_queue(acts);
        if held == Hit::Flow {
            self.drop_flow(p, acts);
        }
        let carried = self.is_carrying();
        self.drop_songs(acts);
        if let Some(at) = self.seeking.take() {
            self.now.at = at;
            acts.push(Act::Seek(at));
        }
        self.hover = self.hit(p);
        // The list may have changed under the mouse since a card was pressed: it is the pressed one that opens.
        if self.hover == held || matches!(held, Hit::Row(_)) {
            match held {
                Hit::Minimize => acts.push(Act::Minimize),
                Hit::Maximize => acts.push(Act::Maximize),
                // The big one comes back; the music goes on.
                Hit::Close => acts.push(if self.mini { Act::Mini } else { Act::Close }),
                Hit::Row(i) if self.opens_by_click() && !carried => {
                    self.open(i, acts);
                    self.hover = self.hit(p);
                }
                Hit::Spot(i) => {
                    self.click_spot(i as usize, acts);
                    self.hover = self.hit(p);
                }
                _ => {}
            }
        }
    }

    /// Up is positive, in steps of the wheel.
    pub fn wheel(&mut self, steps: f32, acts: &mut Vec<Act>) {
        if self.menu.is_some() {
            self.scroll_menu(steps);
        } else if self.is_asking() && !matches!(self.hover, Hit::Volume | Hit::Mute) {
            // Not the list under it.
            self.scroll_rules(steps);
            self.scroll_choices(steps);
        } else if let Hit::Band(i) = self.hover {
            self.set_band(i, self.sound.bands[i as usize] + steps * 0.5, acts);
        } else if self.hover == Hit::FadeSeconds {
            self.set_fade(self.sound.fade_seconds + steps.signum(), acts);
        } else if matches!(self.flyout, Some(f) if self.panel(f).has(self.mouse)) && self.flyout != Some(Flyout::Queue) {
            // Not the list under it.
        } else if self.flyout == Some(Flyout::Queue) && self.panel(Flyout::Queue).has(self.mouse) || self.places().side.is_some_and(|r| r.has(self.mouse)) {
            self.scroll_queue(-steps * 2.0);
        } else if matches!(self.hover, Hit::Volume | Hit::Mute) || self.mini || self.has_screen() {
            self.stir();
            acts.push(Act::Volume((self.now.volume + steps * 0.04).clamp(0.0, 1.0)));
        } else if self.has_viewer() {
            self.step_viewer(if steps > 0.0 { -1 } else { 1 });
        } else if self.has_stage() {
            self.scroll_words(steps);
        } else if self.has_flow() {
            self.wheel_flow(steps);
        } else {
            let step = if self.is_grid() || self.is_page() { (self.places().list.h / 6.0).max(40.0 * self.scale) } else { 3.0 * self.row_height() };
            self.target = (self.target - steps * step).clamp(0.0, self.most_scroll());
        }
    }

    // ---- the keyboard ----

    pub fn typed(&mut self, text: &str) {
        if self.is_writing() {
            return self.write(text);
        }
        if self.is_asking() || self.menu.is_some() || self.mini {
            return;
        }
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if self.has_viewer() || self.has_screen() {
            return;
        }
        if !text.is_empty() && self.has_flow() && !self.has_stage() && !self.typing {
            return self.type_flow(&text);
        }
        if !text.is_empty() {
            self.close_stage();
            self.close_flow();
            if self.is_page() {
                self.turn(View::Songs);
            }
            self.typing = true;
            self.query += &text;
            self.refill(false);
        }
    }

    pub fn key(&mut self, key: Key, acts: &mut Vec<Act>) {
        if self.mini {
            return self.mini_key(key, acts);
        }
        if key == Key::Escape && self.let_go() {
            return;
        }
        let list = self.places().list;
        let page = if self.is_grid() {
            let g = self.grid(list);
            ((list.h / g.down) as isize).max(1) * g.columns as isize
        } else {
            (list.h / self.row_height()) as isize - 1
        };
        if self.menu.is_some() {
            return self.menu_key(key, acts);
        }
        if self.dialog.is_some() {
            return self.dialog_key(key, acts);
        }
        if let Some(page) = self.prefs {
            return self.prefs_key(page, key, acts);
        }
        if self.question.is_some() {
            match key {
                Key::Enter => self.answer(false, acts),
                Key::Escape | Key::Backspace => self.question = None,
                _ => {}
            }
            return;
        }
        match key {
            Key::Escape if self.flyout.is_some() => self.flyout = None,
            _ if self.has_screen() => self.screen_key(key, acts),
            _ if self.has_viewer() => self.viewer_key(key),
            _ if self.has_stage() => self.stage_key(key, acts),
            _ if self.has_flow() && !self.typing => self.flow_key(key, acts),
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End if self.is_page() => {
                let by = match key {
                    Key::Up | Key::Down => 60.0 * self.scale,
                    Key::PageUp | Key::PageDown => list.h * 0.9,
                    _ => f32::MAX,
                };
                self.target = (self.target + if matches!(key, Key::Up | Key::PageUp | Key::Home) { -by } else { by }).clamp(0.0, self.most_scroll());
            }
            Key::Up | Key::Down | Key::Left | Key::Right if self.is_grid() && self.rows.len() > 0 => self.walk_cards(key),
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
            Key::Escape if !self.several.is_empty() => self.choose(self.selected),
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
            Key::Menu => self.menu_by_key(),
            Key::Delete if !self.typing => self.delete(acts),
            Key::Edit => self.edit(),
            Key::All => self.choose_all(),
            Key::Tab | Key::Delete | Key::Copy | Key::Cut | Key::Full => {}
        }
    }

    fn select(&mut self, by: isize) {
        let last = self.rows.len() as isize - 1;
        if last < 0 {
            return;
        }
        let i = self.selected.map_or(if by > last { last } else { 0 }, |i| (i as isize + by).clamp(0, last)) as usize;
        if self.shift && self.can_be_several() {
            self.choose_to(i, false);
        } else {
            self.choose(Some(i));
        }
        self.keyed = true;
        self.bring_up(i);
    }

    /// Scroll as little as it takes to see a row, or a card and a little around it.
    fn bring_up(&mut self, i: usize) {
        let list = self.places().list;
        let near = if self.is_grid() { (14.0 * self.scale).round() } else { 0.0 };
        let r = self.spot(list, i).inset(0.0, -near);
        let top = r.y - list.y + self.scroll;
        self.target = self.target.max(top + r.h - list.h).min(top).clamp(0.0, self.most_scroll());
    }

    /// The songs in the list that can be played: an iPod's database may list some whose files are gone.
    fn there(&self) -> Vec<Arc<Track>> {
        if let Rows::Songs(songs) = &self.rows { songs.iter().filter(|t| !t.gone).cloned().collect() } else { vec![] }
    }

    fn play(&mut self, i: usize, acts: &mut Vec<Act>) {
        let Rows::Songs(songs) = &self.rows else { return };
        match songs.get(i) {
            Some(song) if song.gone => self.say(say!("“{}” is in the iPod's list, but its file is missing", song.title)),
            // After a video nothing starts by itself.
            Some(song) if song.film => acts.push(Act::Play(vec![song.clone()], 0)),
            Some(_) => acts.push(Act::Play(self.there(), songs[..i].iter().filter(|t| !t.gone).count())),
            None => {}
        }
    }

    fn play_or_pause(&mut self, acts: &mut Vec<Act>) {
        match (&self.now.track, &self.rows) {
            (None, Rows::Songs(songs)) if !songs.is_empty() && self.has_play() => {
                let i = self.selected.or(songs.iter().position(|t| !t.gone)).unwrap_or(0);
                self.play(i, acts);
            }
            (None, Rows::Home(_) | Rows::Heard(_) | Rows::Device(_)) => {
                let songs: Vec<_> = self.sorted(self.shelf().tracks.iter().filter(|t| !t.gone).cloned().collect());
                if !songs.is_empty() {
                    acts.push(Act::Play(songs, 0));
                }
            }
            (None, _) => {}
            _ => acts.push(Act::Toggle),
        }
    }

    fn open(&mut self, i: usize, acts: &mut Vec<Act>) {
        match &self.rows {
            Rows::Songs(_) => self.play(i, acts),
            Rows::Photos(_) => self.open_viewer(i),
            Rows::Groups(groups) => {
                let Some(key) = groups.get(i).map(|g| g.key.clone()) else { return };
                let fly = self.may_fly(i);
                // What a search had left is another list when it is gone.
                self.came_from = if self.query.is_empty() { self.scroll } else { 0.0 };
                self.query.clear();
                self.typing = false;
                self.turn(self.inside(&key));
                self.flies = fly;
            }
            _ => {}
        }
    }

    fn back(&mut self) {
        if let Some((on, view)) = self.opened_on.take().filter(|_| self.is_inside()) {
            let before = std::mem::take(&mut self.came_from);
            self.turn_to(on, view, true);
            self.scroll = before.min(self.most_scroll());
            self.target = self.scroll;
            if self.mouse.0 >= 0.0 {
                self.hover = self.hit(self.mouse);
            }
            return;
        }
        let (view, key) = match &self.view {
            View::Album(key) => (View::Albums, key.clone()),
            View::Artist(key) => (View::Artists, key.clone()),
            View::Playlist(key) => (View::Playlists, key.clone()),
            _ => return,
        };
        let before = std::mem::take(&mut self.came_from);
        self.turn_to(self.on, view, true);
        if let Rows::Groups(groups) = &self.rows && let Some(i) = groups.iter().position(|g| g.key == key) {
            self.choose(Some(i));
            (self.scroll, self.target) = (before, before);
            self.bring_up(i);
            self.scroll = self.target;
        }
        // The mouse may be over another row, or a card, without having moved.
        if self.mouse.0 >= 0.0 {
            self.hover = self.hit(self.mouse);
        }
    }

    // ---- the look ----

    fn font(&self, size: f32, weight: Weight) -> Font {
        self.look.font(size, weight, self.scale)
    }

    pub fn paint(&mut self, c: &mut Canvas) {
        c.shape = self.look.shape();
        self.thumbs.borrow_mut().begin();
        self.marks.borrow_mut().clear();
        if self.mini {
            return self.paint_mini(c);
        }
        self.picture_page(c);
        let l = self.places();
        if self.has_screen() {
            if !self.is_full() {
                self.paint_strip(c);
            }
            self.paint_screen(c);
            return self.paint_over(c, &l);
        }
        c.shade(c.whole(), self.look.ground(self.scale));
        if self.look.is_classic() {
            self.raised(c, c.whole());
        }
        if self.stage.is_none() || self.motion.moves(Thing::Stage) {
            if self.flow.is_none() || self.motion.moves(Thing::Flow) {
                self.paint_list(c, &l);
                self.paint_head(c, &l);
                self.paint_leaving(c, &l);
                self.paint_fly(c, &l);
            }
            self.paint_flow(c);
        }
        self.paint_stage(c);
        self.frame(c, l.card, 10.0);
        self.paint_scan(c, Thing::Scan, l.card);
        self.paint_start(c, l.card);
        self.paint_rail(c, &l);
        self.paint_side(c, &l);
        self.paint_strip(c);
        self.paint_status(c);
        self.paint_copying(c, &l);
        self.paint_viewer(c);
        self.paint_over(c, &l);
    }

    /// What may be over everything else.
    fn paint_over(&mut self, c: &mut Canvas, l: &Places) {
        if self.dialog.is_some() {
            self.paint_dialog(c);
        } else if self.question.is_some() {
            self.paint_question(c);
        } else if self.prefs.is_some() {
            self.paint_prefs(c);
        } else {
            self.paint_flyout(c);
        }
        self.paint_message(c, l);
        self.paint_menu(c);
        self.paint_carry(c, l);
        self.paint_files(c);
        self.paint_tip(c);
    }

    fn paint_copying(&self, c: &mut Canvas, l: &Places) {
        let (Some(r), Some(p)) = (l.copying, &self.copying) else { return };
        let s = self.scale;
        c.round(r, 9.0 * s, self.look.panel);
        if self.look.is_classic() { self.raised(c, r) } else { c.outline(r, 9.0 * s, self.look.border) }
        let room = Rect::new(r.x + 14.0 * s, r.y + 6.0 * s, l.stop.x - r.x - 28.0 * s, 20.0 * s);
        let what = match () {
            () if p.stopping => t("Stopping…").to_string(),
            () if p.of == 0 => t("Looking which ones there are…").into(),
            () if let Some(to) = p.to.as_ref().filter(|_| p.done >= p.of) => if p.kind == Kind::Photos { say!("Writing the list of photos of “{}”…", to) } else { say!("Writing the song list of “{}”…", to) },
            () => {
                let (n, title) = ((p.done + 1).min(p.of), if p.title.is_empty() { String::new() } else { format!("  ·  {}", p.title) });
                let what = match (&p.to, p.kind) {
                    (None, _) => say!("Copying to this computer, {} of {}", n, p.of),
                    (Some(to), Kind::Covers) => say!("Covers for “{}”, {} of {}", to, n, p.of),
                    (Some(to), Kind::Words) => say!("Lyrics for “{}”, {} of {}", to, n, p.of),
                    (Some(to), _) => say!("Copying to “{}”, {} of {}", to, n, p.of),
                };
                what + &title
            }
        };
        c.text(self.font(13.5, Weight::Regular), &what, room, self.look.text, Align::Left);
        let part = (p.done as f32 + p.part) / p.of.max(1) as f32;
        if self.look.style != Style::Modern {
            self.amount(c, Rect::new(room.x, r.y + 29.0 * s, room.w, (7.0 * s).round()), part, self.look.groove, self.look.tag);
        } else {
            self.slider(c, Rect::new(room.x, r.y + 27.0 * s, room.w, 10.0 * s), part, 0.0, self.look.accent);
        }
        self.button(c, l.stop, None, t("Stop"), Hit::StopCopying, false, p.stopping);
    }

    fn paint_list(&self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        c.round(l.card, 10.0 * s, self.look.card);
        let old = self.look.is_classic();
        let songs = old && !self.is_page() && !self.is_grid();
        if songs {
            let edge = -2.0 * s.floor().max(1.0);
            let field = Rect::new(l.captions.x, l.captions.y, l.captions.w + (old::BAR * s).round(), l.list.bottom() - l.captions.y);
            self.hollow(c, field.inset(edge, edge));
        }
        let all = c.clip;
        c.clip = l.list;
        if self.is_page() {
            self.paint_laid_out(c, l);
        } else if self.is_grid() {
            // The one under the mouse may reach over the edge.
            let room = Rect::new(l.card.x, l.list.y, l.card.w, l.list.h);
            c.inside(room, self.grid(l.list).down + 24.0 * s, |c| self.paint_cards(c, l));
        } else {
            c.inside(l.list, self.row_height(), |c| self.paint_rows(c, l));
        }
        c.clip = all;
        self.paint_empty(c, l);
        self.paint_bar(c, l);
        if old {
            self.paint_scrollbar(c, l.list);
        } else if let Some(handle) = self.handle(l.list) {
            let on = self.held == Hit::Scrollbar || self.hover == Hit::Scrollbar;
            c.round(handle, 3.5 * s, if on { self.look.faint } else { self.look.edge });
        }
    }

    fn paint_rows(&self, c: &mut Canvas, l: &Places) {
        let (s, h) = (self.scale, self.row_height());
        let (bold, plain) = (self.font(14.0, Weight::Semibold), self.font(14.0, Weight::Regular));
        for i in self.seen(l.list) {
            let row = self.spot(l.list, i);
            let cell = |n: usize| Rect::new(l.columns[n].x, row.y, l.columns[n].w - 16.0 * s, h);
            let time = Rect::new(l.columns[3].x, row.y, l.columns[3].w - 10.0 * s, h);
            let (one, two, three, right, current) = match &self.rows {
                Rows::Songs(songs) if self.view == View::Videos => {
                    let t = &songs[i];
                    let current = self.now.track.as_ref().is_some_and(|n| n.path == t.path);
                    (&t.title, &device::small(t.size()), if t.added > 0 { self.day_of_photo(t.added) } else { String::new() }, clock(t.seconds), current)
                }
                Rows::Songs(songs) => {
                    let t = &songs[i];
                    let current = self.now.track.as_ref().is_some_and(|n| n.path == t.path);
                    (&t.title, &t.artist, t.album.clone(), clock(t.seconds), current)
                }
                Rows::Groups(groups) => {
                    let g = &groups[i];
                    (&g.name, &g.second, count(g.songs, "song"), clock(g.seconds), false)
                }
                _ => continue,
            };
            // With corners cut off, several rows wouldn't look like one piece.
            let round = if self.look.style == Style::Modern { 5.0 * s } else { 0.0 };
            let marked = self.is_chosen(i);
            if self.look.is_classic() {
                if marked {
                    c.fill(row, self.look.accent);
                }
            } else if marked {
                c.round(row, round, self.look.accent.alpha(0.22));
                c.round(Rect::new(row.x, row.y + 2.0 * s, 4.0 * s, h - 4.0 * s), 2.0 * s, self.look.bright);
            } else if self.hover == Hit::Row(i) {
                c.round(row, round, self.look.hover);
            } else {
                c.fill(Rect::new(row.x, row.bottom() - 1.0, row.w, 1.0), self.look.line.alpha(0.6));
            }
            let plays = if self.now.playing { Icon::Speaker } else { Icon::Pause };
            let art = match &self.rows {
                Rows::Songs(songs) => Some(&songs[i]),
                Rows::Groups(groups) => groups[i].art.as_ref(),
                _ => None,
            };
            if self.tall {
                let r = Rect::new(row.x + 8.0 * s, (row.y + (h - 36.0 * s) / 2.0).round(), (36.0 * s).round(), (36.0 * s).round());
                if let Some(song) = art {
                    self.paint_thumb(c, song, r, 5.0);
                }
                if current {
                    c.round(r, 5.0 * s, self.look.veil.alpha(0.62));
                    c.icon(plays, r, 17.0 * s, if self.look.is_classic() { WHITE } else { self.look.bright });
                }
            } else if current && row.y >= l.list.y - h / 2.0 {
                c.sign(plays, Rect::new(row.x + 8.0 * s, row.y, 20.0 * s, h), 13.0 * s, if marked && self.look.is_classic() { WHITE } else { self.look.bright });
            }
            let gone = matches!(&self.rows, Rows::Songs(songs) if songs[i].gone);
            let (strong, weak) = if gone { (self.look.faint.alpha(0.75), self.look.faint.alpha(0.6)) } else { (if current { self.look.bright } else { self.look.text }, self.look.subtle) };
            let (strong, weak) = if marked && self.look.is_classic() { (WHITE, self.look.line) } else { (strong, weak) };
            c.text(bold, one, cell(0), strong, Align::Left);
            c.text(plain, two, cell(1), weak, Align::Left);
            c.text(plain, &three, cell(2), weak, Align::Left);
            c.text(plain, &right, time, weak, Align::Right);
            if let Rows::Songs(songs) = &self.rows && l.columns[4].w > 0.0 {
                self.paint_stars(c, i, &songs[i], Rect::new(l.columns[4].x, row.y, STAR * s, h));
                if songs[i].plays > 0 && l.columns[5].w > 0.0 {
                    c.text(plain, &songs[i].plays.to_string(), Rect::new(l.columns[5].x, row.y, l.columns[5].w - if self.look.is_classic() { 14.0 } else { 10.0 } * s, h), weak, Align::Right);
                }
            }
        }
    }

    /// Those that a song has; and under the mouse those that it could have.
    fn paint_stars(&self, c: &mut Canvas, i: usize, song: &Track, first: Rect) {
        let is_over = self.hover == Hit::Row(i);
        let (n, over) = (self.stars_of(song), self.over_star.filter(|o| is_over && o.0 == i).map_or(0, |o| o.1));
        if n == 0 && !is_over {
            return;
        }
        for k in 0..5 {
            let marked = self.look.is_classic() && self.is_chosen(i);
            let color = if marked { if over.max(n) > k { WHITE } else { self.look.empty } } else if over > k { self.look.glow } else if n > k { self.look.bright.alpha(if over > 0 { 0.6 } else { 1.0 }) } else { self.look.edge };
            c.icon(Icon::Star, Rect::new(first.x + k as f32 * first.w, first.y, first.w, first.h), 12.5 * self.scale, color);
        }
    }

    /// Why there is nothing.
    fn paint_empty(&self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        if self.is_bare() {
            let (big, small) = if self.view == View::Heard {
                (t("Nothing was heard yet").to_string(), t("A song counts once half of it was heard, or four minutes.").to_string())
            } else if self.view == View::Home && !self.here.tracks.is_empty() {
                (t("Nothing to show yet").into(), t("New albums, and the songs that you hear most, will be here.").into())
            } else if !self.query.is_empty() {
                (t("Nothing found").to_string(), t("Try fewer letters.").to_string())
            } else if let Some(why) = self.ipod().and_then(|d| d.trouble.as_ref()) {
                (t("The iPod's list of songs can't be read").into(), why.clone())
            } else if self.ipod().is_some_and(|d| d.songs.is_empty() && !d.files.is_empty()) {
                (t("iTunes' list on this iPod is empty").into(), t("The songs of its Music folder are under “Folder”.").into())
            } else if self.view == View::Videos {
                (t("No videos on this iPod yet").into(), t("“Add…” brings some from this computer. What the iPod can't show is converted on the way.").into())
            } else if self.view == View::Photos {
                match self.ipod().and_then(|i| i.no_photos.clone()) {
                    Some(why) => (t("The iPod's list of photos can't be read").into(), why),
                    None => (t("No photos on this iPod yet").into(), t("“Add…” brings some from this computer; or let them go here.").into()),
                }
            } else if self.view == View::Playlists {
                (t("No playlists yet").into(), t("“New list” makes one. Or right-click a song, an album or an artist, and choose “Add to playlist”.").into())
            } else if self.smart_here().is_some() {
                (t("No songs in it now").into(), t("None goes by its rules. They can be changed with the button at the top.").into())
            } else if matches!(self.view, View::Playlist(_)) {
                (t("No songs in it yet").into(), t("Right-click a song, an album or an artist, and choose “Add to playlist”.").into())
            } else if self.on.is_some() {
                (if self.is_inside() { t("No songs here") } else { t("No songs on this iPod") }.into(), String::new())
            } else if self.scanning.is_some() {
                (t("Reading your music…").into(), String::new())
            } else if !self.folders.is_empty() {
                (t("No songs here").into(), t("The music folder has none that can be played.").into())
            } else {
                (t("Where is your music?").into(), t("Choose its folder with the button at the bottom left.").into())
            };
            let middle = l.list.y + l.list.h * 0.4;
            c.text(self.font(18.0, Weight::Semibold), &big, Rect::new(l.list.x, middle, l.list.w, 26.0 * s), self.look.text, Align::Centre);
            c.text(self.font(14.0, Weight::Regular), &small, Rect::new(l.list.x, middle + 28.0 * s, l.list.w, 22.0 * s), self.look.subtle, Align::Centre);
        }
    }

    /// The line under the title of a page.
    fn page_says(&self) -> String {
        let device = self.ipod().filter(|_| !self.is_inside());
        let (n, seconds) = match &self.rows {
            Rows::Photos(photos) => (count(photos.len(), "photo"), 0.0),
            Rows::Songs(songs) => (count(songs.len(), "song"), songs.iter().map(|t| t.seconds).sum::<f64>()),
            Rows::Groups(g) => (count(g.iter().filter(|g| !g.key.is_empty()).count(), match self.view { View::Albums => "album", View::Playlists => "playlist", _ => "artist" }), 0.0),
            _ => (self.page_line(), 0.0),
        };
        let long = match (seconds / 60.0).round() as u64 {
            0 => String::new(),
            m if m < 60 => format!("  ·  {}", say!("{} min", m)),
            m => format!("  ·  {}", say!("{} hr", (m + 30) / 60)),
        };
        let reading = self.scanning.filter(|_| self.on.is_none()).map(|(n, of)| format!("  ·  {}", if of == 0 { t("reading…").into() } else { say!("reading, {} of {}", n, of) }));
        if self.has_bar() && self.view == View::Photos {
            say!("{} selected", self.several.len())
        } else if self.has_bar() {
            let songs = self.chosen_songs();
            let minutes = (songs.iter().map(|t| t.seconds).sum::<f64>() / 60.0).round().max(1.0) as u64;
            let long = if minutes < 60 { say!("{} min", minutes) } else { say!("{} hr {} min", minutes / 60, minutes % 60) };
            say!("{} selected  ·  {}  ·  {}", songs.len(), long, bytes(songs.iter().map(|t| t.size()).sum::<u64>().max(1_000_000)))
        } else {
            device.map_or(n + &reading.unwrap_or(long) + &self.smart_here().map(|s| format!("  ·  {}", s.said())).unwrap_or_default(), |d| about(d))
        }
    }

    /// Over the top of the list: the rows go under it.
    fn paint_head(&self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        c.fill(Rect::new(l.card.x, l.card.y + 10.0 * s, l.card.w, l.captions.bottom() - l.card.y - 10.0 * s), self.look.card);
        let inside = self.is_inside();
        let first = |keep: &dyn Fn(&Track) -> bool| self.shelf().tracks.iter().find(|t| keep(t)).cloned().unwrap_or_default();
        let device = self.ipod().filter(|_| !inside);
        let (icon, title) = match &self.view {
            _ if let Some(ipod) = device => (Icon::Ipod, ipod.name.clone()),
            View::Home => (Icon::Home, t("Home").to_string()),
            View::Heard => (Icon::Bars, t("Listening").into()),
            View::Device => (Icon::Ipod, String::new()),
            View::Songs | View::Files => (Icon::Note, t("All songs").into()),
            View::Playlists => (Icon::List, t("Playlists").into()),
            View::Videos => (Icon::Film, t("Videos").into()),
            View::Photos => (Icon::Picture, t("Photos").into()),
            View::Albums => (Icon::Disc, t("Albums").into()),
            View::Artists => (Icon::Person, t("Artists").into()),
            View::Album(key) if key.is_empty() => (Icon::Disc, t(NO_ALBUM).into()),
            View::Artist(key) if key.is_empty() => (Icon::Person, NO_ARTIST.into()),
            View::Album(key) => (Icon::Disc, first(&|t| album_key(t) == *key).album.clone()),
            View::Artist(key) => (Icon::Person, first(&|t| fold(&t.album_artist) == *key).album_artist.clone()),
            View::Playlist(key) => (Icon::List, self.list(key).map(|l| l.name.clone()).unwrap_or_default()),
        };
        if let Some(r) = l.back {
            let warm = self.warm(Hit::Back);
            if self.look.is_classic() {
                self.old_tool(c, r.inset(2.0 * s, 8.0 * s), Icon::Back, 13.0, Hit::Back, false, false);
            } else {
                c.round(self.pushed(r, Hit::Back), 7.0 * s, mix(self.look.panel, self.look.border, warm).alpha(0.55 + 0.45 * warm));
                c.icon(Icon::Back, r, 15.0 * s, self.look.text);
            }
        }
        if !self.paint_faces(c, l.art, 5.0 * s) {
            if self.look.is_cyber() { self.paint_plate(c, l.art, 6.0 * s, 0.0) } else { c.round(l.art, 6.0 * s, self.look.panel) }
            c.icon(icon, l.art, if self.look.is_classic() { 32.0 } else { 20.0 } * s, self.look.bright);
        }
        let x = l.art.right() + 14.0 * s;
        let buttons = if self.has_play() { l.play_all.x } else { l.new_list.or(l.look).map_or(l.captions.right(), |r| r.x) };
        let room = l.flow.or(l.rules).or(l.to_here).or(l.third.map(|t| t.1)).map_or(buttons, |r| r.x.min(buttons)) - 16.0 * s - x;
        let k = self.motion.at(Thing::Head, 1.0);
        let rise = 7.0 * (1.0 - k) * s;
        c.text(self.font(20.0, Weight::Semibold), &title, Rect::new(x, l.card.y + 6.0 * s + rise, room, 28.0 * s), self.look.text.alpha(k), Align::Left);
        let second = self.page_says();
        c.text(self.font(13.0, Weight::Regular), &second, Rect::new(x, l.card.y + 33.0 * s + rise, room, 20.0 * s), self.look.subtle.alpha(k), Align::Left);
        if let Rows::Songs(songs) = &self.rows && self.has_play() {
            let off = songs.iter().all(|t| t.gone);
            self.button(c, l.play_all, Some(Icon::Play), t("Play"), Hit::PlayAll, !off, off);
            self.button(c, l.shuffle_all, Some(Icon::Shuffle), t("Shuffle"), Hit::ShuffleAll, false, off);
        }
        if let Some(r) = l.new_list {
            self.button(c, r, Some(Icon::Plus), if self.is_no_music() { t("Add…") } else { t("New list") }, Hit::NewList, false, false);
        }
        if let Some(r) = l.rules {
            self.icon_button(c, r, Icon::Sound, Hit::Rules, false);
        }
        if let Some(r) = l.flow {
            self.icon_button(c, r, Icon::Flow, Hit::OpenFlow, false);
        }
        if let Some(r) = l.look {
            self.icon_button(c, r, if self.cards { Icon::Queue } else { Icon::Grid }, Hit::Look, false);
        }
        if let Some(r) = l.to_here {
            let off = self.copying.is_some();
            if r.w > 50.0 * s {
                self.button(c, r, Some(Icon::Down), t("To PC"), Hit::ToHere, false, off);
            } else {
                self.icon_button(c, r, Icon::Down, Hit::ToHere, off);
            }
        }
        match l.third {
            Some((Hit::Eject, r)) => {
                self.icon_button(c, r, Icon::Eject, Hit::Eject, self.copying.is_some() || !self.changing.is_empty());
            }
            Some((hit, r)) => self.button(c, r, Some(Icon::Ipod), t("To iPod"), hit, false, self.copying.is_some()),
            None => {}
        }
        self.paint_tabs(c, l);
        if self.look.is_classic() && (self.is_grid() || self.is_page()) {
            if l.tabs.is_empty() {
                self.rule(c, l.card.x, l.captions.y - 4.0 * s, l.card.w);
            }
            return;
        }
        if !self.look.is_classic() {
            c.fill(Rect::new(l.card.x, l.captions.y - 1.0, l.card.w, 1.0), self.look.line);
        }
        if self.is_grid() || self.is_page() {
            return self.paint_fade(c, l);
        }
        if !self.look.is_classic() {
            c.fill(Rect::new(l.captions.x, l.captions.bottom() - 1.0, l.captions.w, 1.0), self.look.border);
        }
        let captions = match (&self.rows, &self.view) {
            (_, View::Videos) => [t("VIDEO"), t("SIZE"), t("ADDED"), t("TIME"), "", ""],
            (Rows::Songs(_), _) => [t("SONG"), t("ARTIST"), t("ALBUM"), t("TIME"), t("STARS"), t("PLAYS")],
            (_, View::Albums) => [t("ALBUM"), t("ARTIST"), t("SONGS"), t("TIME"), "", ""],
            (_, View::Playlists) => [t("PLAYLIST"), "", t("SONGS"), t("TIME"), "", ""],
            _ => [t("ARTIST"), t("ALBUMS"), t("SONGS"), t("TIME"), "", ""],
        };
        if self.look.is_classic() {
            return self.paint_heads(c, l, &captions);
        }
        for (i, caption) in captions.iter().enumerate().filter(|(i, _)| l.columns[*i].w > 0.0) {
            let mut caption = caption.to_string();
            if self.is_sorted() && self.sort.0 as usize == i {
                caption += if self.sort.1 { "  ↓" } else { "  ↑" };
            }
            let r = l.columns[i];
            let r = Rect::new(r.x, r.y, r.w - 10.0 * s, r.h);
            let color = mix(self.look.faint, self.look.text, self.warm(Hit::Column(i as u8)));
            c.text(self.font(12.0, Weight::Regular), &caption, r, color, if i == 3 || i == 5 { Align::Right } else { Align::Left });
        }
    }

    /// What is on the iPod, and at the right how full it is.
    fn paint_tabs(&self, c: &mut Canvas, l: &Places) {
        let Some(ipod) = self.ipod() else { return };
        let (s, now) = (self.scale, self.tab());
        let font = self.font(13.0, Weight::Regular);
        let tabs = self.tabs();
        if let Some(r) = tabs.iter().position(|t| *t == now).and_then(|i| l.tabs.get(i)) {
            if self.look.is_classic() {
                let low = (l.captions.y - 4.0 * s).round();
                self.rule(c, l.card.x, low - self.scale.floor().max(1.0), l.card.w);
                for (i, other) in l.tabs.iter().enumerate().filter(|(_, o)| *o != r) {
                    self.old_tab(c, *other, low, self.pressed == Hit::Tab(i as u8));
                }
                self.old_tab(c, *r, low, true);
            } else {
                c.round(Rect::new(self.motion.at(Thing::Tab, r.x), r.y, r.w, r.h), 7.0 * s, self.look.accent.alpha(0.28));
            }
        }
        for (i, (view, r)) in tabs.iter().zip(&l.tabs).enumerate() {
            let (name, _, n, _) = self.tab_text(view);
            let (on, warm) = (*view == now, self.warm(Hit::Tab(i as u8)));
            if !on && warm > 0.0 {
                c.round(*r, 7.0 * s, self.look.hover.alpha(warm));
            }
            let inner = r.inset(10.0 * s, 0.0);
            let wide = c.text(font, name, inner, if on { self.look.text } else { self.look.subtle }, Align::Left);
            let rest = Rect::new(inner.x + wide + 6.0 * s, r.y, inner.w - wide - 6.0 * s, r.h);
            if let Some(n) = n.filter(|_| l.with_numbers) {
                c.text(font, &n.to_string(), rest, if on { self.look.bright } else { self.look.faint }, Align::Left);
            }
        }
        let gauge = Rect::new(l.captions.right() - 130.0 * s, l.play_all.bottom() + 28.0 * s, 130.0 * s, (6.0 * s).round());
        if let Some((free, all)) = ipod.space.filter(|(_, all)| *all > 0)
            && l.tabs.last().is_none_or(|t| t.right() + 16.0 * s < gauge.x)
        {
            let full = 1.0 - (free as f64 / all as f64).min(1.0) as f32;
            let part = full * self.motion.at(Thing::Gauge, 1.0);
            self.amount(c, gauge, part, self.look.field, if full > 0.95 { rgb(230, 120, 60) } else { self.look.accent });
        }
    }

    /// Where in the rail what is shown is.
    fn chosen_nav(&self) -> Hit {
        match self.view {
            _ if let Some(i) = self.on => Hit::Ipod(i as u8),
            _ => Hit::Nav(NAV.iter().position(|v| *v == self.tab()).unwrap_or(1) as u8),
        }
    }

    fn paint_rail(&mut self, c: &mut Canvas, l: &Places) {
        let s = self.scale;
        c.round(l.rail, 10.0 * s, self.look.rail);
        if self.look.is_classic() {
            self.hollow(c, l.search);
        } else {
            c.round(l.search, 8.0 * s, self.look.card);
            c.outline(l.search, 8.0 * s, if self.typing { self.look.accent } else { self.look.border });
        }
        c.icon(Icon::Search, Rect::new(l.search.x, l.search.y, l.search.h, l.search.h), 14.0 * s, self.look.subtle);
        let field = Rect::new(l.search.x + l.search.h, l.search.y, l.search.w - 2.0 * l.search.h + 6.0 * s, l.search.h);
        let font = self.font(14.0, Weight::Regular);
        if self.query.is_empty() && !self.typing {
            c.text(font, t("Search"), field, self.look.faint, Align::Left);
        } else {
            // The end is what is being typed: cut the beginning.
            let mut shown = self.query.as_str();
            while c.text.width(font, shown) as f32 > field.w - 3.0 * s {
                let mut rest = shown.chars();
                rest.next();
                shown = rest.as_str();
            }
            let wide = if shown.is_empty() { 0.0 } else { c.text.width(font, shown) as f32 };
            c.text(font, shown, field, self.look.text, Align::Left);
            if self.typing {
                let up = if self.look.is_classic() { 6.0 } else { 9.0 } * s;
                c.fill(Rect::new((field.x + wide + 1.0 * s).round(), field.y + up, s.max(1.0).round(), field.h - 2.0 * up), self.look.bright);
            }
        }
        if !self.query.is_empty() {
            let r = Rect::new(l.search.right() - l.search.h, l.search.y, l.search.h, l.search.h);
            c.icon(Icon::Clear, r, 14.0 * s, mix(self.look.subtle, self.look.text, self.warm(Hit::ClearSearch)));
        }
        if self.look.is_classic() { self.paint_tree(c, l) } else { self.paint_nav(c, l) }
        self.make_pictures();
        if let Some(r) = l.cover {
            let k = self.motion.at(Thing::Cover, 1.0);
            for (pictures, k) in [(&self.old_pictures, 1.0 - k), (&self.pictures, k)] {
                if let Some((_, big)) = pictures.as_ref().filter(|_| k > 0.0) {
                    c.image(big, r.x, r.y, k);
                    self.deeper(c, r);
                }
            }
        }
        self.frame(c, l.rail, 10.0);
        if self.look.is_classic() {
            self.rule(c, l.rail.x, l.rescan.y - 5.0 * s, l.rail.w);
        }
        self.button(c, l.rescan, None, t("Rescan"), Hit::Rescan, false, false);
        self.button(c, l.folder, None, t("Folder…"), Hit::Folder, self.folders.is_empty(), false);
    }

    /// The names of the pages, and of the iPods.
    fn paint_nav(&self, c: &mut Canvas, l: &Places) {
        let (s, font) = (self.scale, self.font(14.0, Weight::Regular));
        // A little nearer where there is less room.
        let gap = l.nav[1].y - l.nav[0].bottom();
        let above = |r: &Rect| Rect::new(r.x + 8.0 * s, r.y - 20.0 * s - (gap - 26.0 * s) * 0.4, 120.0 * s, 20.0 * s);
        self.caption(c, t("LIBRARY"), above(&l.nav[1]));
        let chosen = self.chosen_nav();
        if let Some(r) = l.ipods.first() {
            let caption = if self.ipods.len() == 1 { t("IPOD") } else { t("IPODS") };
            self.caption(c, caption, above(r));
        }
        let [songs, albums, artists] = self.here.counts;
        let nav = [(Icon::Home, t("Home"), None), (Icon::Note, t("All songs"), Some(songs)), (Icon::Disc, t("Albums"), Some(albums)), (Icon::Person, t("Artists"), Some(artists)), (Icon::List, t("Playlists"), Some(self.lists.len())), (Icon::Bars, t("Listening"), None)].into_iter().zip(l.nav).enumerate();
        let nav = nav.map(|(i, ((icon, name, n), r))| (Hit::Nav(i as u8), r, icon, name, n));
        let ipods = self.ipods.iter().zip(&l.ipods).enumerate();
        let ipods = ipods.map(|(i, ((d, _), r))| (Hit::Ipod(i as u8), *r, Icon::Ipod, d.name.as_str(), Some(if d.songs.is_empty() { d.files.len() } else { d.songs.len() })));
        let at = match chosen {
            Hit::Ipod(i) => l.ipods.get(i as usize),
            Hit::Nav(i) => l.nav.get(i as usize),
            _ => None,
        };
        if let Some(r) = at {
            // It slides to what is chosen.
            let r = Rect::new(r.x, self.motion.at(Thing::Rail, r.y), r.w, r.h);
            self.chosen_mark(c, r, 7.0, 6.0);
        }
        for (hit, r, icon, name, songs) in nav.chain(ipods) {
            let warm = self.warm(hit);
            if chosen != hit && warm > 0.0 {
                c.round(r, 7.0 * s, self.look.hover.alpha(warm));
            }
            let tile = Rect::new(r.x + 9.0 * s, (r.y + (r.h - 19.0 * s) / 2.0).round(), 19.0 * s, 19.0 * s);
            if self.look.is_cyber() {
                // Dark, and filled from the left if it is chosen.
                c.round(tile, 5.0 * s, self.look.top);
                c.outline(tile, 5.0 * s, self.look.frame);
                let full = if chosen == hit { self.motion.at(Thing::Slot, 1.0) } else { 0.0 };
                if full > 0.0 {
                    let clip = c.clip;
                    c.clip = Rect::new(tile.x, tile.y, tile.w * full, tile.h).common(&clip);
                    c.round(tile, 5.0 * s, self.look.accent);
                    c.clip = clip;
                }
                c.icon(icon, tile, 12.0 * s, if full > 0.5 { self.look.on_accent } else { self.look.accent });
            } else {
                c.round(tile, 5.0 * s, self.look.accent);
                c.icon(icon, tile, 12.0 * s, self.look.on_accent);
            }
            c.text(font, name, Rect::new(r.x + 40.0 * s, r.y, r.w - 90.0 * s, r.h), self.look.text, Align::Left);
            if let Some(n) = songs {
                c.text(self.font(12.5, Weight::Regular), &n.to_string(), Rect::new(r.right() - 60.0 * s, r.y, 50.0 * s, r.h), self.look.faint, Align::Right);
            }
        }
    }

    fn make_pictures(&mut self) {
        let s = self.scale;
        let l = self.places();
        let size = l.cover.map_or(l.search.w, |r| r.w) as u32;
        // In the old look it is as big as the tree lets it be.
        if self.look.is_classic() && self.pictures.as_ref().is_some_and(|p| p.1.width() != size) {
            self.pictures = None;
        }
        if let (None, Some(cover)) = (&self.pictures, &self.cover) {
            let make = |size: u32, radius| picture(cover, size, self.look.shape(), radius);
            self.pictures = make((strip::ART * s) as u32, 5.0 * s).zip(make(size, 8.0 * s));
        }
    }

    fn paint_message(&self, c: &mut Canvas, l: &Places) {
        let Some((message, since)) = &self.message else { return };
        let s = self.scale;
        let font = self.font(13.5, Weight::Regular);
        let wide = (c.text.width(font, message) as f32 + 32.0 * s).min(l.card.w - 40.0 * s);
        let r = Rect::new((l.card.x + (l.card.w - wide) / 2.0).round(), l.card.bottom() - (if l.copying.is_some() { 106.0 } else { 54.0 } + if self.has_bar() { chosen::ROOM } else { 0.0 }) * s, wide, 36.0 * s);
        let k = self.message_shows(*since);
        c.veiled(r, k, 10.0 * (1.0 - self.motion.at(Thing::Message, 1.0)) * s, |c| {
            self.floating(c, r, 9.0, self.look.panel, self.look.thumb);
            c.text(font, message, r.inset(15.0 * s, 0.0), self.look.text, Align::Centre);
        });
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
    parts.extend(d.space.map(|(free, all)| say!("{} free of {}", bytes(free), bytes(all))));
    parts.extend(d.system.clone());
    if let Some(of) = d.reading {
        parts.push(say!("reading its folder, {} of {}", d.files.len(), of));
    }
    if d.damaged > 0 {
        parts.push(t("part of its list is damaged").into());
    }
    if d.gone > 0 {
        parts.push(say!("{} missing", count(d.gone, "file")));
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
            _ => vec![],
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
        let start = Instant::now();
        assert!((1..200).any(|i| ui.step(start + Duration::from_millis(i * 10)).1.is_none()));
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
        let l = ui.strip();
        ui.mouse_down(middle(l.seek), false, &mut acts); // nothing to seek in yet: the window is dragged
        assert!(matches!(acts.pop(), Some(Act::DragWindow)));
        ui.now.track = Some(ui.here.tracks[0].clone());
        ui.now.seconds = 200.0;
        ui.mouse_down(middle(l.seek), false, &mut acts);
        ui.mouse_moved((l.seek.right() + 50.0, 300.0), &mut acts);
        assert!(acts.is_empty());
        ui.mouse_up((0.0, 0.0), &mut acts);
        assert!(matches!(acts.pop(), Some(Act::Seek(at)) if at == 200.0));
        let volume = l.volume.unwrap();
        ui.mouse_down((volume.x, volume.y + 10.0), false, &mut acts);
        ui.mouse_up((0.0, 0.0), &mut acts);
        assert!(matches!(acts.pop(), Some(Act::Volume(v)) if v == 0.0));
        // Closing: only if the button is let go where it was pressed.
        let close = middle(l.window.last().unwrap().1);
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
        let button = middle(ui.strip().tool(Hit::Sound));
        ui.mouse_down(button, false, &mut acts);
        ui.mouse_up(button, &mut acts);
        let l = ui.equalizer();
        assert!(ui.flyout == Some(Flyout::Sound) && acts.is_empty());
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
        let button = middle(ui.strip().tool(Hit::Wand));
        ui.mouse_down(button, false, &mut acts);
        ui.mouse_up(button, &mut acts);
        assert_eq!(ui.flyout, Some(Flyout::Wand));
        let l = ui.wand();
        ui.mouse_down((l.seconds.right(), l.seconds.y + 5.0), false, &mut acts);
        ui.mouse_up((0.0, 0.0), &mut acts);
        ui.mouse_down(middle(l.even), false, &mut acts);
        ui.mouse_down(middle(l.fade), false, &mut acts);
        ui.mouse_down(middle(l.mono), false, &mut acts);
        assert!((ui.sound.fade_seconds, ui.sound.even, ui.sound.mono, ui.sound.fade) == (12.0, true, true, false));
        assert!(acts.len() >= 7 && acts.iter().all(|a| matches!(a, Act::Sound)));
        acts.clear();
        ui.mouse_down(middle(l.sleep[2]), false, &mut acts);
        assert!(matches!(acts[..], [Act::Sleep(30)]));
        // A click on the list only closes it.
        acts.clear();
        let p = row(&ui, 1);
        ui.mouse_down(p, false, &mut acts);
        assert!(ui.flyout.is_none() && ui.selected.is_none() && acts.is_empty());
    }

    #[test]
    fn nothing_lies_over_another_in_any_size() {
        for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1936.0, 1048.0, 1.0), (1290.0, 720.0, 1.5), (1720.0, 960.0, 2.0)] {
            for ipods in 0..=4 {
                let mut ui = ui();
                (ui.size, ui.scale, ui.can_convert, ui.cards) = ((w, h), scale, true, true);
                // Every tab that there may be.
                let mut all = sample(Path::new("0:/"), 3);
                all.files = all.songs.clone();
                Arc::make_mut(&mut all.songs[0]).plays = 1;
                let another = |i: usize| {
                    let mut ipod = all.clone();
                    ipod.root = format!("{i}:/").into();
                    Arc::new(ipod)
                };
                ui.set_ipods((0..ipods).map(another).collect());
                ui.show_ipod(0);
                // In the smallest window there is no room for the fourth.
                assert_eq!(ui.places().ipods.len(), if h / scale < 500.0 { ipods.min(3) } else { ipods });
                let l = ui.places();
                let bar: Vec<Rect> = [l.art].into_iter().chain(l.tabs.first().copied()).chain([l.captions, l.list]).collect();
                assert!(bar.windows(2).all(|p| p[0].bottom() <= p[1].y) && l.tabs.windows(2).all(|p| p[0].right() < p[1].x), "{w} {h} {scale}: {bar:?}");
                assert!(l.tabs.iter().zip(ui.tabs()).all(|(t, v)| t.w >= (ui.tab_text(&v).1 + 20.0) * scale - 1.0 && t.right() <= l.captions.right() && t.bottom() < l.captions.y) && l.tabs.len() == if ipods > 0 { 7 } else { 0 }, "{w} {h} {scale}: {:?}", l.tabs);
                let t = ui.strip();
                strip::tests::lies_well(&ui, 190.0);
                let rail: Vec<Rect> = [l.search].into_iter().chain(l.nav).chain(l.ipods.clone()).chain(l.cover).chain([l.rescan]).collect();
                assert!(rail.windows(2).all(|p| p[0].bottom() < p[1].y) && l.rescan.right() < l.folder.x, "{w} {h} {scale}: {rail:?}");
                assert!(l.card.right() < w && l.card.bottom() < h && l.list.h > 100.0 * scale && l.columns[3].right() <= l.list.right() + 0.5);
                assert!(l.art.right() + 80.0 * scale < l.play_all.x);
                assert_eq!(l.third.map(|t| t.0), (ipods > 0).then_some(Hit::Eject));
                for (on, view) in [(None, View::Albums), (Some(0), View::Artists)] {
                    if on.is_none() || ipods > 0 {
                        ui.turn_to(on, view, false);
                        let l = ui.places();
                        let look = l.look.unwrap();
                        assert!(look.right() <= l.captions.right() && l.third.is_none_or(|t| t.1.right() < look.x) && look.bottom() < l.list.y && l.captions.h == 0.0);
                        assert!(l.to_here.or(l.third.map(|t| t.1)).unwrap_or(look).x > l.art.right() + 80.0 * scale);
                    }
                }
                ui.show(View::Songs);
                ui.copying = Some(Progress { to: Some("X".into()), root: PathBuf::new(), done: 1, of: 2, title: "Y".into(), ..Progress::default() });
                let c = ui.places();
                let under = c.copying.unwrap();
                assert!(c.list.bottom() < under.y && under.bottom() < c.card.bottom() && c.stop.y > under.y && c.stop.bottom() < under.bottom() && c.stop.right() < under.right() && c.list.h > 60.0 * scale);
                if ipods > 0 {
                    assert!(c.art.right() + 80.0 * scale < c.third.unwrap().1.x && c.third.unwrap().1.right() < c.play_all.x);
                    ui.copying = None;
                    ui.selected = Some(1);
                    ui.ask();
                    let a = ui.asked(ui.question.as_ref().unwrap());
                    assert!(a.all.x > 0.0 && a.all.y > 0.0 && a.all.right() < w && a.all.bottom() < h && a.cancel.right() < a.one.unwrap().x && a.one.unwrap().right() < a.every.x);
                }
                for flyout in [Flyout::Sound, Flyout::Wand, Flyout::Queue] {
                    let p = ui.panel(flyout);
                    assert!(p.x > 0.0 && p.right() < w && p.bottom() < h && p.y >= t.all.bottom(), "{w} {h} {scale}: {flyout:?} {p:?}");
                    let button = t.tool(Ui::button_of(flyout));
                    assert!(p.x < button.x && p.right() > button.right());
                }
                let (e, all) = (ui.equalizer(), ui.panel(Flyout::Sound));
                assert!(e.bands[9].right() <= all.right() - 17.0 * scale && e.bands[0].bottom() < all.bottom() && e.presets[0].bottom() < e.bands[0].y);
                let (e, all) = (ui.wand(), ui.panel(Flyout::Wand));
                assert!(e.fade.bottom() < e.even.y && e.even.bottom() < e.mono.y && e.mono.bottom() < e.sleep[0].y && e.sleep[4].right() < all.right() && e.sleep[0].bottom() < all.bottom());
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
        ui.mouse_down(row(&ui, 5), false, &mut acts);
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
        assert_eq!((titles(&ui), ui.on, &ui.view), (vec!["p3", "p0", "p3"], Some(1), &View::Playlist("b".into())));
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
    fn stars_and_plays() {
        let mut ui = ui();
        let given = |ui: &mut Ui, i: usize, plays: u32, stars: u8| {
            let mut t = Track::clone(&ui.here.tracks[i]);
            (t.plays, t.stars) = (plays, stars);
            let (path, t) = (t.path.clone(), Arc::new(t));
            ui.renew(&HashMap::from([(path.as_path(), &t)]));
            assert!(Arc::ptr_eq(&ui.here.tracks[i], &t));
        };
        given(&mut ui, 1, 3, 4);
        given(&mut ui, 3, 7, 0);
        given(&mut ui, 0, 3, 5);
        let click = |ui: &mut Ui, p: (f32, f32), double: bool| {
            let mut acts = vec![];
            ui.mouse_moved(p, &mut acts);
            ui.mouse_down(p, double, &mut acts);
            ui.mouse_up(p, &mut acts);
            acts
        };
        // The most first, then the least; those that are equal by the artist.
        let l = ui.places();
        click(&mut ui, middle(l.columns[5]), false);
        assert_eq!((ui.sort, &titles(&ui)[..4]), ((5, true), &["Rain", "Őszi séta", "neon", "Zöld"][..]));
        click(&mut ui, middle(l.columns[5]), false);
        assert_eq!((ui.sort, titles(&ui)[64], titles(&ui)[0]), ((5, false), "Rain", "Zöld"));
        click(&mut ui, middle(l.columns[4]), false);
        assert_eq!((ui.sort, &titles(&ui)[..3]), ((4, true), &["Őszi séta", "neon", "Zöld"][..]));
        // Another number: it stands elsewhere at once.
        given(&mut ui, 3, 7, 5);
        assert_eq!(&titles(&ui)[..3], ["Őszi séta", "Rain", "neon"]);
        // A click on a star gives so many, on the same one none; a double click is one, and doesn't play.
        let star = |i: usize, n: f32| (l.columns[4].x + STAR * (n - 0.5), row(&ui, i).1);
        let (fourth, second) = (star(2, 4.0), star(2, 2.0));
        assert!(matches!(&click(&mut ui, second, false)[..], [Act::Rate(t, 2)] if t.title == "neon"));
        assert_eq!(ui.over_star, Some((2, 2)));
        // What scrolls away under the mouse isn't meant any more, nor is anything when the mouse has gone.
        ui.wheel(-1.0, &mut vec![]);
        let mut now = Instant::now();
        while ui.scroll != ui.target {
            now += Duration::from_millis(16);
            ui.step(now);
        }
        assert_eq!((ui.hover, ui.over_star), (Hit::Row(5), Some((5, 2))));
        (ui.scroll, ui.target) = (0.0, 0.0);
        ui.mouse_moved(second, &mut vec![]);
        assert!(click(&mut ui, second, true).is_empty());
        assert!(matches!(&click(&mut ui, fourth, false)[..], [Act::Rate(t, 0)] if t.title == "neon"));
        assert!(ui.selected != Some(2) && ui.star_at((l.columns[4].x + STAR * 5.0 + 1.0, fourth.1)).is_none());
        // Where the list is narrow there is no room for them, and nothing to click.
        for (w, stars, plays) in [(860.0, false, false), (900.0, true, false), (1000.0, true, true)] {
            ui.size.0 = w;
            let l = ui.places();
            assert_eq!((l.columns[4].w > 0.0, l.columns[5].w > 0.0), (stars, plays), "{w}: {}", l.captions.w);
            assert!(l.columns[3].right() <= l.captions.right() && l.columns[2].w > 80.0 && l.columns[2].right() <= l.columns[4].x);
        }

        // On an iPod they are written to it; until that is done it looks as if it were.
        ui.size.0 = 1180.0;
        ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6))]);
        ui.show_ipod(0);
        ui.sort = (0, false);
        ui.refill(false);
        let l = ui.places();
        let third = (l.columns[4].x + STAR * 2.5, row(&ui, 1).1);
        let acts = click(&mut ui, third, false);
        let [Act::Change(Some(_), change @ Change::Edit(songs, Edit { stars: Some(3), .. }))] = &acts[..] else { panic!("{}", acts.len()) };
        assert_eq!(songs[0].title, "p1");
        let song = songs[0].clone();
        ui.begin(Path::new("X:/"), change);
        assert_eq!((ui.stars_of(&song), song.stars), (3, 0));
        assert!(matches!(&click(&mut ui, third, false)[..], [Act::Change(_, Change::Edit(_, Edit { stars: Some(0), .. }))]));
    }

    #[test]
    fn copying_is_asked_about_first() {
        let mut ui = ui();
        let click = |ui: &mut Ui, r: Rect| {
            let mut acts = vec![];
            ui.mouse_down(middle(r), false, &mut acts);
            ui.mouse_up(middle(r), &mut acts);
            acts
        };
        assert!(ui.places().third.is_none(), "without an iPod there is no such button");
        ui.can_convert = true;
        let mut ipod = sample(Path::new("X:/"), 6);
        // One of ours is there already, under another spelling of the artist.
        let known = ui.here.tracks[0].clone();
        let mut same = Track::clone(&known);
        (same.artist, same.album, same.seconds) = (format!("{}; Somebody", known.artist), "Another".into(), known.seconds + 1.0);
        ipod.songs.push(Arc::new(same));
        ui.set_ipods(vec![Arc::new(ipod.clone())]);
        let button = |ui: &Ui| ui.places().third.unwrap().1;
        let (to, all) = (button(&ui), ui.rows.len());
        assert!(click(&mut ui, to).is_empty());
        let q = ui.question.as_ref().unwrap();
        assert_eq!((q.all.order.songs.len(), q.all.there, q.one.is_none()), (all - 1, 1, true));
        // Beside it: it is gone, and nothing under it was pressed.
        let play = ui.places().play_all;
        assert!(click(&mut ui, play).is_empty() && ui.question.is_none());

        let i = (0..all).find(|i| titles(&ui)[*i] != known.title).unwrap();
        ui.selected = Some(i);
        let chosen = titles(&ui)[i].to_string();
        click(&mut ui, to);
        let a = ui.asked(ui.question.as_ref().unwrap());
        assert!(matches!(&click(&mut ui, a.one.unwrap())[..], [Act::Copy(root, order)] if root == Path::new("X:/") && order.songs.len() == 1 && order.songs[0].title == chosen && order.lists.is_empty()));
        click(&mut ui, to);
        let mut acts = vec![];
        ui.typed("x");
        ui.key(Key::Enter, &mut acts);
        assert!(matches!(&acts[..], [Act::Copy(_, order)] if order.songs.len() == all - 1) && ui.query.is_empty() && ui.question.is_none());

        // An album; what can't be converted; no room; an iPod that takes nothing; one that went away meanwhile.
        ui.show(View::Albums);
        ui.selected = Some(0);
        ui.ask();
        assert!(ui.question.as_ref().unwrap().one.as_ref().is_none_or(|o| o.1 == "Only this album" && o.0.order.songs.len() < all));
        ipod.space = Some((1000, 4 << 30));
        ui.question = None;
        ui.set_ipods(vec![Arc::new(ipod.clone())]);
        ui.ask();
        ui.key(Key::Enter, &mut acts);
        assert!(acts.len() == 1 && ui.question.is_some(), "no room");
        ui.key(Key::Escape, &mut acts);
        ui.can_convert = false;
        ui.ask();
        assert!(ui.question.as_ref().is_some_and(|q| q.all.cannot == all - 1 && !q.all.is_good()));
        ipod.refuses = Some("Not this one".into());
        ui.set_ipods(vec![Arc::new(ipod)]);
        ui.ask();
        assert!(ui.question.is_none() && ui.message.as_ref().unwrap().0 == "Not this one");

        // Of two, the one that was looked at.
        let mut other = sample(Path::new("Y:/"), 6);
        ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6)), Arc::new(other.clone())]);
        for (look, asked) in [(1, "Y:/"), (0, "X:/"), (1, "Y:/")] {
            ui.show_ipod(look);
            ui.show(View::Songs);
            ui.ask();
            assert_eq!(ui.question.take().unwrap().ipod.root, Path::new(asked));
        }
        other.refuses = Some("Not this one".into());
        ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6)), Arc::new(other)]);
        ui.ask();
        assert_eq!(ui.question.take().unwrap().ipod.root, Path::new("X:/"));

        // While it copies: no second time, and no ejecting.
        ui.show_ipod(0);
        ui.copying = Some(Progress { to: Some("X".into()), root: "X:/".into(), done: 0, of: 2, ..Progress::default() });
        let (eject, stop) = (button(&ui), ui.places().stop);
        assert!(click(&mut ui, eject).is_empty());
        assert!(matches!(&click(&mut ui, stop)[..], [Act::StopCopying]));
        ui.copying = None;
        assert!(matches!(&click(&mut ui, eject)[..], [Act::Eject(_)]));
    }

    #[test]
    fn times() {
        assert_eq!([clock(0.0), clock(59.9), clock(600.0), clock(3661.0), clock(-1.0)], ["0:00", "0:59", "10:00", "1:01:01", "0:00"]);
    }
}
