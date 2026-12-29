//! The window, and everything between it, the player and the files.

use crate::draw::Canvas;
use crate::care::{self, Care, Seen};
use crate::change::{Change, Changing, Edit};
use crate::clipboard;
use crate::album;
use crate::copy::{self, Copying, Kind, Order, Outcome, Piece, Told, Wanted};
use crate::fetch;
use crate::films;
use crate::phone;
use crate::photo;
use crate::reel::Reel;
use crate::remote::{self, Asked, Does};
use crate::renew;
use crate::ipod::{self, Ask, Ipod, News, Sign};
use crate::library::{self, Found, Scanner, Track};
use crate::look::Style;
use crate::lists::Lists;
use crate::plays::{Ear, Plays};
use crate::media::{Media, Wish};
use crate::queue::{Do, Queue, Repeat};
use crate::settings::{self, OnPhone, Settings};
use crate::smart::Smarts;
use crate::text::Text;
use crate::ui::mini::{WIDE, WIDTHS};
use crate::ui::{Act, Dirty, Flyout, Hit, Key, Place, Progress, STRIP, Ui, View};
use crate::words::{self, count, known, say, t};
use crate::{cover, days, once};
use crate::art::{self, Album};
use crate::cover::Loader;
use crate::discord::Discord;
use crate::lyrics::{self, Answer, Kept, Other};
use image::RgbaImage;
use mixtape_player::output::Speakers;
use mixtape_player::{Event, Player};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Fullscreen, Icon, ResizeDirection, Window, WindowButtons, WindowId, WindowLevel};

/// So long covers that couldn't be got are left alone.
const LOOKS_AGAIN: Duration = Duration::from_secs(120);

/// From the other threads.
enum Msg {
    Player(Event),
    /// A media key, or the like.
    Wish(Wish),
    Found(Found),
    Cover(PathBuf, Option<RgbaImage>),
    /// The words of a song: for the how manyth question; and others that it could have.
    Words(u64, Answer),
    Others(u64, Option<Vec<Other>>),
    /// One has come from the internet.
    Art(Album),
    Discord(crate::discord::State),
    Phone(phone::Told),
    /// The watch in VR wants to know something, or to do something.
    Asked(Asked),
    /// The video that plays has another picture.
    Picture,
    /// A small one.
    Thumb((String, u32), Option<tiny_skia::Pixmap>),
    /// All that are connected.
    Ipods(News),
    Copy(Told),
    /// An iPod's list was changed, or why it wasn't.
    Changed(Result<String, String>),
    /// Chosen, or not.
    Folder(Option<PathBuf>),
    /// What was dropped on this iPod's page.
    Dropped(PathBuf, Vec<Arc<Track>>),
    Converter(Option<PathBuf>),
    /// Photos or videos for the iPod there.
    More(PathBuf, Kind, Vec<PathBuf>),
    /// What came of something for that iPod.
    Care(PathBuf, Care, Result<Seen, String>),
    /// Where the report of an iPod is now, or why it isn't; None if nobody wants it any more.
    Report(Option<Result<PathBuf, String>>),
    /// Windows ends.
    Leaving,
    /// Mixtape was started once more: this one is to be seen.
    #[cfg(not(windows))]
    Come,
}

/// The bars move so often.
const BARS: Duration = Duration::from_millis(33);

/// What changed is saved so long after: a computer can be switched off without a word.
const KEEP: Duration = Duration::from_secs(2);

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct App {
    proxy: EventLoopProxy<Msg>,
    data: PathBuf,
    settings: Settings,
    ui: Ui,
    text: Text,
    player: Player,
    queue: Queue,
    scanner: Scanner,
    library: Vec<Arc<Track>>,
    ipods: Vec<Arc<Ipod>>,
    /// The thread that looks for them.
    ask: Sender<Ask>,
    /// The playlists of this computer.
    lists: Lists,
    smarts: Smarts,
    /// How often its songs were heard, and their stars; and whether the present one counts by now.
    plays: Plays,
    ear: Ear,
    copying: Option<Copying>,
    /// The playlists of this computer that are to be made of the songs that come from an iPod.
    wanted: Vec<Wanted>,
    /// What is being changed on an iPod, with the songs that are deleted; and what is still to be changed.
    changing: Option<(PathBuf, Changing, HashSet<PathBuf>, Change)>,
    changes: VecDeque<(PathBuf, Change)>,
    /// The iPod that was pulled out while songs were copied to it: that has been said.
    lost: Option<PathBuf>,
    /// Close when that is done.
    closing: bool,
    /// Notes that are being written to an iPod, or deleted.
    noting: Vec<(Care, JoinHandle<()>)>,
    window: Option<(Rc<Window>, Surface)>,
    /// The small one, if that is there instead; and where it was before it had to come up for what opened under it, and
    /// where it came to.
    mini: Option<(Rc<Window>, Surface)>,
    lifted: Option<(i32, i32)>,
    /// Where the mouse was in the big one: nothing is said of it if it is still there when that comes back.
    left_at: (f32, f32),
    dirty: Dirty,
    /// When the line under the song was painted last.
    drawn: Instant,
    /// When the bars were moved last.
    heard: Instant,
    loader: Loader,
    /// What it shows; and the pipe that leads there.
    discord: Option<Discord>,
    pipe: String,
    /// Answers the phones; when its code counts; whether its page is there; and whether the folders were read since the
    /// start, so that it can be said what is in them.
    phone: Option<phone::Server>,
    door: Arc<phone::Door>,
    phone_page: bool,
    scanned: bool,
    /// Counted up with every change of the songs and playlists, and of the words of the song that plays.
    shelf: u64,
    found_words: u64,
    /// Something has played since the start: until then there is nothing to show.
    played: bool,
    /// When covers that were given up were looked for again.
    looked: Instant,
    /// Where the words of songs are kept, and the how manyth time some are looked for.
    kept: Kept,
    words: Arc<AtomicU64>,
    /// The songs that were heard, the last one first.
    past: Vec<Arc<Track>>,
    /// It gets quieter, and pauses then.
    ebbs: Option<Instant>,
    mouse: (f32, f32),
    clicked: (Instant, (f32, f32)),
    /// The same of a click that chose from a menu, or brought up a question or answered it.
    asked: (Instant, (f32, f32)),
    keys: ModifiersState,
    /// The key that is held went down while a note was written.
    in_text: bool,
    choosing: bool,
    /// Then Windows knows the folder.
    has_chosen: bool,
    /// The picture of a video that plays, and which song that is for the player. And whether the window is as large as the
    /// screen, and the mouse out of sight.
    reel: Option<(Reel, Arc<AtomicU64>)>,
    full: bool,
    /// Where the window was before, if it was maximized: it has to be told, or it stays over the taskbar.
    before_full: Option<[i32; 4]>,
    hides_mouse: bool,
    /// For tests: where nobody is disturbed.
    away: bool,
    with_media: bool,
    media: Option<Media>,
    /// Since when something of the settings isn't saved; and the window may have another place since they were looked at.
    unsaved: Option<Instant>,
    moved: bool,
    /// Files that were let go over the window; they come one by one.
    dropped: Vec<PathBuf>,
}

/// `ipods` are folders to take for iPods, besides the drives that are some.
#[allow(clippy::too_many_arguments)]
pub fn run(settings: Settings, lists: Lists, smarts: Smarts, plays: Plays, data: PathBuf, kept: Kept, ipods: Vec<PathBuf>, away: bool, media: bool) {
    #[cfg(windows)]
    let events = EventLoop::<Msg>::with_user_event().build();
    // Wayland lets no window say where it is, or stay above others, and brings no files that are dropped. X11 is there
    // beside it nearly everywhere.
    #[cfg(not(windows))]
    let events = {
        let mut one = EventLoop::<Msg>::with_user_event();
        let is_there = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        if is_there("DISPLAY") && !is_there("MIXTAPE_WAYLAND") {
            winit::platform::x11::EventLoopBuilderExtX11::with_x11(&mut one);
        }
        one.build()
    };
    let events = events.expect("an event loop");
    let proxy = events.create_proxy();
    let tell = proxy.clone();
    let player = Player::new(Speakers::default(), Some(data.join("levels.txt")), move |e| drop(tell.send_event(Msg::Player(e))));
    let tell = proxy.clone();
    let ask = ipod::watch(ipods, data.clone(), move |news| drop(tell.send_event(Msg::Ipods(news))));
    let mut app = App::new(settings, lists, smarts, plays, data, kept, proxy, player, ask);
    (app.away, app.with_media) = (away, media);
    app.let_phones_in();
    app.let_remote_in();
    #[cfg(not(windows))]
    {
        let (ask, proxy, called) = (app.ask.clone(), app.proxy.clone(), app.proxy.clone());
        ipod::listen(Box::new(move |sign| match sign {
            Sign::Plugged => drop(ask.send(Ask::Look)),
            Sign::Leaving => drop(proxy.send_event(Msg::Leaving)),
        }));
        once::when_called(move || drop(called.send_event(Msg::Come)));
        if media {
            let proxy = app.proxy.clone();
            app.media = Media::new(move |w| drop(proxy.send_event(Msg::Wish(w))));
            if let (Some(media), Some(track)) = (&app.media, &app.ui.now.track) {
                media.show_song(track, None);
            }
        }
    }
    let _ = events.run_app(&mut app);
}

fn ui(settings: &Settings, library: &[Arc<Track>], lists: &Lists, size: (f32, f32), scale: f32) -> Ui {
    let mut ui = Ui::new(scale, size, settings.sort);
    ui.folders = settings.folders.clone();
    ui.converter = copy::ffmpeg(settings.ffmpeg.as_deref());
    ui.sharp = settings.sharp.unwrap_or(false);
    // What came from the other Mixtape is known by the lists' names.
    let number = |known: &str| {
        let (before, name) = known.split_once(':')?;
        lists.show(&[]).iter().filter(|l| l.name == name).nth(before.parse().ok()?).map(|l| crate::ui::picture_key(&None, l.pid))
    };
    let pictures = settings.pictures.iter().flatten().filter_map(|(k, id)| Some((k.strip_prefix(settings::BY_NAME).map_or(Some(k.clone()), number)?, *id)));
    ui.list_pictures = pictures.collect();
    ui.takes_words = settings.words.unwrap_or(true);
    ui.phone = settings.phone.clone().unwrap_or_default();
    ui.can_convert = ui.converter.is_some();
    ui.tall = !settings.compact.unwrap_or(false);
    (ui.cards, ui.left, ui.flow_mode) = (settings.cards, settings.left, settings.flow.min(2));
    ui.now.volume = settings.volume;
    ui.now.muted = settings.muted;
    ui.now.shuffle = settings.shuffle;
    ui.sound = settings.sound.clone().unwrap_or_default();
    ui.side = settings.side;
    ui.online = settings.online.unwrap_or(true);
    (ui.finds_covers, ui.discord) = (settings.covers.unwrap_or(true), settings.discord.clone().unwrap_or_default());
    ui.look.coarse = settings.coarse;
    ui.set_look(Style::named(settings.look.as_deref().unwrap_or_default()), settings.background.as_deref().unwrap_or("Midnight"), settings.accent.as_deref().unwrap_or("Blue"));
    ui.set_tracks(library.to_vec());
    ui.set_lists(lists.show(library));
    ui
}

fn repeat(n: u8) -> Repeat {
    [Repeat::Off, Repeat::All, Repeat::One][n as usize % 3]
}

impl App {
    #[allow(clippy::too_many_arguments)]
    fn new(settings: Settings, lists: Lists, smarts: Smarts, plays: Plays, data: PathBuf, kept: Kept, proxy: EventLoopProxy<Msg>, player: Player, ask: Sender<Ask>) -> App {
        let mut library = library::load(&data.join("library.json"));
        plays.put_on(&mut library);
        let mut ui = ui(&settings, &library, &lists, (0.0, 0.0), 1.0);
        ui.now.repeat = repeat(settings.repeat);
        ui.data.clone_from(&data);
        ui.show(View::Home);
        let random = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let now = Instant::now();
        let tell = proxy.clone();
        let loader = Loader::new(move |key, picture| drop(tell.send_event(Msg::Thumb(key, picture))));
        let mut app = App {
            queue: Queue::new(settings.shuffle, repeat(settings.repeat), random),
            proxy, data, kept, words: Arc::default(), settings, ui, text: Text::new(), player, scanner: Scanner::default(), library, ipods: vec![], ask, lists, smarts, plays, ear: Ear::default(), copying: None, wanted: vec![], changing: None, changes: VecDeque::new(), lost: None, closing: false, noting: vec![], window: None, mini: None, lifted: None, left_at: (-1.0, -1.0), dirty: Dirty::All, drawn: now, heard: now, loader, discord: None, phone: None, door: Arc::default(), phone_page: false, scanned: false, shelf: 1, found_words: 0, pipe: std::env::var("MIXTAPE_DISCORD_PIPE").unwrap_or("discord-ipc".into()), played: false, looked: Instant::now(), past: vec![], ebbs: None,
            mouse: (0.0, 0.0), clicked: (now, (-99.0, -99.0)), asked: (now, (-99.0, -99.0)), keys: ModifiersState::empty(), in_text: false, choosing: false, has_chosen: false, reel: None, full: false, before_full: None, hides_mouse: false, away: false, with_media: false, media: None, unsaved: None, moved: false, dropped: vec![],
        };
        app.set_volume();
        app.set_sound();
        // Once they are there, the lists are known by their numbers.
        if app.settings.pictures.iter().flatten().any(|(k, _)| k.starts_with(settings::BY_NAME)) && !app.lists.show(&[]).is_empty() {
            app.settings.pictures = Some(app.ui.list_pictures.clone());
            app.keep();
        }
        app.ui.smarts.clone_from(&app.smarts.all);
        // Where it was the last time, waiting for the button.
        if let Some((path, at)) = app.settings.last.clone() {
            let songs = app.ui.all_songs();
            if let Some(i) = songs.iter().position(|t| t.path == path) {
                let all = app.queue.play(songs, i, at, false);
                app.does(all);
                app.new_song();
                app.ui.now.at = at;
            }
        }
        app.scan();
        let tell = app.proxy.clone();
        art::begin(&app.data, move |album| drop(tell.send_event(Msg::Art(album))));
        art::allow(app.ui.finds_covers);
        app.join_discord();
        app
    }

    /// Discord is told what plays from now on, or nothing any more.
    fn join_discord(&mut self) {
        let (d, tell) = (self.ui.discord.clone(), self.proxy.clone());
        self.discord = (d.on && !d.id.is_empty()).then(|| Discord::new(&d.id, d.cover, self.pipe.clone(), move |s| drop(tell.send_event(Msg::Discord(s)))));
        self.ui.discord_is = Default::default();
    }

