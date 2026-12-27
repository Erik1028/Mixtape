//! The iPods that are connected, and what is on them. Here they are only read; see [`crate::copy`] for the rest.
//! A thread of its own looks when it starts, when Windows says that a drive came or went, and when asked.
#![allow(unsafe_code)]

use crate::album::{self, Album};
use crate::library::{self, Found, Track};
use crate::words::{say, t};
use mixtape_core::device::{Device, System};
use mixtape_core::edit::Database;
use mixtape_core::pictures::{Of, sizes};
use mixtape_core::read::Library;
use mixtape_core::sign::Scheme;
use mixtape_core::{play_counts, put};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FlushFileBuffers, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, OPEN_EXISTING, QueryDosDeviceW,
};
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_MEDIA_REMOVAL};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{WM_DEVICECHANGE, WM_QUERYENDSESSION};
use windows::core::HSTRING;

#[derive(Clone, Default)]
pub struct Ipod {
    pub root: PathBuf,
    /// The name its owner gave it, or else what it is.
    pub name: String,
    pub model: String,
    /// What it runs, if not Apple's own.
    pub system: Option<String>,
    /// Bytes free and in all.
    pub space: Option<(u64, u64)>,
    /// What its database lists, and how many of those have no file.
    pub songs: Vec<Arc<Track>>,
    pub gone: usize,
    /// They are played in another way than songs, and so they are no songs here.
    pub videos: Vec<Arc<Track>>,
    /// Whether this iPod shows any, by what it is or by what is on it.
    pub shows_videos: bool,
    pub shows_covers: bool,
    pub shows_words: bool,
    /// None if it shows none, or if they can't be read: then why.
    pub photos: Option<Arc<Album>>,
    pub no_photos: Option<String>,
    pub playlists: Vec<List>,
    /// Songs in its "Music" folder, which are in no list of iTunes': Rockbox and Encore OS play them.
    pub files: Vec<Arc<Track>>,
    /// These are being read now: so many are to come in all.
    pub reading: Option<usize>,
    /// Parts of the database that made no sense and were left out.
    pub damaged: usize,
    /// The songs couldn't be read; why.
    pub trouble: Option<String>,
    /// Why nothing can be written to it, if so.
    pub refuses: Option<String>,
    pub facts: Facts,
    /// Sizes and times of its databases. The same again: nothing has changed.
    stamp: Vec<Stamp>,
    /// When it was begun to read them.
    pub read: Option<Instant>,
}

/// What its own page says of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Bytes of its songs, its videos and its photos; what is in its "Music" folder is counted with those files.
    pub used: [u64; 3],
    /// What told which model it is, its number, and what it is known by.
    pub known_by: Option<&'static str>,
    pub number: Option<String>,
    pub serial: Option<String>,
    pub guid: Option<String>,
    /// What tells this iPod from any other that may have its letter next.
    pub whose: String,
    /// By what it is, it can be written to; so a damaged list can be replaced.
    pub writable: bool,
    /// How its list has to be signed.
    pub signature: &'static str,
    /// How old the lists are that were kept: from before the last change, and from before the first one.
    pub kept: [Option<i64>; 2],
    /// Encore OS doesn't play all kinds of files: those that it leaves out, and how many there are.
    pub skipped: Vec<(&'static str, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// Its lasting identity, if it has one: without it nothing can be changed.
    pub pid: u64,
    pub name: String,
    pub songs: Vec<Arc<Track>>,
    /// Its songs are chosen by rules, or they are podcasts: it isn't for us to add any.
    pub fixed: bool,
    /// So many more songs belong to it, but aren't there.
    pub lost: usize,
}

impl List {
    /// What tells it from the others.
    pub fn key(&self) -> String {
        if self.pid != 0 { format!("{:x}", self.pid) } else { format!("\u{1}{}", self.name) }
    }
}

impl Ipod {
    pub fn lists_the_same(&self, other: &Ipod) -> bool {
        self.root == other.root && self.refuses == other.refuses && same_songs(&self.songs, &other.songs) && self.playlists == other.playlists
    }
}

/// Songs of one place, to look for those of another among them.
pub struct Known<'a>(HashMap<String, Vec<&'a Arc<Track>>>);