    /// Phones may come in from now on, or not any more. In a test only if it says where.
    fn let_phones_in(&mut self) {
        let at = match std::env::var("MIXTAPE_PHONE") {
            Ok(at) => at.parse().ok(),
            Err(_) => (!self.away).then(|| SocketAddr::from(([0, 0, 0, 0], phone::PORT))),
        };
        let Some(at) = at.filter(|_| self.ui.phone.on) else {
            self.phone = None;
            return;
        };
        if !self.ui.phone.link.is_whole() {
            self.ui.phone.link = phone::Link::new();
            self.settings.phone = Some(self.ui.phone.clone());
            self.keep();
        }
        match &self.phone {
            Some(phone) => phone.set_link(self.ui.phone.link.clone()),
            None => {
                let tell = self.proxy.clone();
                self.phone = Some(phone::Server::new(at, self.ui.phone.link.clone(), self.door.clone(), self.data.join("phone.json"), move |told| drop(tell.send_event(Msg::Phone(told)))));
                self.tell_phone();
            }
        }
    }

    /// Another program of whoever is signed in may ask what plays, and press the buttons.
    fn let_remote_in(&self) {
        let pipe = std::env::var("MIXTAPE_REMOTE").ok().or_else(|| (!self.away).then(|| remote::PIPE.into()));
        if let Some(pipe) = pipe {
            let tell = self.proxy.clone();
            remote::begin(pipe, move |asked| drop(tell.send_event(Msg::Asked(asked))));
        }
    }

    /// The iPod whose songs are shown there: the first one that has any. None: those of this computer.
    fn served(&self) -> Option<&Arc<Ipod>> {
        self.ipods.iter().find(|i| !i.songs.is_empty())
    }

    fn answer(&mut self, ask: remote::Ask, events: &ActiveEventLoop) -> remote::Said {
        use remote::{Ask, Said};
        let which = self.shelf << 8 | (self.ui.sort.0 as u64) << 1 | self.ui.sort.1 as u64;
        match ask {
            Ask::Name => {
                let here = || (!self.settings.folders.is_empty()).then(|| "Local Music".into());
                Said::Name(self.served().map(|i| i.name.clone()).or_else(here))
            }
            Ask::State => {
                let (now, p) = (&self.ui.now, self.player.position());
                Said::State(remote::State {
                    song: now.track.clone(),
                    stars: now.track.as_ref().map_or(0, |t| self.ui.stars_of(t)),
                    playing: now.playing,
                    at: if p.id == Some(self.queue.id()) { p.at } else { now.at },
                    seconds: now.seconds,
                    volume: if now.muted { 0.0 } else { now.volume },
                    shuffle: now.shuffle,
                    repeat: now.repeat,
                    queue: self.seen_queue(),
                    songs: which,
                    words: (self.found_words, (self.shift() * 1000.0).round() as i32),
                })
            }
            Ask::Songs => {
                let (mut songs, mut lists) = match self.served() {
                    Some(ipod) => (ipod.songs.clone(), ipod.playlists.clone()),
                    None => (self.library.clone(), self.lists.show(&self.library)),
                };
                // Those whose files are gone can't be played there either.
                songs.retain(|t| !t.gone);
                lists.iter_mut().for_each(|l| l.songs.retain(|t| !t.gone));
                Said::Songs(remote::Songs { which, songs: self.ui.sorted(songs), lists: lists.into_iter().map(|l| (l.key(), l)).collect() })
            }
            Ask::Words => Said::Words(self.ui.now.track.clone().map(|t| (t, self.kept.clone(), (self.shift() * 1000.0).round() as i32))),
            Ask::Do(what) => Said::Done(self.obey(what, events)),
        }
    }

    /// What waits and what comes after that, as in the window.
    fn seen_queue(&self) -> Vec<Arc<Track>> {
        let mut all = self.queue.waiting();
        all.extend(self.queue.coming(remote::QUEUE.saturating_sub(all.len())));
        all
    }

    /// The same as the buttons and menus of the window do.
    fn obey(&mut self, what: Does, events: &ActiveEventLoop) -> Result<(), String> {
        let (is_playing, waiting, seen) = (self.ui.now.track.is_some(), self.queue.waiting().len(), self.seen_queue().len());
        let there = |i: usize| if i < seen { Ok(()) } else { Err("no such queue entry".to_string()) };
        let act = match what {
            Does::Play(_) if !is_playing => return Err("nothing is loaded - playSongs starts something".into()),
            Does::Play(want) if want == Some(self.ui.now.playing) => return Ok(()),
            Does::Play(_) => Act::Toggle,
            Does::Step(_) | Does::Seek(_) | Does::Rate(_) if !is_playing => return Err("nothing is playing".into()),
            Does::Step(forward) => Act::Step(forward),
            Does::Seek(at) => Act::Seek(at.max(0.0)),
            Does::Volume(volume) => Act::Volume(volume),
            Does::Shuffle(on) if on == self.ui.now.shuffle => return Ok(()),
            Does::Shuffle(_) => Act::Shuffle,
            Does::Repeat(which) => {
                for _ in 0..2 {
                    if self.ui.now.repeat != which {
                        self.act(Act::Repeat, events);
                    }
                }
                return Ok(());
            }
            Does::Songs(ids, start) => {
                let first = ids.get(start).ok_or("start is outside the list")?;
                let all = self.named(&ids);
                let song = all[start].clone().ok_or_else(|| format!("no such song: {first}"))?;
                if song.gone || !song.path.is_file() {
                    return Err("the song's file can't be found".into());
                }
                let there = |all: &[Option<Arc<Track>>]| all.iter().flatten().filter(|t| !t.gone).cloned().collect::<Vec<_>>();
                let all = self.queue.play(there(&all), there(&all[..start]).len(), 0.0, true);
                self.wake();
                self.does(all);
                self.new_song();
                self.ui.now.playing = true;
                self.dirty = Dirty::All;
                return Ok(());
            }
            Does::Add(ids, first) => match self.named(&ids).into_iter().flatten().filter(|t| !t.gone).collect::<Vec<_>>() {
                songs if songs.is_empty() => return Err("no such songs".into()),
                songs => Act::Queue(songs, first),
            },
            Does::Drop(None) => {
                let all = self.queue.drop_all();
                self.does(all);
                self.dirty = Dirty::All;
                return Ok(());
            }
            Does::Drop(Some(i)) => there(i).map(|_| Act::QueueDrop(i))?,
            Does::Move(from, to) => there(from.max(to)).map(|_| Act::QueueMove(from, to))?,
            Does::Jump(i) => there(i).map(|_| if i < waiting { Act::QueuePlay(i, true) } else { Act::QueuePlay(i - waiting, false) })?,
            Does::Rate(n) => {
                let Some(song) = self.ui.now.track.clone() else { return Ok(()) };
                match self.ipod_with(&song).map(|i| i.root.clone()) {
                    None => Act::Rate(song, n),
                    Some(_) if song.more.is_none() => return Err("this song can't be rated".into()),
                    Some(root) => match self.ui.why_not(&root) {
                        Some(why) => return Err(why),
                        None => Act::Change(Some(root), Change::Edit(vec![song], Edit { stars: Some(n), ..Edit::default() })),
                    },
                }
            }
        };
        self.act(act, events);
        self.dirty = Dirty::All;
        Ok(())
    }

    /// The songs with these names, wherever they are.
    fn named(&self, ids: &[String]) -> Vec<Option<Arc<Track>>> {
        let all: HashMap<String, &Arc<Track>> = self.library.iter().chain(self.ipods.iter().flat_map(|i| i.songs.iter().chain(&i.files))).map(|t| (remote::id(t), t)).collect();
        ids.iter().map(|id| all.get(id).map(|t| Arc::clone(t))).collect()
    }

    /// The songs and playlists of this computer are other ones now.
    fn tell_phone(&self) {
        if let Some(phone) = &self.phone {
            phone.set_songs(match () {
                () if self.settings.folders.is_empty() => Err("no library"),
                () if !self.scanned => Err("scanning"),
                () => Ok((self.library.clone(), self.lists.show(&self.library))),
            });
        }
    }

    /// Its code counts while it can be seen.
    fn watch_phone_page(&mut self) {
        let shown = self.ui.has_phone_page();
        if shown != self.phone_page {
            self.phone_page = shown;
            self.door.show(shown);
            if shown {
                (self.ui.phone_at, self.ui.phone_used) = (phone::address(), false);
            }
            self.dirty = Dirty::All;
        }
    }

    /// Get the picture of the song that plays.
    fn find_cover(&self, track: Arc<Track>) {
        let (proxy, others) = (self.proxy.clone(), self.ui.album_of(&track));
        std::thread::spawn(move || {
            // In the lists it has that of its album as well.
            let cover = cover::find(&track, &others);
            let _ = proxy.send_event(Msg::Cover(track.path.clone(), cover));
        });
    }

    // ---- the player ----

    fn does(&mut self, all: Vec<Do>) {
        for d in all {
            match d {
                Do::Start(song, at, playing) => self.player.start(song, at, playing),
                Do::Next(song) => self.player.set_next(song),
            }
        }
        self.show_queue();
    }

    fn show_queue(&mut self) {
        self.ui.set_queue(self.queue.waiting(), self.queue.coming(30), &self.past);
    }

    fn play(&mut self, songs: Vec<Arc<Track>>, index: usize) {
        let all = self.queue.play(songs, index, 0.0, true);
        self.does(all);
        self.new_song();
        self.ui.now.playing = true;
    }

    fn add_to_queue(&mut self, songs: Vec<Arc<Track>>, before: Option<usize>) {
        let first = before == Some(0);
        if self.queue.current().is_none() {
            return self.play(songs, 0);
        }
        self.ui.say(match (&songs[..], first) {
            ([], _) => return,
            ([one], true) => say!("“{}” plays next", one.title),
            ([one], false) => say!("“{}” was added to the queue", one.title),
            (all, true) => say!("{} songs play next", all.len()),
            (all, false) => say!("{} songs were added to the queue", all.len()),
        });
        let all = self.queue.add_at(songs, before);
        self.does(all);
    }

    /// Another song is the current one: show it, remember it, find its picture.
    fn new_song(&mut self) {
        let Some(track) = self.queue.current().cloned() else { return };
        self.show_film(Some(track.clone()).filter(|t| t.film));
        self.dirty = Dirty::All;
        self.ui.now.at = 0.0;
        self.ui.now.seconds = track.seconds;
        let before = self.ui.now.track.clone();
        if before.as_ref().is_some_and(|t| t.path == track.path) {
            return;
        }
        if let Some(before) = before.filter(|t| !t.film) {
            self.past.retain(|t| t.path != before.path);
            self.past.insert(0, before);
            self.past.truncate(100);
        }
        // An iPod's song isn't there the next time, most likely.
        if self.ipod_with(&track).is_none() {
            self.settings.last = Some((track.path.clone(), 0.0));
            self.keep();
        }
        if let Some(media) = &self.media {
            media.show_song(&track, None);
        }
        self.ui.now.track = Some(track.clone());
        self.name_windows(&title(Some(&track)));
        self.find_cover(track);
        self.show_queue();
        if self.ui.no_words() && self.reel.is_none() {
            self.find_words(false);
        }
    }

    /// The picture of a video that plays; or none any more.
    fn show_film(&mut self, film: Option<Arc<Track>>) {
        self.reel = None;
        let Some(film) = film.filter(|_| self.mini.is_none()) else {
            self.ui.close_screen();
            return;
        };
        let (whose, proxy, clock) = (Arc::new(AtomicU64::new(self.queue.id())), self.proxy.clone(), self.player.clock());
        let mine = whose.clone();
        // While it is being opened, the player still tells of the song before.
        let clock = move || Some(clock.position()).filter(|p| p.id == Some(mine.load(Relaxed))).map(|p| (p.at, p.playing));
        self.reel = Some((Reel::open(film.path.clone(), clock, move || drop(proxy.send_event(Msg::Picture))), whose));
        self.ui.open_screen();
        self.dirty = Dirty::All;
    }

    /// The window as the video wants it. Whoever closes its picture doesn't want to hear it either.
    fn follow_screen(&mut self) {
        if let Some((_, whose)) = &self.reel {
            whose.store(self.queue.id(), Relaxed);
            if !self.ui.has_screen() {
                self.reel = None;
                if self.ui.now.playing && self.mini.is_none() {
                    self.ui.now.playing = false;
                    self.player.set_playing(false);
                }
                self.dirty = Dirty::All;
            }
        }
        let full = self.ui.is_full();
        if let Some((window, _)) = &self.window {
            if full != self.full && !self.away {
                if full {
                    let place = window.outer_position().map(|p| [p.x, p.y, window.outer_size().width as i32, window.outer_size().height as i32]);
                    self.before_full = place.ok().filter(|_| window.is_maximized());
                }
                window.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
                #[cfg(windows)]
                if let Some(place) = self.before_full.take_if(|_| !full && window.is_maximized()) && let Some(handle) = handle(window) {
                    crate::system::put_window(handle, place);
                }
            }
            let hides = full && !self.ui.has_controls();
            if hides != self.hides_mouse {
                window.set_cursor_visible(!hides);
                self.hides_mouse = hides;
            }
        }
        if full != self.full || self.ui.controls_change() {
            self.full = full;
            self.dirty = Dirty::All;
        }
    }

    /// The words of the song that plays.
    /// `again`: somebody has asked for it, although there was nothing the last time.
    fn find_words(&self, again: bool) {
        let Some(track) = self.ui.now.track.clone() else { return };
        let (proxy, kept, online, count) = (self.proxy.clone(), self.kept.clone(), self.ui.online, self.words.clone());
        let mine = count.fetch_add(1, Relaxed) + 1;
        std::thread::spawn(move || {
            let answer = lyrics::find(&track, &kept, online, again, &|| count.load(Relaxed) == mine);
            let _ = proxy.send_event(Msg::Words(mine, answer));
        });
    }

    fn find_other_words(&self) {
        let Some(track) = self.ui.now.track.clone() else { return };
        let (proxy, mine) = (self.proxy.clone(), self.words.load(Relaxed));
        std::thread::spawn(move || drop(proxy.send_event(Msg::Others(mine, lyrics::others(&track)))));
    }

    /// By how much the words of the song that plays come later.
    fn shift(&self) -> f64 {
        let key = self.ui.now.track.as_ref().map(|t| lyrics::song_key(t));
        key.and_then(|k| self.settings.shifts.get(&k)).map_or(0.0, |ms| *ms as f64 / 1000.0)
    }

    fn player_says(&mut self, event: Event) {
        // The iPod was pulled out: Windows says so a little later. No use in trying the next songs.
        let here = |s: &App| s.queue.current().and_then(|t| s.ipod_with(t)).is_none_or(|i| i.root.is_dir());
        if matches!(event, Event::Failed { .. }) && !here(self) {
            let _ = self.ask.send(Ask::Look);
            return self.forget_song();
        }
        let (all, failed) = self.queue.event(&event);
        let starts = all.iter().any(|d| matches!(d, Do::Start(..)));
        self.does(all);
        if starts || matches!(event, Event::Started(_)) {
            self.new_song();
        }
        if let (Some(track), Event::Failed { why, .. }) = (failed, &event) {
            self.ui.say(say!("Can't play “{}”: {}", track.title, known(why.to_string())));
        }
        match event {
            Event::NoOutput(_) => self.ui.say(t("There is no sound output. Paused.").into()),
            Event::Ended => {
                self.show_film(None);
                // "Play" begins the same one anew then.
                self.ear = Ear::default();
                self.save();
            }
            _ => {}
        }
        self.dirty = Dirty::All;
    }

    /// Ask the player where it is. True if that looks different.
    fn look_at_player(&mut self) -> bool {
        if self.ui.now.track.is_none() {
            return false; // what it had may still be there for a moment
        }
        let p = self.player.position();
        let now = &mut self.ui.now;
        let before = (now.playing, now.at, now.seconds);
        if p.id.is_some() {
            now.playing = p.playing;
        }
        // While a song is being opened, the player still tells of the one before.
        if p.id == Some(self.queue.id()) {
            now.at = p.at;
            now.seconds = p.seconds.unwrap_or(now.seconds);
        }
        before != (now.playing, now.at, now.seconds)
    }

    /// Count the song once enough of it was heard. When to look again for that, if nothing else happens.
    fn listen(&mut self, now: Instant) -> Option<Duration> {
        let track = self.ui.now.track.clone()?;
        let p = self.player.position();
        let (counts, left) = self.ear.listen(now, p.id, p.playing, p.at, p.seconds.unwrap_or(track.seconds));
        // An iPod counts for itself.
        if counts && self.ipod_with(&track).is_none() {
            self.plays.heard(&track.path, days::now());
            self.look_up(&track.path);
        }
        left.map(|s| Duration::from_secs_f64(s + 0.05))
    }

    /// Something else is known now of a song of this computer.
    fn look_up(&mut self, path: &Path) {
        self.keep();
        let same = self.library.iter_mut().filter(|t| t.path == path);
        let new: Vec<_> = same.flat_map(|t| self.plays.put_on(std::slice::from_mut(t))).collect();
        let songs: HashMap<&Path, &Arc<Track>> = new.iter().map(|t| (t.path.as_path(), t)).collect();
        self.queue.renew(&songs);
        self.past.iter_mut().chain(&mut self.ui.now.track).for_each(|t| if let Some(new) = songs.get(t.path.as_path()) { *t = Arc::clone(new) });
        self.ui.renew(&songs);
        self.show_queue();
        self.tell_phone();
        self.dirty = Dirty::All;
    }

    fn set_volume(&self) {
        self.player.set_volume(if self.settings.muted { 0.0 } else { self.settings.volume });
    }

    fn set_sound(&self) {
        let sound = &self.ui.sound;
        self.player.set_eq(sound.eq.then_some(sound.bands));
        self.player.set_fade(if sound.fade { sound.fade_seconds as f64 } else { 0.0 });
        self.player.set_even(sound.even);
        self.player.set_mono(sound.mono);
    }

    /// The timer: near its end it gets quieter, and then it pauses.
    fn sleep(&mut self, now: Instant) -> Option<Duration> {
        let long = Duration::from_secs_f32(mixtape_player::EBB);
        if let Some(until) = self.ebbs {
            // Paused, or another song begun: somebody is awake.
            if now < until && self.ui.now.playing {
                return Some(until - now);
            }
            self.ebbs = None;
            if self.ui.now.playing {
                self.ui.now.playing = false;
                self.player.set_playing(false);
                self.save();
            }
            // Only once nothing is heard any more.
            std::thread::sleep(Duration::from_millis(30));
            self.player.set_ebb(false);
            self.dirty = Dirty::All;
            return None;
        }
        let (_, until) = self.ui.sleeps?;
        if now + long < until {
            return Some(until - long - now);
        }
        self.ui.sleeps = None;
        self.dirty = Dirty::All;
        if !self.ui.now.playing {
            return None;
        }
        self.player.set_ebb(true);
        self.ebbs = Some(now + long);
        Some(long)
    }

    /// Whoever does something with the music is awake.
    fn wake(&mut self) {
        if self.ebbs.take().is_some() {
            self.player.set_ebb(false);
        }
    }

    // ---- the files ----

    fn scan(&mut self) {
        if self.settings.folders.is_empty() && self.library.is_empty() && self.ui.scanning.is_none() {
            return;
        }
        self.ui.scanning = Some((0, 0));
        self.dirty = Dirty::All;
        let proxy = self.proxy.clone();
        self.scanner.start(self.settings.folders.clone(), self.library.clone(), move |f| drop(proxy.send_event(Msg::Found(f))));
    }

    fn found(&mut self, found: Found) {
        let (mut tracks, done) = match found {
            Found::Some(tracks, of) => {
                self.ui.scanning = Some((tracks.len(), of));
                (tracks, false)
            }
            Found::All(tracks) => {
                self.ui.scanning = None;
                (tracks, true)
            }
        };
        self.plays.put_on(&mut tracks);
        // Songs that are known already stay in sight until all is read.
        if done || tracks.len() > self.library.len() {
            let same = self.library.len() == tracks.len() && self.library.iter().zip(&tracks).all(|(a, b)| Arc::ptr_eq(a, b));
            if !same {
                self.ui.set_tracks(tracks.clone());
                self.ui.set_lists(self.lists.show(&tracks));
                self.library = tracks;
                if done {
                    let (file, tracks) = (self.data.join("library.json"), self.library.clone());
                    std::thread::spawn(move || library::save(&file, &tracks));
                }
            }
        }
        if done {
            self.ui.look_for_covers();
            self.scanned = true;
            self.shelf += 1;
            self.tell_phone();
        }
        self.dirty = Dirty::All;
    }

    // ---- the iPods ----

    /// The one that this song is on.
    fn ipod_with(&self, track: &Track) -> Option<&Arc<Ipod>> {
        self.ipods.iter().find(|i| track.path.starts_with(&i.root))
    }

    fn see_ipods(&mut self, now: Vec<Arc<Ipod>>) {
        let new = |a: &[Arc<Ipod>], b: &[Arc<Ipod>]| a.iter().find(|a| b.iter().all(|b| a.root != b.root)).cloned();
        let (come, gone) = (new(&now, &self.ipods), new(&self.ipods, &now));
        if let Some(gone) = gone {
            let lost = self.ui.now.track.as_ref().is_some_and(|t| t.path.starts_with(&gone.root));
            if lost {
                self.forget_song();
            }
            let all = self.queue.without(|t| t.path.starts_with(&gone.root));
            self.does(all);
            if self.lost.take().is_none_or(|l| l != gone.root) {
                self.ui.say(if lost { say!("“{}” is no longer connected, so its song stopped", gone.name) } else { say!("“{}” is no longer connected", gone.name) });
            }
        } else if let Some(come) = come {
            self.ui.say(say!("“{}” is connected", come.name));
            // What waits of it can be heard again.
            let all = self.queue.with(|t| t.path.starts_with(&come.root) && t.path.is_file());
            self.does(all);
        }
        // What it says of a song may have changed; or another program has taken some of them.
        if self.ui.now.track.is_some() {
            let before = |i: &Arc<Ipod>| self.ipods.iter().find(|k| k.root == i.root && !Arc::ptr_eq(i, k) && !k.songs.is_empty()).cloned();
            let pairs: Vec<_> = now.iter().filter_map(|i| Some((before(i)?, i))).collect();
            let gone = |(old, new): &(Arc<Ipod>, &Arc<Ipod>)| {
                let there: HashSet<&Path> = new.songs.iter().map(|t| t.path.as_path()).collect();
                old.songs.iter().map(|t| t.path.clone()).filter(|p| !there.contains(p.as_path())).collect::<Vec<_>>()
            };
            // While another program writes the list it may be missing, or cut short.
            let is_whole = |i: &Ipod| i.trouble.is_none() && i.damaged == 0 && !i.songs.is_empty();
            let gone: Vec<PathBuf> = pairs.iter().filter(|(_, new)| is_whole(new)).flat_map(gone).collect();
            if !gone.is_empty() {
                self.let_go(&gone.iter().map(PathBuf::as_path).collect());
            }
        }
        if self.ui.now.track.is_some() {
            let new = now.iter().filter(|i| self.ipods.iter().all(|k| !Arc::ptr_eq(i, k)));
            let songs: HashMap<&Path, &Arc<Track>> = new.flat_map(|i| &i.songs).map(|t| (t.path.as_path(), t)).collect();
            self.queue.renew(&songs);
            let same = self.ui.now.track.as_ref().and_then(|t| songs.get(t.path.as_path()).filter(|n| ***n != *t));
            if let Some(track) = same.map(|t| Arc::clone(t)) {
                if let Some(media) = &self.media {
                    media.show_song(&track, self.ui.cover.as_ref());
                }
                self.name_windows(&title(Some(&track)));
                self.ui.now.track = Some(track);
            }
        }
        self.shelf += (now.len() != self.ipods.len() || now.iter().zip(&self.ipods).any(|(a, b)| !Arc::ptr_eq(a, b) && !a.lists_the_same(b))) as u64;
        self.ipods = now.clone();
        self.ui.set_ipods(now);
        self.dirty = Dirty::All;
    }

    fn change(&mut self, place: Place, change: Change) {
        match place {
            Some(root) => {
                let gone = change.files(&root);
                if !gone.is_empty() {
                    self.let_go(&gone.iter().map(PathBuf::as_path).collect());
                }
                match &change {
                    Change::DeleteSongs(songs) => self.ui.say(match &songs[..] {
                        [one] => say!("Deleting “{}”…", one.title),
                        all if all.iter().all(|t| t.film) => say!("Deleting {} videos…", all.len()),
                        all => say!("Deleting {} songs…", all.len()),
                    }),
                    Change::Cure(_) | Change::Tidy(_) | Change::DeletePhotos(_) | Change::Restore { .. } => self.ui.say(t("Writing to the iPod…").into()),
                    _ => {}
                }
                self.ui.begin(&root, &change);
                self.changes.push_back((root, change));
                self.next_change();
            }
            None => {
                let done = self.lists.apply(&change);
                if let (Change::Delete((pid, _)), Ok(_)) = (&change, &done) && self.ui.list_pictures.remove(&crate::ui::picture_key(&None, *pid)).is_some() {
                    // The next list may get its number.
                    self.settings.pictures = Some(self.ui.list_pictures.clone());
                    self.keep();
                }
                let (Ok(said) | Err(said)) = done;
                self.ui.say(said);
                self.ui.set_lists(self.lists.show(&self.library));
                self.shelf += 1;
                self.tell_phone();
            }
        }
    }

    /// These files are to go, or are gone: they aren't played any more, and if one of them plays, the next song comes.
    fn let_go(&mut self, gone: &HashSet<&Path>) {
        let all = self.queue.without(|t| gone.contains(t.path.as_path()));
        self.does(all);
        if self.ui.now.track.as_ref().is_some_and(|t| gone.contains(t.path.as_path())) {
            let next = self.queue.step(true, 0.0, self.ui.now.playing);
            if next.is_empty() {
                self.forget_song();
            } else {
                self.does(next);
                self.new_song();
            }
        }
    }

    /// One at a time: each reads the list as the one before has left it.
    fn next_change(&mut self) {
        if self.changing.is_none() && let Some((root, change)) = self.changes.pop_front() {
            let proxy = self.proxy.clone();
            let going = change.files(&root).into_iter().collect();
            let own = if let Change::Smart(s) | Change::Refresh(s) = &change { s.pid } else { 0 };
            let smarts = self.smarts.all.iter().filter(|s| s.pid != own).cloned().collect();
            let start = Changing::start(root.clone(), change.clone(), smarts, self.data.clone(), move |done| drop(proxy.send_event(Msg::Changed(done))));
            self.changing = Some((root, start, going, change));
        }
        self.ui.changing = self.changing.iter().map(|c| &c.0).chain(self.changes.iter().map(|c| &c.0)).cloned().collect();
    }

    fn changed(&mut self, mut done: Result<String, String>) {
        let mut root = None;
        if let Some((at, _, kept, change)) = self.changing.take() {
            // It may show already what didn't come to be.
            self.ui.ended(&at, done.is_ok());
            if let Ok(said) = &mut done {
                let is_kept = match change {
                    Change::Smart(smart) => self.smarts.keep(smart),
                    Change::Rename((pid, _), name) => self.smarts.rename(pid, &name),
                    Change::Delete((pid, _)) => self.smarts.forget(pid),
                    _ => true,
                };
                if !is_kept {
                    *said = say!("{}, but its rules can't be saved on this computer", said);
                }
                self.ui.smarts.clone_from(&self.smarts.all);
            } else if !at.is_dir() {
                self.changes.retain(|c| c.0 != at);
            } else if !kept.is_empty() {
                let again = self.queue.with(|t| kept.contains(&t.path));
                self.does(again);
            }
            root = Some(at);
        }
        if done.is_err() {
            // Closing it now, nobody would read why.
            self.closing = false;
        }
        let (Ok(said) | Err(said)) = done;
        self.ui.say(said);
        self.next_change();
        let _ = self.ask.send(root.map_or(Ask::Look, Ask::Written));
        self.dirty = Dirty::All;
    }

    fn is_busy(&self) -> bool {
        self.copying.is_some() || self.changing.is_some() || !self.noting.is_empty()
    }

    fn copy(&mut self, root: PathBuf, order: Order) {
        let Some(ipod) = self.ipods.iter().find(|i| i.root == root).filter(|_| self.copying.is_none()) else { return };
        self.ui.copying = Some(Progress { to: Some(ipod.name.clone()), root: root.clone(), of: order.songs.len(), ..Progress::default() });
        let proxy = self.proxy.clone();
        let order = Order { smarts: self.smarts.all.clone(), words: self.ui.takes_words.then(|| self.kept.clone()), ..order };
        self.copying = Some(Copying::start(root, order, self.ui.converter.clone(), self.data.clone(), move |t| drop(proxy.send_event(Msg::Copy(t)))));
    }