impl<'a> Known<'a> {
    pub fn new(songs: &'a [Arc<Track>]) -> Known<'a> {
        let mut by_title: HashMap<String, Vec<_>> = HashMap::new();
        songs.iter().for_each(|t| by_title.entry(library::fold(&t.title)).or_default().push(t));
        Known(by_title)
    }

    /// Files with the same recording, as sure as it must be before the other one is deleted: everything that is known of
    /// both has to be the same.
    pub fn files<'b>(&'b self, song: &'b Track) -> impl Iterator<Item = &'a Arc<Track>> + 'b {
        let all = self.0.get(&library::fold(&song.title)).into_iter().flatten().copied();
        let is_named = !(song.artist.trim().is_empty() && song.album.trim().is_empty());
        // Some lists don't say which disc it is.
        let no_disc = song.more.as_ref().is_some_and(|m| m.disc == 0);
        all.filter(move |t| is_named && (no_disc || song.place / 1000 == t.place / 1000) && first_artist(song) == first_artist(t) && library::fold(&song.album) == library::fold(&t.album) && one_number(song, t) && (t.seconds - song.seconds).abs() < 3.0 && t.path.is_file())
    }

    /// The same song: if there are several, one that can be played, and the one that is most like it.
    pub fn find(&self, song: &Track) -> Option<&'a Arc<Track>> {
        let all = self.0.get(&library::fold(&song.title))?.iter().filter(|t| same_song(song, t));
        let far = |t: &Track| (t.gone, library::fold(&t.album) != library::fold(&song.album), !one_number(t, song), ((t.seconds - song.seconds).abs() * 10.0) as u64);
        all.min_by_key(|t| far(t)).copied()
    }
}

fn first_artist(t: &Track) -> String {
    library::fold(t.artist.split([';', ',', '/', '&']).next().unwrap_or_default()).trim().to_string()
}

/// Their numbers on the album don't say that they are two.
fn one_number(a: &Track, b: &Track) -> bool {
    let (a, b) = (a.place % 1000, b.place % 1000);
    a == b || a == 0 || b == 0
}

/// Two of the same title. Programs don't agree on how several artists are written, nor on an album's name; so one of
/// the two may be different, if the length is the same. Nor do they always agree on the length: it doesn't matter for
/// the same song of an album.
fn same_song(a: &Track, b: &Track) -> bool {
    let (album, artist) = (library::fold(&a.album) == library::fold(&b.album), first_artist(a) == first_artist(b));
    // Two that have no artist, or no album, don't have the same one.
    let (one_album, one_artist) = (album && !a.album.trim().is_empty(), artist && !a.artist.trim().is_empty());
    let close = (a.seconds - b.seconds).abs() < 3.0;
    album && artist && (close || (one_album || one_artist) && one_number(a, b)) || (one_album || one_artist) && close
}

static PRETENDING: AtomicBool = AtomicBool::new(cfg!(test));

/// For tests: from now on no real iPod is looked for, and none is written to, whatever else goes wrong.
pub fn only_pretend() {
    PRETENDING.store(true, Relaxed);
}