    /// Photos or videos; how many they are turns out on the way.
    fn add_more(&mut self, root: PathBuf, kind: Kind, paths: Vec<PathBuf>) {
        if !self.ui.may_add(&root) || paths.is_empty() {
            return;
        }
        let Some(ipod) = self.ipods.iter().find(|i| i.root == root).filter(|_| self.copying.is_none()) else { return };
        self.ui.copying = Some(Progress { kind, to: Some(ipod.name.clone()), root: root.clone(), ..Progress::default() });
        let (proxy, data, ffmpeg, sharp) = (self.proxy.clone(), self.data.clone(), self.ui.converter.clone(), self.ui.sharp);
        let add = move |stop: &AtomicBool, tell: &dyn Fn(Told)| match kind {
            Kind::Photos => settled(&root, album::add(&root, &paths, stop, tell)),
            _ => settled(&root, films::add(&root, &paths, sharp, ffmpeg.as_deref(), &data, stop, tell)),
        };
        self.copying = Some(Copying::run(add, move |t| drop(proxy.send_event(Msg::Copy(t)))));
    }

    /// Covers or lyrics for the songs that are there.
    fn renew(&mut self, root: PathBuf, kind: Kind) {
        let Some(ipod) = self.ipods.iter().find(|i| i.root == root).filter(|_| self.copying.is_none()) else { return };
        self.ui.copying = Some(Progress { kind, to: Some(ipod.name.clone()), root: root.clone(), ..Progress::default() });
        let (proxy, kept, online) = (self.proxy.clone(), self.kept.clone(), self.ui.online);
        let renew = move |stop: &AtomicBool, tell: &dyn Fn(Told)| settled(&root, if kind == Kind::Covers { renew::covers(&root, stop, tell) } else { renew::words(&root, &kept, online, stop, tell) });
        self.copying = Some(Copying::run(renew, move |t| drop(proxy.send_event(Msg::Copy(t)))));
    }

    fn choose_more(&mut self, root: PathBuf, kind: Kind, folder: bool) {
        let Some((window, _)) = self.window.as_ref().filter(|_| !self.choosing && !self.away) else { return };
        self.choosing = true;
        let photos = kind == Kind::Photos;
        let (title, name, endings) = if photos { (t("Photos for the iPod"), t("Pictures"), &photo::ENDINGS[..]) } else { (t("Videos for the iPod"), t("Videos"), &films::ENDINGS[..]) };
        let mut dialog = rfd::FileDialog::new().set_title(title).set_parent(&**window);
        if let Some(place) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(if photos { "Pictures" } else { "Videos" })).filter(|p| p.is_dir() && !self.has_chosen) {
            dialog = dialog.set_directory(place);
        }
        self.has_chosen = true;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let paths = if folder { dialog.pick_folders() } else { dialog.add_filter(name, endings).pick_files() };
            let _ = proxy.send_event(Msg::More(root, kind, paths.unwrap_or_default()));
        });
    }

    fn fetch(&mut self, root: PathBuf, folder: PathBuf, order: Order) {
        if self.copying.is_some() {
            return;
        }
        self.ui.copying = Some(Progress { root: root.clone(), of: order.songs.len(), ..Progress::default() });
        self.wanted = order.lists.clone();
        let proxy = self.proxy.clone();
        self.copying = Some(fetch::start(root, folder, order, move |t| drop(proxy.send_event(Msg::Copy(t)))));
    }

    /// The songs of an iPod are here. Now its playlists can be made, and the library is read again.
    fn fetched(&mut self, outcome: &mut Outcome) {
        let is_whole = !outcome.stopped && outcome.trouble.is_none();
        for list in std::mem::take(&mut self.wanted) {
            if !is_whole {
                outcome.unfinished.push(list.name);
                continue;
            }
            let here = |p: &Piece| match p {
                Piece::New(from) => outcome.made.get(from).map(|to| Arc::new(Track::at(to.clone()))),
                Piece::There(track) => Some(track.clone()),
            };
            let songs: Vec<_> = list.songs.iter().filter_map(here).collect();
            if songs.is_empty() {
                continue;
            }
            let change = list.known.map_or_else(|| Change::NewList(list.name.clone(), songs.clone()), |id| Change::Add((id, list.name.clone()), songs.clone()));
            match self.lists.apply(&change) {
                Ok(_) => outcome.lists.push(list.name),
                Err(why) => outcome.failed.push((list.name, why)),
            }
        }
        self.ui.set_lists(self.lists.show(&self.library));
        self.shelf += 1;
        self.tell_phone();
        if outcome.copied > 0 {
            self.scan();
        }
    }

    fn copy_says(&mut self, told: Told) {
        self.dirty = Dirty::All;
        let mut outcome = match told {
            Told::Of(n) => return self.ui.copying.iter_mut().for_each(|p| p.of = n),
            Told::Part(part) => return self.ui.copying.iter_mut().for_each(|p| p.part = part),
            Told::At(done, title) => return self.ui.copying.iter_mut().for_each(|p| (p.done, p.title, p.part) = (done, title.clone(), 0.0)),
            Told::Done(outcome) => outcome,
        };
        self.copying = None;
        let (to, root) = self.ui.copying.take().map_or(Default::default(), |p| (p.to, p.root));
        if to.is_none() {
            self.fetched(&mut outcome);
        }
        self.lost = Some(root).filter(|r| outcome.trouble.is_some() && !r.is_dir());
        self.closing &= outcome.trouble.is_none();
        self.ui.settle();
        let _ = self.ask.send(Ask::Look);
        self.ui.say(said(&outcome, to.as_deref()));
    }

    /// Its file is gone for good: nothing is playing, and nothing follows.
    fn forget_song(&mut self) {
        self.show_film(None);
        self.player.stop();
        self.queue.clear();
        (self.ui.now.track, self.ui.now.playing, self.ui.now.at, self.ui.now.seconds) = (None, false, 0.0, 0.0);
        self.ui.set_cover(None);
        self.words.fetch_add(1, Relaxed);
        self.ui.no_words();
        if let Some(media) = &mut self.media {
            media.show_nothing();
        }
        self.name_windows(&title(None));
        self.dirty = Dirty::All;
    }

    /// Something changed that is to be remembered: soon.
    fn keep(&mut self) {
        self.unsaved.get_or_insert_with(Instant::now);
    }

    fn save(&mut self) {
        self.unsaved = None;
        if let (Some((path, at)), Some(track)) = (&mut self.settings.last, &self.ui.now.track)
            && *path == track.path
        {
            *at = self.ui.now.at;
        }
        self.settings.sort = self.ui.sort;
        self.settings.save(&self.data);
        self.plays.save();
    }

    // ---- what a click or key means ----

    fn act(&mut self, act: Act, events: &ActiveEventLoop) {
        self.dirty = Dirty::All;
        if matches!(act, Act::Play(..) | Act::PlayShuffled(_) | Act::Toggle | Act::Step(_) | Act::Seek(_) | Act::Volume(_) | Act::QueuePlay(..) | Act::Sleep(_)) {
            self.wake();
        }
        match act {
            Act::Play(songs, i) => self.play(songs, i),
            Act::PlayShuffled(songs) => {
                if !self.queue.shuffle() {
                    self.act(Act::Shuffle, events);
                }
                let any = (self.heard.elapsed().as_nanos() as usize ^ self.clicked.0.elapsed().as_nanos() as usize) % songs.len().max(1);
                self.play(songs, any);
            }
            Act::Queue(songs, first) => self.add_to_queue(songs, first.then_some(0)),
            Act::QueueAt(songs, place) => self.add_to_queue(songs, Some(place)),
            Act::QueueClear => {
                let all = self.queue.drop_waiting(None);
                self.does(all);
            }
            Act::QueueDrop(i) => {
                let all = self.queue.drop_waiting(Some(i));
                self.does(all);
            }
            Act::QueueMove(from, to) => {
                let all = self.queue.move_waiting(from, to);
                self.does(all);
            }
            Act::QueuePlay(i, is_wished) => {
                let all = self.queue.play_waiting(i, is_wished);
                if !all.is_empty() {
                    self.does(all);
                    self.new_song();
                    self.ui.now.playing = true;
                }
            }
            Act::Side => {
                self.settings.side = self.ui.side;
                self.keep();
            }
            Act::Sleep(minutes) => self.ui.sleeps = (minutes > 0).then(|| (minutes, Instant::now() + Duration::from_secs(minutes as u64 * 60))),
            Act::Words(again) => {
                if self.ui.now.track.is_some() {
                    self.find_words(again);
                }
            }
            Act::WordsOthers => {
                self.ui.say(t("Looking for other lyrics…").into());
                self.find_other_words();
            }
            Act::WordsChoose(text) => {
                if let Some(track) = &self.ui.now.track {
                    lyrics::choose(track, &self.kept, &text);
                    self.ui.no_words();
                    self.find_words(false);
                }
            }
            Act::WordsShift(shift) => {
                if let Some(track) = &self.ui.now.track {
                    let (key, ms) = (lyrics::song_key(track), (shift * 1000.0).round() as i32);
                    if ms == 0 { self.settings.shifts.remove(&key) } else { self.settings.shifts.insert(key, ms) };
                    self.keep();
                }
            }
            Act::Language(language) => {
                self.settings.language = Some(language.into());
                self.keep();
                words::speak(language);
                self.ui.respoken();
                // What is said about them was put together when they were read.
                self.ipods.iter().for_each(|i| drop(self.ask.send(Ask::Written(i.root.clone()))));
            }
            Act::Online => {
                self.settings.online = Some(self.ui.online);
                self.keep();
                if self.ui.online && self.ui.no_words() {
                    self.find_words(false);
                }
            }
            Act::Internet => {
                (self.settings.covers, self.settings.sharp, self.settings.words) = (Some(self.ui.finds_covers), Some(self.ui.sharp), Some(self.ui.takes_words));
                self.keep();
                if art::allow(self.ui.finds_covers) {
                    self.phone.iter().for_each(|p| p.look_for_covers());
                    // Those from the internet come or go.
                    self.ui.forget_covers();
                    if let Some(track) = self.ui.now.track.clone() {
                        self.find_cover(track);
                    }
                }
                if self.settings.discord.as_ref() != Some(&self.ui.discord) {
                    self.settings.discord = Some(self.ui.discord.clone());
                    self.join_discord();
                }
                self.dirty = Dirty::All;
            }
            Act::Phone => {
                self.let_phones_in();
                self.settings.phone = Some(self.ui.phone.clone());
                self.keep();
            }
            Act::Pictures => {
                self.settings.pictures = Some(self.ui.list_pictures.clone());
                self.keep();
            }
            Act::NewLink => {
                self.ui.phone.link = phone::Link::new();
                self.let_phones_in();
                self.settings.phone = Some(self.ui.phone.clone());
                self.keep();
            }
            Act::Rate(track, stars) => {
                self.plays.rate(&track.path, stars);
                self.look_up(&track.path);
            }
            Act::Mini => {
                self.show_film(None);
                self.follow_screen();
                self.change_window(events);
            }
            Act::Look => {
                (self.settings.compact, self.settings.cards, self.settings.left) = (Some(!self.ui.tall), self.ui.cards, self.ui.left);
                self.settings.flow = self.ui.flow_mode;
                [self.settings.background, self.settings.accent] = self.ui.colors.clone().map(Some);
                (self.settings.look, self.settings.coarse) = (Some(self.ui.look.style.name().into()), self.ui.look.coarse);
                self.keep();
                #[cfg(windows)]
                for (window, _) in self.window.iter().chain(&self.mini) {
                    use winit::platform::windows::WindowExtWindows;
                    window.set_corner_preference(self.corners());
                }
            }
            Act::Converter => self.choose_converter(),
            Act::Data => {
                self.save();
                if !self.away {
                    reveal(&self.data.join("settings.json"));
                }
            }
            Act::Reveal(path) => {
                if !path.is_file() {
                    self.ui.say(say!("“{}” isn't there any more", path.display()));
                } else if !self.away {
                    reveal(&path);
                }
            }
            Act::Film => {
                self.show_film(self.ui.now.track.clone().filter(|t| t.film));
                if !self.ui.now.playing {
                    self.act(Act::Toggle, events);
                }
            }
            Act::Toggle => {
                if !self.ui.now.playing && self.reel.is_none() {
                    self.show_film(self.ui.now.track.clone().filter(|t| t.film));
                }
                self.ui.now.playing = !self.ui.now.playing;
                self.player.set_playing(self.ui.now.playing);
                self.save();
            }
            Act::Step(forward) => {
                // While the window sleeps, nobody has asked for a while.
                self.look_at_player();
                let all = self.queue.step(forward, self.ui.now.at, self.ui.now.playing);
                if !all.is_empty() {
                    self.does(all);
                    self.new_song();
                }
            }
            Act::Seek(at) => {
                self.ui.now.at = at.min(self.ui.now.seconds);
                self.player.seek(self.ui.now.at);
            }
            Act::Volume(volume) => {
                (self.settings.volume, self.settings.muted) = (volume, false);
                (self.ui.now.volume, self.ui.now.muted) = (volume, false);
                self.set_volume();
                self.keep();
            }
            Act::Mute => {
                self.settings.muted = !self.settings.muted;
                self.ui.now.muted = self.settings.muted;
                self.set_volume();
                self.keep();
            }
            Act::Sound => {
                self.settings.sound = Some(self.ui.sound.clone());
                self.set_sound();
                self.keep();
            }
            Act::Shuffle => {
                self.settings.shuffle = !self.settings.shuffle;
                self.ui.now.shuffle = self.settings.shuffle;
                let all = self.queue.set_shuffle(self.settings.shuffle);
                self.does(all);
                self.keep();
            }
            Act::Repeat => {
                self.settings.repeat = (self.settings.repeat + 1) % 3;
                self.ui.now.repeat = repeat(self.settings.repeat);
                let all = self.queue.set_repeat(self.ui.now.repeat);
                self.does(all);
                self.keep();
            }
            Act::Folder => self.choose_folder(),
            Act::AddFolders(folders) => self.add_folders(folders),
            Act::LeaveOut(folder) => {
                self.settings.folders.retain(|f| *f != folder);
                self.ui.folders = self.settings.folders.clone();
                self.ui.say(say!("“{}” is left out; its files stay where they are", folder.display()));
                self.save();
                self.scan();
            }
            Act::Read(root, paths) => {
                let (proxy, known) = (self.proxy.clone(), self.library.clone());
                std::thread::spawn(move || drop(proxy.send_event(Msg::Dropped(root, library::read_these(&paths, &known)))));
            }
            Act::Rescan => {
                let _ = self.ask.send(Ask::LookAgain);
                self.scan();
            }
            Act::Copy(root, order) => self.copy(root, order),
            Act::ChooseMore(root, kind, folder) => self.choose_more(root, kind, folder),
            Act::AddMore(root, kind, paths) => self.add_more(root, kind, paths),
            Act::Renew(root, kind) => self.renew(root, kind),
            Act::Fetch(root, folder, order) => self.fetch(root, folder, order),
            Act::StopCopying => {
                if let Some(copying) = &self.copying {
                    copying.stop();
                }
            }
            Act::Eject(root) => {
                // The player holds the file it plays.
                if self.ui.now.track.as_ref().is_some_and(|t| t.path.starts_with(&root)) {
                    self.forget_song();
                }
                // Nor may it have opened the one that follows.
                let all = self.queue.without(|t| t.path.starts_with(&root));
                self.does(all);
                let _ = self.ask.send(Ask::Eject(root));
            }
            Act::Change(place, change) => self.change(place, change),
            Act::Care(root, what) => {
                let (proxy, does) = (self.proxy.clone(), what.clone());
                let thread = std::thread::spawn(move || {
                    let seen = care::care(&root, does.clone());
                    let _ = proxy.send_event(Msg::Care(root, does, seen));
                });
                if matches!(what, Care::Note(..) | Care::NoteOut(_)) {
                    self.noting.push((what, thread));
                }
            }
            Act::Explore(root) => {
                let start = || crate::outside::program(explorer()).arg(&root).spawn().map(|mut c| drop(std::thread::spawn(move || c.wait())));
                if !self.away && let Err(e) = start() {
                    self.ui.say(if cfg!(windows) { say!("The Explorer doesn't start: {}", e) } else { say!("The file manager doesn't start: {}", e) });
                }
            }
            Act::Report(root) => self.save_report(root),
            Act::Clip(text) => clipboard::put(&text),
            Act::Close if self.ui.keeps_open() => {
                self.closing = false;
                if self.mini.is_some() {
                    self.act(Act::Mini, events);
                }
            }
            Act::Close if self.is_busy() => {
                // What was copied has to be listed first; that takes a moment.
                self.closing = true;
                self.act(Act::StopCopying, events);
                if let Some(progress) = &mut self.ui.copying {
                    progress.stopping = true;
                }
            }
            Act::Close => {
                self.save();
                events.exit();
            }
            Act::DragWindow if self.full => {}
            Act::Maximize if self.full => self.ui.turn_full(false),
            Act::DragWindow | Act::Minimize | Act::Maximize => {
                let Some((window, _)) = self.shown() else { return };
                match act {
                    Act::DragWindow => drop(window.drag_window()),
                    Act::Minimize => window.set_minimized(true),
                    _ => window.set_maximized(!window.is_maximized()),
                }
            }
        }
    }

    fn add_folders(&mut self, folders: Vec<PathBuf>) {
        let (all, n) = library::with_folders(&self.settings.folders, &folders);
        if n == 0 {
            return self.ui.say(if folders.len() == 1 { say!("“{}” is in the library already", Ui::folder_name(&folders[0])) } else { t("They are in the library already").into() });
        }
        self.ui.say(if let [one] = &folders[..] { say!("Reading “{}”", Ui::folder_name(one)) } else { say!("Reading {}", count(n, "folder")) });
        (self.settings.folders, self.ui.folders) = (all.clone(), all);
        self.save();
        self.scan();
    }

    fn choose_folder(&mut self) {
        let Some((window, _)) = self.window.as_ref().filter(|_| !self.choosing && !self.away) else { return };
        self.choosing = true;
        let mut dialog = rfd::FileDialog::new().set_title(t("Your music folder")).set_parent(&**window);
        if let Some(folder) = self.settings.folders.first() {
            dialog = dialog.set_directory(folder);
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || drop(proxy.send_event(Msg::Folder(dialog.pick_folder()))));
    }

    fn choose_converter(&mut self) {
        let Some((window, _)) = self.window.as_ref().filter(|_| !self.choosing && !self.away) else { return };
        self.choosing = true;
        let mut dialog = rfd::FileDialog::new().set_title(if cfg!(windows) { t("Where is ffmpeg.exe?") } else { t("Where is ffmpeg?") }).set_parent(&**window);
        if cfg!(windows) {
            dialog = dialog.add_filter("ffmpeg", &["exe"]);
        }
        if let Some(folder) = self.ui.converter.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(folder);
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || drop(proxy.send_event(Msg::Converter(dialog.pick_file()))));
    }

    fn save_report(&mut self, root: PathBuf) {
        let Some((window, _)) = self.window.as_ref().filter(|_| !self.choosing && !self.away) else { return };
        self.choosing = true;
        let dialog = rfd::FileDialog::new().set_title(t("Where to save the report?")).set_file_name(t("iPod report.txt")).add_filter(t("Text"), &["txt"]).set_parent(&**window);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let saved = dialog.save_file().map(|file| std::fs::write(&file, care::report(&root)).map(|()| file).map_err(|e| e.to_string()));
            let _ = proxy.send_event(Msg::Report(saved));
        });
    }

    // ---- the window ----

    fn name_windows(&self, name: &str) {
        self.window.iter().chain(&self.mini).for_each(|(w, _)| w.set_title(name));
    }

    /// The one that is there to be seen.
    fn shown(&self) -> Option<&(Rc<Window>, Surface)> {
        self.mini.as_ref().or(self.window.as_ref())
    }

    /// The small one for the big one, or the other way.
    fn change_window(&mut self, events: &ActiveEventLoop) {
        let Some((big, _)) = &self.window else { return };
        let big = big.clone();
        if let Some((small, _)) = self.mini.take() {
            self.ui.set_mini(false);
            let size = big.inner_size();
            self.ui.size = (size.width as f32, size.height as f32);
            self.ui.set_scale(big.scale_factor() as f32);
            self.paint(Dirty::All);
            big.set_visible(true);
            if !self.away {
                big.focus_window();
            }
            drop(small);
            self.mouse = self.left_at;
        } else {
            let Some(small) = self.open_mini(events, &big) else { return };
            small.set_visible(true);
            big.set_visible(false);
            self.left_at = std::mem::replace(&mut self.mouse, (-1.0, -1.0));
        }
        self.lifted = None;
        self.dirty = Dirty::All;
    }

    /// Only the modern look has round windows.
    #[cfg(windows)]
    fn corners(&self) -> winit::platform::windows::CornerPreference {
        use winit::platform::windows::CornerPreference::{DoNotRound, Round};
        if self.ui.look.style == Style::Modern { Round } else { DoNotRound }
    }

    fn open_mini(&mut self, events: &ActiveEventLoop, big: &Window) -> Option<Rc<Window>> {
        let at = big.outer_position().unwrap_or_default();
        let (x, y, wide) = self.settings.mini.filter(|(x, y, w)| is_seen(events, *x, *y, *w)).unwrap_or((at.x + 40, at.y + 80, 0));
        let mut look = Window::default_attributes()
            .with_title(title(self.ui.now.track.as_deref()))
            .with_window_icon(app_icon())
            .with_decorations(false)
            .with_visible(false)
            .with_active(!self.away)
            .with_enabled_buttons(WindowButtons::CLOSE | WindowButtons::MINIMIZE)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_min_inner_size(LogicalSize::new(WIDTHS.0, STRIP))
            .with_max_inner_size(LogicalSize::new(WIDTHS.1, 700.0))
            .with_inner_size(LogicalSize::new(WIDE, STRIP))
            .with_position(if self.away { PhysicalPosition::new(-9000, -9000) } else { PhysicalPosition::new(x, y) });
        if wide > 0 {
            look = look.with_inner_size(LogicalSize::new(wide as f32, STRIP));
        }
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            look = look.with_class_name(once::CLASS).with_undecorated_shadow(true).with_corner_preference(self.corners()).with_skip_taskbar(self.away);
        }
        #[cfg(not(windows))]
        {
            look = winit::platform::x11::WindowAttributesExtX11::with_name(look, "Mixtape", "mixtape");
        }
        let window = Rc::new(events.create_window(look).ok()?);
        let context = softbuffer::Context::new(window.clone()).ok()?;
        let surface = softbuffer::Surface::new(&context, window.clone()).ok()?;
        self.ui.set_mini(true);
        let size = window.inner_size();
        self.ui.size = (size.width as f32, size.height as f32);
        self.ui.set_scale(window.scale_factor() as f32);
        self.mini = Some((window.clone(), surface));
        self.fit_mini();
        self.paint(Dirty::All);
        Some(window)
    }

    /// What is open under the small window's buttons makes it higher.
    fn fit_mini(&mut self) {
        let Some((window, _)) = &self.mini else { return };
        let (size, high) = (window.inner_size(), self.ui.mini_height() as u32);
        if size.height == high || size.height == 0 {
            return;
        }
        let _ = window.request_inner_size(PhysicalSize::new(size.width, high));
        self.ui.size = (size.width as f32, high as f32);
        self.dirty = Dirty::All;
        let (Ok(at), Some(screen)) = (window.outer_position(), window.current_monitor()) else { return };
        if self.ui.flyout.is_some() {
            let over = at.y + high as i32 - screen.position().y - screen.size().height as i32;
            if over > 0 && !self.away {
                // It may be the second time, for something higher.
                let from = self.lifted.filter(|l| l.1 == at.y).map_or(at.y, |l| l.0);
                self.lifted = Some((from, at.y - over));
                window.set_outer_position(PhysicalPosition::new(at.x, at.y - over));
            }
        } else if let Some((y, _)) = self.lifted.take().filter(|l| l.1 == at.y) {
            window.set_outer_position(PhysicalPosition::new(at.x, y));
        }
    }

    fn open_window(&mut self, events: &ActiveEventLoop) {
        let mut look = Window::default_attributes()
            .with_title(title(self.ui.now.track.as_deref()))
            .with_window_icon(app_icon())
            .with_decorations(false)
            .with_visible(false)
            .with_active(!self.away)
            .with_min_inner_size(LogicalSize::new(860.0, 480.0))
            .with_inner_size(LogicalSize::new(1180.0, 720.0));
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            look = look.with_class_name(once::CLASS).with_undecorated_shadow(true).with_corner_preference(self.corners()).with_skip_taskbar(self.away);
        }
        #[cfg(not(windows))]
        {
            look = winit::platform::x11::WindowAttributesExtX11::with_name(look, "Mixtape", "mixtape");
        }
        if let Some((x, y, w, h)) = self.settings.window.filter(|(x, y, w, _)| is_seen(events, *x, *y, *w)) {
            look = look.with_position(PhysicalPosition::new(x, y)).with_inner_size(LogicalSize::new(w, h));
        } else if let Some((room, scale)) = room(events) {
            // The size without the scale: started on another screen, the window is scaled once more on its way to this one.
            let ((x, y), (w, h)) = first_place(room, scale);
            look = look.with_position(PhysicalPosition::new(x, y)).with_inner_size(LogicalSize::new(w as f64 / scale, h as f64 / scale));
        }
        if self.away {
            look = look.with_position(PhysicalPosition::new(-9000, -9000));
        }
        let window = Rc::new(events.create_window(look).expect("a window"));
        let context = softbuffer::Context::new(window.clone()).expect("a window to draw in");
        let surface = softbuffer::Surface::new(&context, window.clone()).expect("a window to draw in");
        self.ui.scale = window.scale_factor() as f32;
        let size = window.inner_size();
        self.ui.size = (size.width as f32, size.height as f32);
        self.window = Some((window.clone(), surface));
        #[cfg(windows)]
        if let Some(handle) = handle(&window) {
            let (ask, proxy) = (self.ask.clone(), self.proxy.clone());
            ipod::listen(handle, Box::new(move |sign| match sign {
                Sign::Plugged => drop(ask.send(Ask::Look)),
                Sign::Leaving => drop(proxy.send_event(Msg::Leaving)),
            }));
            if self.with_media {
                let proxy = self.proxy.clone();
                self.media = Media::new(handle, move |w| drop(proxy.send_event(Msg::Wish(w))));
            }
            if let (Some(media), Some(track)) = (&self.media, &self.ui.now.track) {
                media.show_song(track, None);
            }
        }
        self.ui.set_motion(crate::system::has_motion());
        self.paint(Dirty::All);
        if self.settings.maximized {
            window.set_maximized(true);
        }
        window.set_visible(true);
        self.dirty = Dirty::All;
    }

    /// This has to be painted, too. The picture of a video is no part of the strip.
    fn stain(&mut self, what: Dirty) {
        let is_apart = (self.dirty == Dirty::Picture) != (what == Dirty::Picture) && self.dirty != Dirty::No && what != Dirty::No;
        self.dirty = if is_apart { Dirty::All } else { [self.dirty, what][(what > self.dirty) as usize] };
    }

    fn paint(&mut self, what: Dirty) {
        // Covers that were given up may be found after a while: those that are in sight now are looked for once more.
        if what == Dirty::All && self.looked.elapsed() > LOOKS_AGAIN && art::gave_up() {
            self.looked = Instant::now();
            self.ui.look_for_covers();
        }
        let Some((window, surface)) = self.mini.as_mut().or(self.window.as_mut()) else { return };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        if surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else { return };
        let what = if buffer.age() == 1 && (what <= Dirty::Art || !self.ui.is_covered()) { what } else { Dirty::All };
        let strip = self.ui.above();
        let mut part = crate::draw::Rect::new(0.0, 0.0, size.width as f32, if what == Dirty::Strip { strip } else { size.height as f32 });
        if let Some(mut canvas) = Canvas::new(bytemuck::cast_slice_mut(&mut buffer), size.width, size.height, &mut self.text) {
            match what {
                Dirty::Picture => part = self.ui.paint_picture(&mut canvas),
                Dirty::Art => part = self.ui.paint_art(&mut canvas),
                Dirty::Strip => self.ui.paint_strip(&mut canvas),
                _ => self.ui.paint(&mut canvas),
            }
        }
        let (x, y) = (part.x as u32, part.y as u32);
        let long = |n: f32, most: NonZeroU32, from: u32| NonZeroU32::new((n.ceil() as u32).min(most.get().saturating_sub(from))).unwrap_or(NonZeroU32::MIN);
        let _ = buffer.present_with_damage(&[softbuffer::Rect { x, y, width: long(part.w, w, x), height: long(part.h, h, y) }]);
        if what == Dirty::All {
            self.text.frame_done();
            self.loader.want(self.ui.missing());
        }
        self.dirty = Dirty::No;
    }

    /// Which edge of the window the mouse is at.
    fn edge(&self) -> Option<ResizeDirection> {
        use ResizeDirection::*;
        let ((x, y), (w, h), e) = (self.mouse, self.ui.size, 6.0 * self.ui.scale);
        if (self.ui.maximized || self.full) && self.mini.is_none() || x < 0.0 || y < 0.0 {
            return None;
        }
        let (left, right, top, bottom) = (x < e, x >= w - e, y < e, y >= h - e);
        if self.ui.is_grip((x, y)) {
            return Some(SouthEast);
        }
        if self.mini.is_some() {
            return (left || right).then_some(if left { West } else { East });
        }
        Some(match (left, right, top, bottom) {
            (true, _, true, _) => NorthWest,
            (_, true, true, _) => NorthEast,
            (true, _, _, true) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => West,
            (_, true, ..) => East,
            (_, _, true, _) => North,
            (_, _, _, true) => South,
            _ => return None,
        })
    }

    fn key(&mut self, key: &WinitKey, events: &ActiveEventLoop) {
        let control = self.keys.control_key();
        let key = match key {
            WinitKey::Named(NamedKey::ArrowLeft) if control && !self.ui.is_writing() => return self.act(Act::Step(false), events),
            WinitKey::Named(NamedKey::ArrowRight) if control && !self.ui.is_writing() => return self.act(Act::Step(true), events),
            WinitKey::Character(c) if self.keys.alt_key() && !control && self.ui.open_by_letter(c) => return,
            WinitKey::Named(NamedKey::MediaPlayPause) => return self.act(Act::Toggle, events),
            WinitKey::Named(NamedKey::MediaTrackNext) => return self.act(Act::Step(true), events),
            WinitKey::Named(NamedKey::MediaTrackPrevious) => return self.act(Act::Step(false), events),
            WinitKey::Named(named) => match named {
                NamedKey::ArrowUp => Key::Up,
                NamedKey::ArrowDown => Key::Down,
                NamedKey::ArrowLeft => Key::Left,
                NamedKey::ArrowRight => Key::Right,
                NamedKey::PageUp => Key::PageUp,
                NamedKey::PageDown => Key::PageDown,
                NamedKey::Home => Key::Home,
                NamedKey::End => Key::End,
                NamedKey::Enter => Key::Enter,
                NamedKey::Escape => Key::Escape,
                NamedKey::Backspace => Key::Backspace,
                NamedKey::Space => Key::Space,
                NamedKey::Tab => Key::Tab,
                NamedKey::Delete => Key::Delete,
                NamedKey::F2 => Key::Edit,
                NamedKey::F11 => Key::Full,
                NamedKey::ContextMenu => Key::Menu,
                NamedKey::F10 if self.keys.shift_key() => Key::Menu,
                _ => return,
            },
            WinitKey::Character(c) if control && !self.keys.alt_key() => match c.as_str() {
                "f" | "F" => Key::Find,
                "a" | "A" => Key::All,
                "c" | "C" => Key::Copy,
                "x" | "X" => Key::Cut,
                "v" | "V" => return self.ui.typed(&clipboard::get().unwrap_or_default()),
                _ => return,
            },
            // AltGr writes letters too.
            WinitKey::Character(c) => return self.ui.typed(c),
            _ => return,
        };
        let mut acts = vec![];
        self.ui.key(key, &mut acts);
        acts.into_iter().for_each(|a| self.act(a, events));
    }

    fn resized(&mut self) {
        let Some((window, _)) = self.shown() else { return };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.mini.is_some() {
            self.ui.size = (size.width as f32, size.height as f32);
            self.moved = true;
            return self.paint(Dirty::All);
        }
        let Some((window, _)) = &self.window else { return };
        // As large as the screen for a video: that isn't what is remembered.
        let is_full = window.fullscreen().is_some();
        self.ui.maximized = window.is_maximized() && !is_full;
        if self.settings.maximized != self.ui.maximized && !is_full {
            self.settings.maximized = self.ui.maximized;
            self.unsaved.get_or_insert_with(Instant::now);
        }
        self.ui.size = (size.width as f32, size.height as f32);
        self.moved = true;
        self.ui.close_menu();
        self.ui.settle();
        self.paint(Dirty::All);
    }

    /// The place in the screens' pixels, but the size as it is without a scale: another screen may have another one.
    /// Not at the very moment it moves: Windows tells only a little later that it is maximized now.
    fn remember_place(&mut self) {
        let Some(window) = self.shown().map(|w| w.0.clone()) else { return };
        let (false, Ok(p)) = (window.is_minimized().unwrap_or(false), window.outer_position()) else { return };
        let size: LogicalSize<u32> = window.inner_size().to_logical(window.scale_factor());
        let before = (self.settings.window, self.settings.mini);
        if self.mini.is_none() {
            if !window.is_maximized() && window.fullscreen().is_none() {
                self.settings.window = Some((p.x, p.y, size.width, size.height));
            }
        } else if self.ui.flyout.is_none() && !self.away {
            self.settings.mini = Some((p.x, p.y, size.width));
        }
        if before != (self.settings.window, self.settings.mini) {
            self.keep();
        }
    }
}