/// A drive, and not a folder that was given a letter.
fn is_real(root: &Path) -> bool {
    let mut to = [0u16; 512];
    let letter: String = root.to_string_lossy().chars().take(2).collect();
    // SAFETY: the array outlives the call.
    let n = unsafe { QueryDosDeviceW(&HSTRING::from(letter), Some(&mut to)) } as usize;
    root.parent().is_none() && !String::from_utf16_lossy(&to[..n.min(512)]).starts_with(r"\??\")
}

pub fn may_write(root: &Path) -> bool {
    !PRETENDING.load(Relaxed) || !is_real(root)
}

pub enum News {
    /// All that are there, whenever that changed.
    All(Vec<Arc<Ipod>>),
    Say(String),
}

pub enum Ask {
    /// Something came or went, maybe.
    Look,
    /// Something was written to this one: two lists of the same size, written shortly after each other, look the same.
    Written(PathBuf),
    /// Look for all, those that were ejected too.
    LookAgain,
    /// Make it ready to be unplugged.
    Eject(PathBuf),
    /// The songs in the "Music" folder of the iPod there; if they are only the first ones, of how many.
    Files(PathBuf, Vec<Arc<Track>>, Option<usize>),
}

/// Look for iPods from now on. `more` are folders that are taken
/// for iPods, for tests; `data` is where the tags read from an iPod's files are kept.
pub fn watch(more: Vec<PathBuf>, data: PathBuf, tell: impl Fn(News) + Send + 'static) -> Sender<Ask> {
    // SAFETY: a plain setting: no box "There is no disk in the drive", which an empty card reader would bring up.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    let (ask, asked) = channel();
    let to_self = ask.clone();
    std::thread::Builder::new().name("ipods".into()).spawn(move || run(&asked, &to_self, &more, &data, &tell)).expect("a thread");
    ask
}

fn run(asked: &Receiver<Ask>, to_self: &Sender<Ask>, more: &[PathBuf], data: &Path, tell: &dyn Fn(News)) {
    let mut known: Vec<Arc<Ipod>> = vec![];
    // These still have a letter; to look there would take them back.
    let mut ejected: Vec<PathBuf> = vec![];
    // The drive may come a little after the message that says so: look again a few times.
    let mut again: &[u64] = &[];
    let mut look = true;
    loop {
        if look {
            let letters = drives();
            ejected.retain(|r| letters.contains(r) || more.contains(r));
            let roots = letters.into_iter().chain(more.iter().cloned()).filter(|r| !ejected.contains(r));
            let now = find(roots, &known);
            let same = now.len() == known.len() && now.iter().zip(&known).all(|(a, b)| Arc::ptr_eq(a, b));
            for ipod in now.iter().filter(|i| !known.iter().any(|k| Arc::ptr_eq(k, i))) {
                read_files(ipod, data.to_path_buf(), to_self.clone());
            }
            if !same {
                known = now;
                tell(News::All(known.clone()));
            }
        }
        let next = match again {
            [] => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            [wait, ..] => asked.recv_timeout(Duration::from_millis(*wait)),
        };
        look = true;
        match next {
            Ok(Ask::Look) => again = &[300, 1000, 2500],
            Ok(Ask::Written(root)) => {
                if let Some(ipod) = known.iter_mut().find(|i| i.root == root) {
                    *ipod = Arc::new(Ipod { stamp: vec![], ..Ipod::clone(ipod) });
                }
            }
            Ok(Ask::LookAgain) => ejected.clear(),
            Ok(Ask::Files(root, files, reading)) => {
                look = false;
                let Some(ipod) = known.iter_mut().find(|i| i.root == root) else { continue };
                // The first ones only if they are more than those known from before.
                let new = if reading.is_some() { files.len() > ipod.files.len() } else { !same_songs(&ipod.files, &files) };
                if new || ipod.reading != reading {
                    let files = if new { files } else { ipod.files.clone() };
                    *ipod = Arc::new(Ipod { files, reading, ..Ipod::clone(ipod) });
                    tell(News::All(known.clone()));
                }
            }
            Ok(Ask::Eject(root)) => {
                look = false;
                let Some(i) = known.iter().position(|i| i.root == root) else { continue };
                match eject(&root) {
                    Ok(()) => {
                        let gone = known.remove(i);
                        ejected.push(root);
                        tell(News::All(known.clone()));
                        tell(News::Say(say!("“{}” can be unplugged now", gone.name)));
                    }
                    Err(why) => tell(News::Say(say!("“{}” can't be ejected: {}", known[i].name, why))),
                }
            }
            Err(RecvTimeoutError::Timeout) => again = &again[1..],
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn same_songs(a: &[Arc<Track>], b: &[Arc<Track>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a == b)
}

fn drives() -> Vec<PathBuf> {
    // SAFETY: plain questions to Windows.
    let there = unsafe { GetLogicalDrives() };
    let letters = (0..26u8).filter(|i| there >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i) as char));
    // An iPod may be a "removable" (2) or a "fixed" (3) drive, whatever is in it.
    letters.filter(|d| matches!(unsafe { GetDriveTypeW(&HSTRING::from(d)) }, 2 | 3)).map(PathBuf::from).filter(|r| may_write(r)).collect()
}

/// Write what is still waiting, and let go of the drive, as "Safely remove" does.
fn eject(root: &Path) -> Result<(), String> {
    if !is_real(root) {
        return Ok(()); // a folder: there is nothing to let go of
    }
    if !may_write(root) {
        return Err(t("this is a test").into());
    }
    let letter: String = root.to_string_lossy().chars().take(2).collect();
    // SAFETY: the handle is closed at the end, and the one byte that is passed outlives its call.
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let drive = CreateFileW(&HSTRING::from(format!(r"\\.\{letter}")), (GENERIC_READ | GENERIC_WRITE).0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None);
        let drive: HANDLE = drive.map_err(|e| e.message())?;
        let does = |what: u32| DeviceIoControl(drive, what, None, 0, None, 0, None, None);
        let _ = FlushFileBuffers(drive);
        // Something may hold it for a moment: the player, or a virus scanner.
        let locked = (0..20).any(|i| {
            std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 150 }));
            does(FSCTL_LOCK_VOLUME).is_ok()
        });
        let done = if !locked {
            Err(t("a program is still using it").to_string())
        } else {
            let done = does(FSCTL_DISMOUNT_VOLUME).map_err(|e| e.message());
            let allow = [0u8];
            let _ = DeviceIoControl(drive, IOCTL_STORAGE_MEDIA_REMOVAL, Some(allow.as_ptr().cast()), 1, None, 0, None, None);
            let _ = does(IOCTL_STORAGE_EJECT_MEDIA);
            done
        };
        let _ = CloseHandle(drive);
        done
    }
}