#[cfg(windows)]
fn handle(window: &Window) -> Option<isize> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn app_icon() -> Option<Icon> {
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.to_rgba8();
    Icon::from_rgba(icon.to_vec(), icon.width(), icon.height()).ok()
}

/// A window there is where a screen still is.
fn is_seen(events: &ActiveEventLoop, x: i32, y: i32, w: u32) -> bool {
    events.available_monitors().any(|m| {
        let (p, s) = (m.position(), m.size());
        x + 100 < p.x + s.width as i32 && x + (w as f64 * m.scale_factor()) as i32 > p.x + 100 && y >= p.y - 10 && y + 60 < p.y + s.height as i32
    })
}

/// What the taskbar leaves of the first screen (left, top, right, bottom, in pixels), and the screen's scale.
fn room(events: &ActiveEventLoop) -> Option<((i32, i32, i32, i32), f64)> {
    let screen = events.primary_monitor()?;
    let (p, s) = (screen.position(), screen.size());
    let all = (p.x, p.y, p.x + s.width as i32, p.y + s.height as i32);
    Some((crate::system::room().unwrap_or(all), screen.scale_factor()))
}

/// Where the window opens the very first time, and its size: in the middle, and no larger than there is room for. The
/// button for the music folder is at its lower end.
fn first_place((left, top, right, bottom): (i32, i32, i32, i32), scale: f64) -> ((i32, i32), (u32, u32)) {
    let fit = |from: i32, to: i32, wish: f64, least: f64| {
        let (all, edge) = ((to - from) as f64, 12.0 * scale);
        let long = (wish * scale).min(all - 2.0 * edge).max(least * scale);
        (from + ((all - long) / 2.0).max(0.0) as i32, long as u32)
    };
    let ((x, w), (y, h)) = (fit(left, right, 1180.0, 860.0), fit(top, bottom, 720.0, 480.0));
    ((x, y), (w, h))
}

fn title(track: Option<&Track>) -> String {
    match track {
        Some(t) if t.artist.is_empty() => format!("{} - Mixtape", t.title),
        Some(t) => format!("{} · {} - Mixtape", t.title, t.artist),
        None => "Mixtape".into(),
    }
}

impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_none() {
            self.open_window(events);
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, msg: Msg) {
        match msg {
            Msg::Wish(Wish::Step(forward)) => self.act(Act::Step(forward), events),
            Msg::Wish(Wish::Playing(playing)) => {
                if playing != self.ui.now.playing && self.ui.now.track.is_some() {
                    self.act(Act::Toggle, events);
                }
            }
            Msg::Player(event) => self.player_says(event),
            Msg::Ipods(News::All(all)) => self.see_ipods(all),
            Msg::Ipods(News::Say(what)) => {
                self.ui.say(what);
                self.dirty = Dirty::All;
            }
            Msg::Copy(told) => {
                self.copy_says(told);
                if self.closing && !self.is_busy() {
                    self.act(Act::Close, events);
                }
            }
            Msg::Changed(done) => {
                self.changed(done);
                if self.closing && !self.is_busy() {
                    self.act(Act::Close, events);
                }
            }
            Msg::Found(found) => self.found(found),
            Msg::Asked(asked) => {
                if let Some((ask, back)) = asked.take() {
                    let said = self.answer(ask, events);
                    let _ = back.send(said);
                }
            }
            Msg::Phone(phone::Told::Trouble(why)) => {
                self.ui.phone_trouble = why;
                self.dirty = Dirty::All;
            }
            Msg::Phone(phone::Told::Code) => {
                // The one that counts now: there may have been another link meanwhile.
                if let Some(phone) = &self.phone {
                    self.ui.phone.link = phone.link();
                    self.ui.phone_used = true;
                    self.settings.phone = Some(self.ui.phone.clone());
                    self.keep();
                    self.dirty = Dirty::All;
                }
            }
            Msg::Leaving => {
                self.save();
                // Windows ends the program itself.
                #[cfg(not(windows))]
                events.exit();
            }
            #[cfg(not(windows))]
            Msg::Come => {
                if let Some((window, _)) = self.mini.as_ref().or(self.window.as_ref()) {
                    window.set_minimized(false);
                    window.focus_window();
                }
            }
            Msg::Words(which, answer) => {
                // Those of the song before may come late.
                if which == self.words.load(Relaxed) {
                    self.found_words += 1;
                    self.ui.set_words(answer, self.shift());
                    self.dirty = Dirty::All;
                }
            }
            Msg::Others(which, others) => {
                if which == self.words.load(Relaxed) {
                    match others {
                        Some(others) => self.ui.set_others(others),
                        None => self.ui.say(t("Other lyrics couldn't be looked up. Is there internet?").into()),
                    }
                    self.dirty = Dirty::All;
                }
            }
            Msg::Art(album) => {
                self.phone.iter().for_each(|p| p.look_for_covers());
                self.ui.cover_came(&crate::ui::key_of_album(&album.name, &album.artist));
                if let Some(track) = self.ui.now.track.clone().filter(|t| self.ui.cover.is_none() && Album::of(t).as_ref() == Some(&album)) {
                    self.find_cover(track);
                }
                self.dirty = Dirty::All;
            }
            Msg::Picture => {
                if let Some((reel, _)) = &self.reel {
                    self.ui.show_picture(reel.latest());
                    self.stain(if self.ui.is_over_screen() { Dirty::All } else { Dirty::Picture });
                }
            }
            Msg::Discord(state) => {
                self.ui.discord_is = state;
                if self.ui.prefs.is_some() {
                    self.dirty = Dirty::All;
                }
            }
            Msg::Thumb(key, picture) => {
                self.ui.set_thumb(key, picture);
                self.dirty = Dirty::All;
            }
            Msg::Cover(path, cover) => {
                if self.ui.now.track.as_ref().is_some_and(|t| t.path == path) {
                    if let (Some(media), Some(track), Some(_)) = (&self.media, &self.ui.now.track, &cover) {
                        media.show_song(track, cover.as_ref());
                    }
                    self.ui.set_cover(cover);
                    self.dirty = Dirty::All;
                }
            }
            Msg::Folder(folder) => {
                self.choosing = false;
                if let Some(folder) = folder {
                    self.ui.show(View::Songs);
                    self.add_folders(vec![folder]);
                }
                self.dirty = Dirty::All;
            }
            Msg::Dropped(root, songs) => {
                self.ui.ask_for_files(root, songs);
                self.dirty = Dirty::All;
            }
            Msg::Care(root, what, seen) => {
                if let Some(i) = self.noting.iter().position(|n| n.0 == what) {
                    let _ = self.noting.remove(i).1.join(); // telling this was the last it did
                    // Closing it now, nobody would read why, and what was written would be lost.
                    self.closing &= seen.is_ok();
                }
                if matches!(seen, Ok(care::Seen::Known)) {
                    let _ = self.ask.send(Ask::Written(root.clone()));
                }
                self.ui.told(&root, &what, seen);
                self.dirty = Dirty::All;
                if self.closing && !self.is_busy() {
                    self.act(Act::Close, events);
                }
            }
            Msg::Report(saved) => {
                self.choosing = false;
                match saved {
                    Some(Ok(file)) => self.ui.say(say!("Saved as “{}”", Ui::folder_name(&file))),
                    Some(Err(why)) => self.ui.say(say!("The report can't be saved: {}", why)),
                    None => {}
                }
                self.dirty = Dirty::All;
            }
            Msg::More(root, kind, paths) => {
                self.choosing = false;
                self.add_more(root, kind, paths);
                self.dirty = Dirty::All;
            }
            Msg::Converter(file) => {
                self.choosing = false;
                self.dirty = Dirty::All;
                match file {
                    Some(file) if file.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().contains("ffmpeg")) => {
                        self.settings.ffmpeg = Some(file.clone());
                        (self.ui.converter, self.ui.can_convert) = (Some(file), true);
                        self.save();
                    }
                    Some(file) => self.ui.say(say!("“{}” isn't ffmpeg", Ui::folder_name(&file))),
                    None => {}
                }
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let is = |w: &Option<(Rc<Window>, Surface)>| w.as_ref().is_some_and(|w| w.0.id() == id);
        if !self.shown().is_some_and(|w| w.0.id() == id) {
            // The big one, out of sight: only Windows itself closes that. Or the small one, which is gone.
            if matches!(event, WindowEvent::CloseRequested) && is(&self.window) {
                self.act(Act::Close, events);
            }
            return;
        }
        let mut acts = vec![];
        match event {
            WindowEvent::CloseRequested => acts.push(if self.mini.is_some() { Act::Mini } else { Act::Close }),
            WindowEvent::RedrawRequested => self.paint(Dirty::All),
            WindowEvent::Resized(_) => self.resized(),
            WindowEvent::Moved(_) => self.moved = true,
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.ui.set_scale(scale_factor as f32);
                self.dirty = Dirty::All;
            }
            // One for each file.
            WindowEvent::HoveredFile(_) => {
                self.ui.hold_files(true);
                self.dirty = Dirty::All;
            }
            WindowEvent::HoveredFileCancelled => {
                self.ui.hold_files(false);
                self.dirty = Dirty::All;
            }
            WindowEvent::DroppedFile(path) => self.dropped.push(path),
            WindowEvent::ModifiersChanged(keys) => {
                self.keys = keys.state();
                (self.ui.shift, self.ui.control) = (self.keys.shift_key(), self.keys.control_key());
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // A key that is held answers no question, and deletes no more than one.
                self.in_text = self.ui.is_in_text() && (self.in_text || !event.repeat);
                let once = match event.logical_key {
                    WinitKey::Named(NamedKey::Enter) => !self.in_text,
                    WinitKey::Named(NamedKey::Delete) => !self.ui.is_writing(),
                    WinitKey::Named(NamedKey::Escape) => true,
                    _ => false,
                };
                if !(event.repeat && once) {
                    self.key(&event.logical_key, events);
                }
                self.dirty = Dirty::All;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as f32, position.y as f32);
                if self.ui.mouse_moved(self.mouse, &mut acts) {
                    self.dirty = Dirty::All;
                }
                let icon = match self.edge() {
                    Some(e) if !self.ui.is_carrying() => e.into(),
                    _ if self.ui.is_nowhere() => CursorIcon::NoDrop,
                    _ if matches!(self.ui.hover, Hit::ToArtist | Hit::ToAlbum) => CursorIcon::Pointer,
                    _ if matches!(self.ui.hover, Hit::Search | Hit::Field(_)) => CursorIcon::Text,
                    _ => CursorIcon::Default,
                };
                if let Some((window, _)) = self.shown() {
                    window.set_cursor(icon);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if self.ui.mouse_left() {
                    self.dirty = Dirty::All;
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.dirty = Dirty::All;
                if state == ElementState::Released {
                    let (page, asks) = (self.ui.page(), self.ui.answering());
                    self.ui.mouse_up(self.mouse, &mut acts);
                    // The other half of a double click isn't meant for the page or the dialog that has opened there.
                    if page != self.ui.page() || asks != self.ui.answering() {
                        self.asked = (Instant::now(), self.mouse);
                    }
                    if self.unsaved.is_some() {
                        self.save();
                    }
                } else if let (Some(edge), Some((window, _))) = (self.edge(), self.shown()) {
                    let _ = window.drag_resize_window(edge);
                } else {
                    let again = |(at, (x, y)): (Instant, (f32, f32))| (self.mouse.0 - x).abs() < 5.0 && (self.mouse.1 - y).abs() < 5.0 && at.elapsed() < Duration::from_millis(500);
                    // Another one is selected by that.
                    let picks = self.keys.shift_key() || self.keys.control_key();
                    let double = again(self.clicked) && !picks;
                    let at = self.clicked.0;
                    // The other half of a double click on an item of the menu, or on a button that asks something or answers it:
                    // it isn't meant for the row under it, much less for an answer that has come up there.
                    if again(self.asked) {
                        self.asked.1 = (-99.0, -99.0);
                        return;
                    }
                    let asks = self.ui.answering();
                    // A third click is a first one again.
                    self.clicked = if double { (at, (-99.0, -99.0)) } else { (Instant::now(), self.mouse) };
                    let (menu, item) = (self.ui.has_menu(), self.ui.is_item(self.mouse) || self.ui.is_on_bar(self.mouse));
                    self.ui.mouse_down(self.mouse, double, &mut acts);
                    let is_done = item || asks != self.ui.answering();
                    if menu || is_done || picks {
                        self.clicked.1 = (-99.0, -99.0);
                    }
                    if is_done {
                        self.asked = (Instant::now(), self.mouse);
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                self.ui.mouse_right(self.mouse);
                self.dirty = Dirty::All;
            }
            WindowEvent::Focused(false) => {
                if self.ui.let_go() | self.ui.close_menu() {
                    self.dirty = Dirty::All;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => {
                self.ui.key(Key::Escape, &mut acts);
                self.dirty = Dirty::All;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / (84.0 * self.ui.scale),
                };
                self.ui.wheel(steps, &mut acts);
                self.dirty = Dirty::All;
            }
            _ => {}
        }
        acts.into_iter().for_each(|a| self.act(a, events));
    }

    /// All that came is dealt with: move on, paint, and say when to look again.
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        self.fit_mini();
        if !self.dropped.is_empty() {
            // All of them have come by now.
            let (dropped, mut acts) = (std::mem::take(&mut self.dropped), vec![]);
            self.ui.drop_files(dropped, &mut acts);
            self.dirty = Dirty::All;
            acts.into_iter().for_each(|a| self.act(a, events));
        }
        if std::mem::take(&mut self.moved) {
            self.remember_place();
        }
        let now = Instant::now();
        let mut sleeps = self.sleep(now);
        let counts = self.listen(now);
        let mut saves = self.unsaved.map(|since| KEEP.saturating_sub(now.saturating_duration_since(since)));
        if saves == Some(Duration::ZERO) {
            self.save();
            saves = None;
        }
        let ticked = self.look_at_player();
        self.follow_screen();
        self.watch_phone_page();
        let (moved, mut moving) = self.ui.step(now);
        self.stain(moved);
        // The minutes that are left can be read.
        if self.ui.flyout == Some(Flyout::Wand) && self.ui.sleeps.is_some() {
            sleeps = sleeps.map(|s| s.min(Duration::from_secs(1)));
            self.dirty = Dirty::All;
        }
        let seen = self.shown().is_some_and(|(w, _)| !w.is_minimized().unwrap_or(false));
        if let Some(media) = &mut self.media
            && self.ui.now.track.is_some()
        {
            media.show_playing(self.ui.now.playing);
        }
        if let Some(discord) = &self.discord {
            let now = &self.ui.now;
            discord.show(now.track.as_ref().filter(|t| !t.film && (now.playing || self.played)).map(|t| (t, now.at, now.seconds, now.playing)));
            self.played |= now.playing;
        }
        if ticked && self.dirty < Dirty::Strip {
            // The line under the song moves a few times a second; the bars much more often.
            if self.ui.has_strip() && (now.duration_since(self.drawn) >= Duration::from_millis(240) || !self.ui.has_motion()) {
                self.stain(Dirty::Strip);
            }
        }
        let bars = seen && self.ui.now.playing && self.ui.has_motion() && !self.ui.is_dimmed() && !self.ui.has_screen();
        if bars {
            let passed = now.duration_since(self.heard);
            if passed >= BARS {
                self.ui.hear(self.player.bars(), passed);
                self.heard = now;
                if self.dirty == Dirty::No {
                    self.dirty = Dirty::Art;
                }
            }
            let left = BARS.saturating_sub(now.duration_since(self.heard));
            moving = Some(moving.map_or(left, |m| m.min(left)));
        }
        if self.dirty >= Dirty::Strip {
            self.drawn = now;
        }
        if seen && self.dirty != Dirty::No {
            self.paint(self.dirty);
        }
        let ticks = (seen && self.ui.now.playing).then_some(Duration::from_millis(250));
        let wait = moving.filter(|_| seen).into_iter().chain(ticks).chain(sleeps).chain(saves).chain(counts).min();
        events.set_control_flow(wait.map_or(ControlFlow::Wait, ControlFlow::wait_duration));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.copying = None; // waits for it
        self.changing = None;
        self.noting.drain(..).for_each(|n| drop(n.1.join()));
        self.save();
        self.player.stop();
    }
}

/// The outcome, once all of it is on the iPod's drive.
fn settled<T>(root: &Path, outcome: T) -> T {
    let _ = ipod::settle(root);
    outcome
}

/// What shows a folder.
fn explorer() -> PathBuf {
    if cfg!(not(windows)) {
        return "xdg-open".into(); // whatever the desktop opens a folder with
    }
    std::env::var_os("SystemRoot").map_or("explorer.exe".into(), |r| Path::new(&r).join("explorer.exe"))
}

fn reveal(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new(explorer()).raw_arg(selecting(path)).spawn();
    }
    // The desktop's own window for files; if it doesn't know how to show one, the folder.
    #[cfg(not(windows))]
    {
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            let mut ask = crate::outside::program("dbus-send");
            ask.args(["--session", "--print-reply", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems"]);
            ask.arg(format!("array:string:{}", address(&path))).arg("string:");
            if !ask.output().is_ok_and(|o| o.status.success()) && let Some(folder) = path.parent() {
                let _ = crate::outside::program("xdg-open").arg(folder).status();
            }
        });
    }
}

/// A file's name as the desktop wants it: all but plain letters by their numbers.
#[cfg(not(windows))]
fn address(path: &Path) -> String {
    let plain = |b: &u8| if b.is_ascii_alphanumeric() || b"/-_.~".contains(b) { (*b as char).to_string() } else { format!("%{b:02X}") };
    "file://".to_string() + &std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).iter().map(plain).collect::<String>()
}

/// Explorer reads its line in its own way: the comma belongs to the word, the quotes only to the path.
#[cfg(windows)]
fn selecting(path: &Path) -> String {
    format!("/select,\"{}\"", path.display().to_string().replace('/', "\\"))
}

/// How the copying went, in one line.
/// `to` is an iPod's name, or None for this computer.
fn said(o: &Outcome, to: Option<&str>) -> String {
    if matches!(o.kind, Kind::Covers | Kind::Words) {
        return renewed(o);
    }
    let all = o.copied + o.lists.len();
    let songs = o.kind.count(o.copied);
    let what = match (&o.lists[..], o.copied) {
        ([], _) => songs,
        ([one], 0) => say!("The playlist “{}”", one),
        ([one], _) => say!("{} and the playlist “{}”", songs, one),
        (lists, 0) => count(lists.len(), "playlist"),
        (lists, _) => say!("{} and {}", songs, count(lists.len(), "playlist")),
    };
    let copied = match to {
        Some(to) if all == 1 => say!("{} was copied to “{}”", what, to),
        Some(to) => say!("{} were copied to “{}”", what, to),
        None if all == 1 => say!("{} was copied to this computer", what),
        None => say!("{} were copied to this computer", what),
    };
    let said = match (&o.trouble, o.failed.first()) {
        (Some(why), _) if all == 0 => say!("Nothing was copied. {}", why),
        (Some(why), _) => say!("{}, then it stopped. {}", copied, why),
        (None, Some((title, why))) if all == 0 && o.failed.len() == 1 => say!("“{}” wasn't copied: {}", title, why),
        (None, Some((title, why))) if o.failed.len() == 1 => say!("{}, but not “{}”: {}", copied, title, why),
        (None, Some((title, why))) => say!("{}, {} were not. “{}”: {}", copied, o.failed.len(), title, why),
        (None, None) if o.stopped => say!("Stopped. {}", copied),
        (None, None) if all == 0 && o.there > 0 => return match to {
            None => t("They were on this computer already").into(),
            Some(to) if o.there == 1 => say!("It is on “{}” already", to),
            Some(to) => say!("They are on “{}” already", to),
        },
        (None, None) if o.there > 0 && let Some(to) = to => say!("{} were copied to “{}”, {} were there already", what, to, o.there),
        (None, None) if o.there == 1 => say!("{}, 1 was here already", copied),
        (None, None) if o.there > 0 => say!("{}, {} were here already", copied, o.there),
        (None, None) => copied,
    };
    let said = o.no_covers.as_ref().map_or(said.clone(), |why| say!("{}, but without covers. {}", said, why));
    match &o.unfinished[..] {
        [] => said,
        [one] => say!("{}. The playlist “{}” isn't finished", said, one),
        all => say!("{}. {} playlists aren't finished", said, all.len()),
    }
}

/// What the songs have got that were there already.
fn renewed(o: &Outcome) -> String {
    let (songs, covers) = (count(o.copied, "song"), o.kind == Kind::Covers);
    let has = match (o.copied, covers) {
        (0, true) => t("No song got a new cover").to_string(),
        (0, false) => t("No song got new lyrics").into(),
        (1, true) => t("1 song has its cover now").into(),
        (1, false) => t("1 song has its lyrics now").into(),
        (_, true) => say!("{} have their covers now", songs),
        (_, false) => say!("{} have their lyrics now", songs),
    };
    let has = match o.without {
        0 => has,
        n => say!("{}. For {} there were none", has, count(n, "song")),
    };
    match &o.trouble {
        Some(why) if o.copied == 0 => why.clone(),
        Some(why) => say!("{}, then it stopped. {}", has, why),
        None if o.stopped => say!("Stopped. {}", has),
        None => has,
    }
}