pub fn space(root: &Path) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0, 0);
    // SAFETY: both numbers outlive the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some((free, all))
}

/// When it was changed last.
pub fn age(file: &Path) -> Option<i64> {
    let time = std::fs::metadata(file).and_then(|m| m.modified()).ok()?;
    time.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

fn find(roots: impl Iterator<Item = PathBuf>, known: &[Arc<Ipod>]) -> Vec<Arc<Ipod>> {
    let roots = roots.filter(|r| r.join("iPod_Control").is_dir());
    let read = |root: PathBuf| {
        let stamp = stamp(&root);
        let before = known.iter().find(|k| k.root == root);
        if let Some(before) = before.filter(|k| k.stamp == stamp && k.space == space(&root)) {
            return Some(before.clone());
        }
        let mut ipod = read(&root, stamp)?;
        if let Some(before) = before {
            ipod.files = before.files.clone(); // until they are read again
        }
        Some(Arc::new(ipod))
    };
    roots.filter_map(read).collect()
}

/// Size and time of a file: the same again, and it is the same file still.
pub type Stamp = Option<(u64, SystemTime)>;

pub fn stamp_of(file: &Path) -> Stamp {
    std::fs::metadata(file).ok().and_then(|m| Some((m.len(), m.modified().ok()?)))
}

fn stamp(root: &Path) -> Vec<Stamp> {
    ["iPod_Control/iTunes/iTunesDB", "iPod_Control/iTunes/Play Counts", "Music", ".rockbox/rockbox.ipod", "Photos/Photo Database"].map(|f| stamp_of(&root.join(f))).into()
}

/// What is there, all but the songs outside of its database: those take longer.
fn read(root: &Path, stamp: Vec<Stamp>) -> Option<Ipod> {
    let (space, now) = (space(root), Instant::now());
    let device = Device::find(root, space.map_or(0, |s| s.1))?;
    let model = device.model.or(device.model_number.as_deref()).unwrap_or("iPod").to_string();
    let system = System::find(root);
    let kept = put::copies(root).map(|copy| age(&copy));
    let is_there = device.database().is_file();
    let mut refuses = put::refusal(&device, &system);
    let writable = may_write(root) && put::may_go_back(&device, &system);
    if !may_write(root) {
        refuses = Some(t("This is a test: a real iPod is only read").into());
    } else if writable && kept != [None, None] && (refuses.is_some() || !is_there) {
        refuses = Some(t(if is_there { "This iPod's song list is damaged. “Go back…” on its page brings an earlier one back" } else { "This iPod's song list is gone. “Go back…” on its page brings an earlier one back" }).into());
    } else if !is_there {
        refuses = refuses.or(Some(t("This iPod has no song list yet: it has to be set up in iTunes first").into()));
    }
    let facts = Facts {
        used: [0, 0, size_of(&root.join("Photos").join("Thumbs"))],
        known_by: device.known_by,
        number: device.model_number.clone(),
        serial: device.serial.clone(),
        guid: device.guid.clone(),
        whose: device.guid.clone().or(device.serial.clone()).unwrap_or_default(),
        signature: match device.scheme {
            Scheme::None => t("None needed"),
            Scheme::Hash58 => "hash58",
            Scheme::Hash72 => "hash72",
            Scheme::HashAb => "hashAB",
            Scheme::Unknown => t("Not known"),
        },
        writable,
        kept,
        skipped: vec![],
    };
    let mut ipod = Ipod { facts, root: root.into(), name: model.clone(), model, system: system.name(), space, refuses, stamp, read: Some(now), ..Ipod::default() };
    let library = match std::fs::read(device.database()) {
        Ok(bytes) => Library::read(&bytes).map_err(|e| e.to_string()).map(|mut library| {
            // Stars that were given on the iPod wait there until the list is written.
            let counts = std::fs::read(device.database().with_file_name("Play Counts")).ok().and_then(|f| play_counts::parse(&f));
            if let (Some(counts), Ok(database)) = (counts, Database::parse(&bytes)) {
                play_counts::show(&counts, &database, &mut library);
            }
            library
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library::default()),
        Err(e) => Err(e.to_string()),
    };
    match library {
        Ok(library) => {
            fill(&mut ipod, &device, library);
            if !matches!(system, System::Encore(_)) {
                ipod.facts.skipped.clear();
            }
        }
        Err(why) => {
            ipod.trouble = Some(why);
            ipod.refuses = ipod.refuses.or(Some(t("This iPod's song list can't be read, so nothing is written to it").into()));
            ipod.stamp.clear(); // try again the next time
        }
    }
    // Another system than Apple's doesn't look at them: there they are shown only if some are left from before.
    let is_apples = matches!(system, System::Apple);
    ipod.shows_videos = is_apples && device.generation.shows_films() || !ipod.videos.is_empty();
    ipod.shows_covers = is_apples && !sizes(Of::Songs, device.generation).is_empty();
    ipod.shows_words = is_apples && device.generation.shows_words();
    let any = album::database(root).is_file();
    if any || is_apples && device.generation.shows_photos() {
        match Album::read(root, device.generation) {
            Ok(album) => ipod.photos = Some(Arc::new(album)).filter(|a| is_apples || !a.list.is_empty()),
            Err(why) => ipod.no_photos = Some(why),
        }
    }
    Some(ipod)
}

fn fill(ipod: &mut Ipod, device: &Device, library: Library) {
    ipod.damaged = library.warnings.len();
    if ipod.damaged > 0 && ipod.refuses.is_none() {
        ipod.refuses = Some(t("Part of this iPod's song list is damaged, so nothing is written to it").into());
    }
    // Which files there are: some fifty folders to read, instead of asking for each song.
    let folders = std::fs::read_dir(device.root.join("iPod_Control").join("Music")).into_iter().flatten().flatten();
    let mut used = 0;
    let mut there = HashSet::new();
    for f in folders {
        let folder = f.file_name().to_string_lossy().to_lowercase();
        for f in std::fs::read_dir(f.path()).into_iter().flatten().flatten() {
            used += f.metadata().map_or(0, |m| m.len()); // it came with the name
            there.insert(format!("{folder}/{}", f.file_name().to_string_lossy().to_lowercase()));
        }
    }
    let is_there = |location: &str, file: &Path| match location.to_lowercase().strip_prefix(":ipod_control:music:") {
        Some(rest) => there.contains(&rest.replace(':', "/")),
        None => file.is_file(),
    };

    let mut by_id = HashMap::new();
    for t in &library.tracks {
        if t.is_video() {
            ipod.facts.used[1] += t.file_size as u64;
        }
        let location = t.location.as_deref().unwrap_or_default();
        if let Some(kind) = not_for_encore(t).filter(|_| !t.is_video()) {
            match ipod.facts.skipped.iter_mut().find(|s| s.0 == kind) {
                Some((_, n)) => *n += 1,
                None => ipod.facts.skipped.push((kind, 1)),
            }
        }
        let file = device.file(location);
        let gone = !file.as_deref().is_some_and(|f| is_there(location, f));
        ipod.gone += (gone && !t.is_video()) as usize;
        // Without a file it still needs a path of its own: that is what tells songs apart.
        let path = file.unwrap_or_else(|| device.root.join(format!("song {} without a file", t.id)));
        let track = Arc::new(Track::on_ipod(t, path, gone));
        if track.film {
            ipod.videos.push(track);
            continue;
        }
        by_id.insert(t.id, track.clone());
        ipod.songs.push(track);
    }
    ipod.facts.used[0] = used.saturating_sub(ipod.facts.used[1]);
    for p in &library.playlists {
        if p.is_master {
            if !p.name.trim().is_empty() {
                ipod.name = p.name.trim().into();
            }
            if ipod.facts.whose.is_empty() {
                ipod.facts.whose = format!("{:x}", p.pid);
            }
            continue;
        }
        let name = if p.name.trim().is_empty() { t("Without a name").into() } else { p.name.trim().to_string() };
        ipod.playlists.push(List { pid: p.pid, name, songs: p.tracks.iter().filter_map(|id| by_id.get(id).cloned()).collect(), fixed: p.is_smart || p.is_podcast || p.pid == 0, lost: 0 });
    }
}

/// Encore OS plays FLAC and Apple Lossless; None if it is one of those.
fn not_for_encore(t: &mixtape_core::read::Track) -> Option<&'static str> {
    let ending = t.location.as_deref().unwrap_or_default().rsplit('.').next().unwrap_or_default().to_lowercase();
    // The other Mixtape called all of these AAC once. That is never so large.
    let kbps = if t.bitrate > 0 { t.bitrate as u64 } else { (t.file_size as u64 * 8).checked_div(t.length_ms as u64).unwrap_or(0) };
    match (ending.as_str(), t.file_type.as_deref().unwrap_or_default()) {
        ("flac", _) => None,
        (_, kind) if kind.contains("Lossless") => None,
        ("m4a" | "m4b", _) if kbps >= 500 => None,
        ("mp3", _) => Some("MP3"),
        ("wav", _) => Some("WAV"),
        ("aif" | "aiff", _) => Some("AIFF"),
        ("aa" | "aax", _) => Some("Audible"),
        _ => Some("AAC"),
    }
}

/// Of all files in a folder.
fn size_of(folder: &Path) -> u64 {
    std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

/// For a picture of the window: the iPod in this folder, with all its songs.
pub fn look(root: &Path, data: &Path) -> Option<Ipod> {
    let ipod = read(root, stamp(root))?;
    let (to_self, told) = channel();
    read_files(&ipod, data.to_path_buf(), to_self);
    let files = told.iter().find_map(|ask| if let Ask::Files(_, files, None) = ask { Some(files) } else { None }).unwrap_or_default();
    Some(Ipod { files, ..ipod })
}

/// The songs in the "Music" folder: their tags have to be read, so what was read is kept on this computer.
fn read_files(ipod: &Ipod, data: PathBuf, tell: Sender<Ask>) {
    let folder = ipod.root.join("Music");
    if !folder.is_dir() {
        return;
    }
    let mut hasher = std::hash::DefaultHasher::new();
    (ipod.root.as_path(), &ipod.name).hash(&mut hasher);
    let file = data.join(format!("ipod-{:016x}.json", hasher.finish()));
    let root = ipod.root.clone();
    std::thread::spawn(move || {
        let known = library::load(&file);
        let first = |f| {
            if let Found::Some(songs, of) = f {
                let _ = tell.send(Ask::Files(root.clone(), songs, Some(of)));
            }
        };
        let Some(songs) = library::scan(std::slice::from_ref(&folder), &known, &|| root.is_dir(), &first) else { return };
        // Pulled out meanwhile: then what was read may be only names of files.
        if !root.join("iPod_Control").is_dir() {
            return;
        }
        if !same_songs(&known, &songs) {
            library::save(&file, &songs);
        }
        let _ = tell.send(Ask::Files(root, songs, None));
    });
}

/// What Windows tells every window.
pub enum Sign {
    /// Something was plugged in or out.
    Plugged,
    /// Windows is about to end, or the user leaves; nobody is asked once more.
    Leaving,
}

pub fn listen(window: isize, tell: Box<dyn Fn(Sign)>) {
    unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, tell: usize) -> LRESULT {
        let sign = match message {
            // Came, went, or "something is different".
            WM_DEVICECHANGE if matches!(w.0, 0x8000 | 0x8004 | 0x0007) => Some(Sign::Plugged),
            WM_QUERYENDSESSION => Some(Sign::Leaving),
            _ => None,
        };
        // SAFETY: made below, and never freed.
        sign.into_iter().for_each(unsafe { &*(tell as *const Box<dyn Fn(Sign)>) });
        // SAFETY: what came is passed on as it is.
        unsafe { DefSubclassProc(window, message, w, l) }
    }
    let tell = Box::into_raw(Box::new(tell));
    // SAFETY: a window of this thread; what it calls lives as long as the program.
    let _ = unsafe { SetWindowSubclass(HWND(window as *mut _), Some(heard), 1, tell as usize) };
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An iPod with six songs, of which the first `files` have theirs, and two playlists.
    pub fn sample(root: &Path, files: usize) -> Ipod {
        let song = |i: usize| {
            let mut t = Track::named(&format!("p{i}"), if i.is_multiple_of(2) { "Even" } else { "Odd" }, "On the iPod");
            t.path = root.join(format!("iPod_Control/Music/F00/{i}.mp3"));
            t.gone = i >= files;
            (t.id, t.more) = (i as u32 + 1, Some(Box::default()));
            Arc::new(t)
        };
        let songs: Vec<_> = (0..6).map(song).collect();
        Ipod { root: root.into(), name: "ANNAIPOD".into(), model: "iPod mini (2nd gen)".into(), gone: 6 - files, space: Some((1 << 30, 4 << 30)),
            playlists: vec![List { pid: 11, name: "Party".into(), songs: vec![songs[3].clone(), songs[0].clone(), songs[3].clone()], ..List::default() }, List { pid: 12, name: "Empty".into(), ..List::default() }], songs, ..Ipod::default() }
    }

    #[test]
    fn the_same_song_or_another() {
        let song = |artist: &str, album: &str, seconds: f64, place: u32| {
            let mut t = Track::named("Interlude", artist, album);
            (t.seconds, t.place) = (seconds, place);
            t
        };
        let is_same = |a: Track, b: Track| {
            assert_eq!(same_song(&a, &b), same_song(&b, &a));
            same_song(&a, &b)
        };
        let one = || song("A; B", "X", 60.0, 1003);
        assert!(is_same(one(), song("a", "x", 61.0, 1003)) && is_same(one(), song("A", "X (Deluxe)", 61.0, 1009)) && is_same(one(), song("C", "X", 61.0, 0)));
        // Programs measure some files differently; but an album may have several of that name.
        assert!(is_same(one(), song("A", "X", 75.0, 3)) && is_same(one(), song("A", "X", 75.0, 0)) && !is_same(one(), song("A", "X", 75.0, 1009)));
        assert!(!is_same(one(), song("A", "Y", 75.0, 1003)) && !is_same(one(), song("C", "Y", 60.0, 1003)));
        // Of two there the right one is found; and a file here doesn't stand for the other one when that is to be deleted.
        let me = |mut t: Track| {
            t.path = std::env::current_exe().unwrap();
            Arc::new(t)
        };
        let both = [me(song("A", "X", 61.0, 1009)), me(song("A", "X", 62.5, 1003))];
        assert_eq!(Known::new(&both).find(&one()).unwrap().place, 1003);
        let files = |here: Track, there: (&str, &str, u32, u32, u32)| {
            let (artist, album, seconds, disc_number, track_number) = there;
            let there = mixtape_core::read::Track { title: Some("Interlude".into()), artist: Some(artist.into()), album: Some(album.into()), length_ms: seconds * 1000, disc_number, track_number, ..Default::default() };
            Known::new(&[me(here)]).files(&Track::on_ipod(&there, "X:/a.mp3".into(), false)).count()
        };
        assert_eq!([("a", "x", 61, 1, 3), ("A", "X", 61, 1, 0), ("A", "X", 61, 1, 9), ("A", "X (Live)", 61, 1, 3), ("A", "X", 75, 1, 3), ("A", "X", 61, 2, 3)].map(|t| files(one(), t)), [1, 1, 0, 0, 0, 0]);
        // On the second disc; and a list that says nothing of discs.
        assert_eq!([("A", "X", 61, 2, 3), ("A", "X", 61, 1, 3), ("A", "X", 61, 0, 3), ("A", "X", 61, 0, 4)].map(|t| files(song("A", "X", 60.0, 2003), t)), [1, 0, 1, 0]);
        // Without any names it is the length alone; and no name isn't a name that they share.
        assert!(is_same(song("", "", 60.0, 0), song("", "", 61.0, 0)) && !is_same(song("", "", 60.0, 0), song("", "", 75.0, 0)) && !is_same(song("", "X", 60.0, 0), song("", "Y", 60.0, 0)));
    }

    #[test]
    fn an_ipod_comes_changes_and_goes() {
        let folder = std::env::temp_dir().join(format!("mixtape-ipod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (root, data) = (folder.join("ipod"), folder.join("data"));
        for f in ["iPod_Control/iTunes", "iPod_Control/Device", "Music/Sub"] {
            std::fs::create_dir_all(root.join(f)).unwrap();
        }
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(root.join("iPod_Control/Device/SysInfo"), "ModelNumStr: M9807\n").unwrap();
        std::fs::write(root.join("iPod_Control/iTunes/iTunesDB"), "not one").unwrap();
        std::fs::write(root.join("Music/Sub/Séta.flac"), "x").unwrap();
        let (tell, told) = channel();
        let ask = watch(vec![root.clone()], data.clone(), move |news| drop(tell.send(news)));
        let news = || told.recv_timeout(Duration::from_secs(20)).expect("an answer");
        let next = || if let News::All(all) = news() { all.into_iter().filter(|i| i.root.starts_with(std::env::temp_dir())).collect::<Vec<_>>() } else { panic!("not a word") };
        let first = next();
        assert_eq!((first[0].name.as_str(), first[0].songs.len(), first[0].trouble.is_some()), ("iPod mini (2nd gen)", 0, true));
        // One more is told of if another drive comes just now.
        let with_files = std::iter::repeat_with(next).take(5).find(|all| !all[0].files.is_empty()).unwrap();
        assert_eq!(with_files[0].files.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Séta"]);

        // While many are being read, the first ones are shown; but never fewer than there were.
        let some = |n: usize| (0..n).map(|i| Arc::new(Track::named(&i.to_string(), "", ""))).collect::<Vec<_>>();
        ask.send(Ask::Files(root.clone(), some(2), Some(9))).unwrap();
        let part = next();
        assert_eq!((part[0].files.len(), part[0].reading), (2, Some(9)));
        ask.send(Ask::Files(root.clone(), some(1), Some(9))).unwrap();
        ask.send(Ask::Files(root.clone(), with_files[0].files.clone(), None)).unwrap();
        let all = next();
        assert_eq!((all[0].files.len(), all[0].reading), (1, None));

        // A new database: read again, and the files stay in sight meanwhile. No list is an empty iPod, not a damaged one.
        std::fs::remove_file(root.join("iPod_Control/iTunes/iTunesDB")).unwrap();
        ask.send(Ask::Look).unwrap();
        let second = next();
        assert!(second[0].trouble.is_none() && second[0].files.len() == 1);
        // Ejected: it isn't looked at again until it is asked for, or was unplugged.
        ask.send(Ask::Eject(root.clone())).unwrap();
        assert!(next().is_empty() && matches!(news(), News::Say(s) if s.contains("can be unplugged")));
        ask.send(Ask::Look).unwrap();
        ask.send(Ask::LookAgain).unwrap();
        assert_eq!(next().len(), 1);
        assert_eq!(next()[0].files.len(), 1);
        // Pulled out.
        std::fs::rename(root.join("iPod_Control"), root.join("gone")).unwrap();
        ask.send(Ask::Look).unwrap();
        assert!(next().is_empty());
        assert!(std::fs::read_dir(&data).unwrap().count() == 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