/// The window as a picture, with whatever the settings, the library and the iPods hold.
pub fn render(settings: &Settings, data: &Path, ipods: &[PathBuf], file: &Path, size: (f32, f32), scale: f32, page: &str) {
    // "home@Mocha,Orange": with other colors. "home@cyber": in another look.
    let (page, colors) = page.split_once('@').unwrap_or((page, ""));
    let (tell, found) = std::sync::mpsc::channel();
    Scanner::default().start(settings.folders.clone(), library::load(&data.join("library.json")), move |f| drop(tell.send(f)));
    let mut library = found.iter().find_map(|f| if let Found::All(t) = f { Some(t) } else { None }).unwrap_or_default();
    Plays::load(data, Path::new("")).put_on(&mut library);
    let smarts = Smarts::load(data, Path::new(""));
    let mut ui = ui(settings, &library, &Lists::load(data, Path::new("")), size, scale);
    ui.smarts = smarts.all;
    if let Some((background, accent)) = colors.split_once(',') {
        ui.set_look(Style::Modern, background, accent);
    } else if !colors.is_empty() {
        ui.set_look(Style::named(colors), "Midnight", "Blue");
    }
    let songs = ui.all_songs();
    if page != "empty" && let Some(track) = songs.get(3) {
        ui.now.track = Some(track.clone());
        (ui.now.playing, ui.now.seconds, ui.now.at) = (true, track.seconds, track.seconds * 0.4);
        ui.set_cover(cover::find(track, &[]));
    }
    let mut acts = vec![];
    let ipods_shown = !ipods.is_empty();
    let ipods: Vec<_> = ipods.iter().filter_map(|i| ipod::look(i, data)).map(Arc::new).collect();
    if let Some(ipod) = ipods.first() {
        // One of its songs is playing.
        if let Some(track) = ipod.songs.iter().chain(&ipod.files).find(|t| !t.gone) {
            ui.now.track = Some(track.clone());
            ui.now.seconds = track.seconds;
            ui.set_cover(cover::find(track, &[]));
        }
        ui.set_ipods(ipods);
        ui.show_ipod(0);
    }
    match page {
        "videos" => ui.open_page(View::Videos),
        "film" | "film-full" | "film-broken" => {
            // Colors that go over into each other, as if it were one.
            let pixels = (0..480_usize * 640).flat_map(|i| [(i % 640 / 3) as u8, (i / 640 / 2) as u8, 90, 0]).collect();
            let frame = crate::reel::Frame { width: 640, height: 480, shape: 4.0 / 3.0, pixels };
            ui.open_screen();
            ui.show_picture(if page == "film-broken" { crate::reel::Shown::Broken } else { crate::reel::Shown::Frame(Arc::new(frame)) });
            ui.turn_full(page == "film-full");
        }
        "photos" | "photo" | "photos-some" => {
            ui.open_page(View::Photos);
            match page {
                "photo" => [Key::Right, Key::Right, Key::Right, Key::Enter].into_iter().for_each(|k| ui.key(k, &mut acts)),
                "photos-some" => (0..3).for_each(|_| ui.key(Key::Right, &mut acts)),
                _ => {}
            }
        }
        "tab1" | "tab2" | "tab3" | "tab4" => ui.open_tab(page.as_bytes()[3] - b'0'),
        "list" => {
            ui.open_tab(3);
            ui.key(Key::Down, &mut acts);
            ui.key(Key::Enter, &mut acts);
        }
        "smart" | "rules" | "rules-new" | "new-menu" => {
            ui.open_tab(3);
            let at = (size.0 - 60.0 * scale, if page == "new-menu" || page == "rules-new" { ui.above() + 30.0 * scale } else { 0.0 });
            ui.mouse_down(at, false, &mut acts);
            if page == "rules-new" {
                (0..2).for_each(|_| ui.key(Key::Down, &mut acts));
                ui.key(Key::Enter, &mut acts);
            } else if page != "new-menu" {
                ui.key(Key::Down, &mut acts);
                ui.key(Key::Enter, &mut acts);
                if page == "rules" {
                    ui.edit_rules();
                }
            }
        }
        "home" => ui.show(View::Home),
        "heard" => if ipods_shown { ui.open_page(View::Heard) } else { ui.show(View::Heard) },
        "ipod" | "ipod-end" | "doctor" | "doctor-more" | "tidy" | "notes" | "note" | "back" | "renew" | "renew-words" | "ask-id" => {
            ui.open_page(View::Device);
            let (care, place) = match page {
                "doctor" | "doctor-more" => (Some(Care::Check), 0),
                "tidy" => (Some(Care::Tidy), 0),
                "notes" | "note" => (Some(Care::Notes), 0),
                "back" => (None, 3),
                _ => (None, 0),
            };
            if let (true, Some(root)) = (page.starts_with("renew"), ui.root()) {
                ui.ask_renew(root, if page == "renew" { Kind::Covers } else { Kind::Words });
            }
            if let (true, Some(root)) = (page == "ask-id", ui.root()) {
                ui.ask_what_it_is(root);
            }
            if page == "ipod-end" {
                ui.key(Key::End, &mut acts);
            }
            if let Some(care) = care {
                ui.look_at(care.clone(), &mut acts);
                if let Some(root) = ui.root() {
                    let seen = care::care(&root, care.clone());
                    ui.told(&root, &care, seen);
                }
                match page {
                    "doctor-more" => [Key::Down, Key::Right].into_iter().for_each(|k| ui.key(k, &mut acts)),
                    "note" => [Key::Down, Key::Enter].into_iter().for_each(|k| ui.key(k, &mut acts)),
                    _ => {}
                }
            } else if place > 0 {
                ui.ask_back();
            }
        }
        "albums" => ui.show(View::Albums),
        "artists" => ui.show(View::Artists),
        "album" => {
            ui.show(View::Albums);
            ui.key(Key::Down, &mut acts);
            ui.key(Key::Enter, &mut acts);
        }
        "several" | "several-list" | "carry" => {
            if page == "several-list" {
                ui.show(View::Playlists);
                (0..2).for_each(|_| ui.key(Key::Down, &mut acts));
                ui.key(Key::Enter, &mut acts);
            }
            (0..3).for_each(|_| ui.key(Key::Down, &mut acts));
            ui.shift = true;
            (0..3).for_each(|_| ui.key(Key::Down, &mut acts));
            ui.shift = false;
            if page == "carry" {
                ui.mouse_down((520.0 * scale, 370.0 * scale), false, &mut acts);
                ui.mouse_moved((120.0 * scale, 284.0 * scale), &mut acts);
            }
        }
        // The pointer on one of the window's buttons, from the right.
        "over0" | "over1" | "over2" | "over3" => drop(ui.mouse_moved((size.0 - (33.0 + 38.0 * (page.as_bytes()[4] - b'0') as f32) * scale, 39.0 * scale), &mut acts)),
        "files" => ui.hold_files(true),
        "files-dialog" => ui.drop_files(vec![data.join("Új album/one.mp3")], &mut acts),
        "folders" => {
            ui.folders.push("D:/Zene/Régi lemezek".into());
            let r = (120.0 * scale, size.1 - 40.0 * scale);
            ui.mouse_moved((r.0 + 80.0 * scale, r.1), &mut acts);
            ui.mouse_down((r.0 + 80.0 * scale, r.1), false, &mut acts);
        }
        "search" => ui.typed("ar"),
        "nothing" => ui.typed("qqq"),
        "words" | "words-plain" | "words-none" | "words-off" => {
            ui.set_motion(false);
            let lines = ["The kettle hums a minor key", "", "And every window on the street goes amber one by one", "I count them out", "I count them in again", "The last tram takes the corner slow", "And no one waves, and no one goes", "Until the morning"];
            let text: String = lines.iter().enumerate().map(|(i, l)| if page == "words" { format!("[00:{:02}.00]{l}\n", 4 + i * 4) } else { format!("{l}\n") }).collect();
            let answer = match page {
                "words-none" => Answer::Nothing,
                "words-off" => Answer::NotAsked,
                _ => lyrics::parse(&text, 0.0).map_or(Answer::Nothing, Answer::Found),
            };
            ui.online = page != "words-off";
            ui.show_words(answer);
        }
        "flow" | "flow-songs" | "flow-artists" => {
            ui.flow_mode = if page == "flow" { 1 } else if page == "flow-songs" { 0 } else { 2 };
            ui.show_flow(6);
        }
        "wand" => (ui.flyout, ui.sound.fade, ui.sound.mono, ui.sleeps) = (Some(Flyout::Wand), true, true, Some((30, Instant::now() + Duration::from_secs(1700)))),
        "queue" | "side" => {
            (ui.waiting, ui.coming) = (songs.iter().skip(8).take(4).cloned().collect(), songs.iter().skip(4).take(20).cloned().collect());
            if page == "side" { ui.side = true } else { ui.flyout = Some(Flyout::Queue) }
        }
        "settings" | "settings1" | "settings2" | "settings3" | "settings4" | "settings5" | "settings6" => {
            ui.data = data.into();
            ui.phone = OnPhone { on: true, link: phone::Link { key: "mixtape-mixtape-mixtape-mixtape-mixtape-mix".into(), code: "482913".into() } };
            ui.phone_at = Some([192, 168, 1, 20].into());
            ui.prefs = Some(page.as_bytes().get(8).map_or(0, |n| n - b'0'));
        }
        "mini" | "mini-wand" | "mini-queue" | "mini-sound" => {
            ui.set_mini(true);
            (ui.waiting, ui.coming) = (songs.iter().skip(8).take(2).cloned().collect(), songs.iter().skip(4).take(20).cloned().collect());
            ui.flyout = [("mini-wand", Flyout::Wand), ("mini-queue", Flyout::Queue), ("mini-sound", Flyout::Sound)].into_iter().find(|f| f.0 == page).map(|f| f.1);
            ui.size.1 = ui.mini_height();
        }
        "sound" => (ui.flyout, ui.sound.eq, ui.sound.fade, ui.sound.bands) = (Some(Flyout::Sound), true, true, [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        "ask" | "copying" | "albums-ask" => {
            ui.show(if page == "albums-ask" { View::Albums } else { View::Songs });
            ui.key(Key::Down, &mut acts);
            if page == "copying" {
                ui.copying = Some(Progress { to: Some("Anna iPodja".into()), done: 4, of: 12, title: "Signal Fire".into(), ..Progress::default() });
            } else {
                ui.ask();
            }
        }
        "ask-home" | "lists-home" => {
            ui.open_tab(if page == "ask-home" { 0 } else { 3 });
            ui.key(Key::Down, &mut acts);
            ui.ask_home();
        }
        "menu" | "albums-menu" | "ipod-menu" | "low-menu" => {
            match page {
                "albums-menu" => ui.show(View::Albums),
                "ipod-menu" => {}
                _ => ui.show(View::Songs),
            }
            let y = if page == "low-menu" { size.1 - 40.0 * scale } else { 300.0 * scale };
            ui.mouse_right((520.0 * scale, y));
            ui.key(Key::Down, &mut acts);
            ui.key(Key::Down, &mut acts);
        }
        "lists" | "lists-menu" | "picture" | "add" | "name" | "delete" | "edit" | "edit-all" | "new-list" => {
            if ipods_shown && !page.starts_with("lists") {
                ui.open_tab(0);
            } else if page.starts_with("lists") || page == "picture" || page == "delete" || page == "name" {
                if ipods_shown { ui.open_tab(3) } else { ui.show(View::Playlists) }
            }
            (0..2).for_each(|_| ui.key(Key::Down, &mut acts));
            let many = |ui: &mut Ui, acts: &mut Vec<Act>, n: usize| (0..n).for_each(|_| ui.key(Key::Down, acts));
            match page {
                "lists-menu" | "add" => {
                    ui.mouse_right((520.0 * scale, 260.0 * scale));
                    if page == "add" {
                        many(&mut ui, &mut acts, 4);
                        ui.key(Key::Enter, &mut acts);
                    }
                }
                "name" | "edit" => ui.key(Key::Edit, &mut acts),
                "picture" => ui.ask_picture_of_first(),
                "delete" => ui.key(Key::Delete, &mut acts),
                "edit-all" => {
                    ui.open_tab(1);
                    ui.mouse_right((520.0 * scale, 260.0 * scale));
                    many(&mut ui, &mut acts, 7);
                    ui.key(Key::Enter, &mut acts);
                }
                "new-list" => {
                    ui.show(View::Albums);
                    ui.mouse_right((520.0 * scale, 260.0 * scale));
                    many(&mut ui, &mut acts, 6);
                    ui.key(Key::Enter, &mut acts);
                    ui.key(Key::Enter, &mut acts);
                }
                _ => {}
            }
        }
        "message" => ui.say("Can't play “Something”: there is no sound in this file".into()),
        _ => (0..2).for_each(|_| ui.key(Key::Down, &mut acts)),
    }
    let size = ui.size;
    let mut pixels = vec![0u8; (size.0 * size.1 * 4.0) as usize];
    let mut text = Text::new();
    let start = Instant::now();
    ui.settle();
    let mut times = [Duration::ZERO; 3];
    for (i, time) in times.iter_mut().enumerate() {
        if i == 1 {
            // The small pictures, as they come to the real window a moment later.
            for wish in ui.missing() {
                let made = cover::made(&wish);
                ui.set_thumb(wish.key, made);
            }
        }
        ui.paint(&mut Canvas::new(&mut pixels, size.0 as u32, size.1 as u32, &mut text).expect("a size"));
        *time = start.elapsed();
    }
    eprintln!("painted in {:?}, again in {:?}", times[0], times[2] - times[1]);
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| *p = [p[2], p[1], p[0], 255]);
    image::save_buffer(file, &pixels, size.0 as u32, size.1 as u32, image::ColorType::Rgba8).expect("the picture is written");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_window_fits_the_screen() {
        // A large screen: as wished, in the middle.
        assert_eq!(first_place((0, 0, 1920, 1040), 1.0), ((370, 160), (1180, 720)));
        // A laptop with 1920 by 1080 at 150 %, one at 125 %, and a small one, each with a taskbar; and one with it at the left.
        for (room, scale) in [((0, 0, 1920, 1008), 1.5), ((0, 0, 1366, 718), 1.25), ((0, 0, 1366, 728), 1.0), ((60, 0, 1366, 768), 1.0)] {
            let ((x, y), (w, h)) = first_place(room, scale);
            assert!(x >= room.0 && y >= room.1 && x + w as i32 <= room.2 && y + h as i32 <= room.3, "{room:?} {x} {y} {w} {h}");
            assert!(w as f64 >= 860.0 * scale && h as f64 >= 480.0 * scale);
        }
        // Too small for the smallest window: its upper left corner is in sight.
        assert_eq!(first_place((0, 0, 1024, 560), 1.5), ((0, 0), (1290, 720)));
    }

    #[test]
    fn how_the_copying_went() {
        let lists = |n: usize| ["Haza", "Más"][..n].iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let said = |copied, n, failed: &[&str], stopped, trouble: Option<&str>| {
            said(&Outcome { copied, lists: lists(n), failed: failed.iter().map(|f| (f.to_string(), "no".into())).collect(), stopped, trouble: trouble.map(String::from), ..Outcome::default() }, Some("X"))
        };
        assert_eq!(said(1, 0, &[], false, None), "1 song was copied to “X”");
        assert_eq!(said(2, 1, &[], false, None), "2 songs and the playlist “Haza” were copied to “X”");
        assert_eq!(said(0, 1, &[], false, None), "The playlist “Haza” was copied to “X”");
        assert_eq!(said(0, 2, &["a"], false, None), "2 playlists were copied to “X”, but not “a”: no");
        assert_eq!(said(3, 0, &["a", "b"], false, None), "3 songs were copied to “X”, 2 were not. “a”: no");
        assert_eq!(said(0, 0, &["a"], false, None), "“a” wasn't copied: no");
        assert_eq!(said(0, 0, &[], false, Some("Full")), "Nothing was copied. Full");
        assert_eq!(said(1, 1, &[], true, None), "Stopped. 1 song and the playlist “Haza” were copied to “X”");
        let home = |copied, there| super::said(&Outcome { copied, there, ..Outcome::default() }, None);
        assert_eq!([home(2, 0), home(1, 1), home(3, 2), home(0, 2)], ["2 songs were copied to this computer", "1 song was copied to this computer, 1 was here already", "3 songs were copied to this computer, 2 were here already", "They were on this computer already"]);
        let part = |n: usize| super::said(&Outcome { copied: 1, unfinished: lists(n), stopped: true, ..Outcome::default() }, Some("X"));
        assert_eq!((part(1).as_str(), part(2).as_str()), ("Stopped. 1 song was copied to “X”. The playlist “Haza” isn't finished", "Stopped. 1 song was copied to “X”. 2 playlists aren't finished"));
    }

    #[cfg(windows)]
    #[test]
    fn what_explorer_is_told() {
        assert_eq!(selecting(Path::new("G:/Zene/Árvíz, tűr/01 a & b.flac")), "/select,\"G:\\Zene\\Árvíz, tűr\\01 a & b.flac\"");
    }

    #[cfg(not(windows))]
    #[test]
    fn what_the_desktop_is_told() {
        assert_eq!(address(Path::new("/home/a/Ősz, tél/01 a & b%.flac")), "file:///home/a/%C5%90sz%2C%20t%C3%A9l/01%20a%20%26%20b%25.flac");
    }
}
