//! The iPods that are connected, and what is on them. They are only read: no file on them is ever opened for writing.
//! A thread of its own looks when it starts, when Windows says that a drive came or went, and when asked.
#![allow(unsafe_code)]

use crate::library::{self, Found, Track};
use mixtape_core::device::{Device, System};
use mixtape_core::read::Library;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetErrorMode};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::WM_DEVICECHANGE;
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
    pub videos: usize,
    pub playlists: Vec<(String, Vec<Arc<Track>>)>,
    /// Songs in its "Music" folder, which are in no list of iTunes': Rockbox and Encore OS play them.
    pub files: Vec<Arc<Track>>,
    /// These are being read now: so many are to come in all.
    pub reading: Option<usize>,
    /// Parts of the database that made no sense and were left out.
    pub damaged: usize,
    /// The songs couldn't be read; why.
    pub trouble: Option<String>,
    /// Sizes and times of its databases. The same again: nothing has changed.
    stamp: Vec<Option<(u64, SystemTime)>>,
}

pub enum Ask {
    /// Something came or went, maybe.
    Look,
    /// The songs in the "Music" folder of the iPod there; if they are only the first ones, of how many.
    Files(PathBuf, Vec<Arc<Track>>, Option<usize>),
}

/// Look for iPods from now on. `tell` gets all that are there whenever that changed. `more` are folders that are taken
/// for iPods, for tests; `data` is where the tags read from an iPod's files are kept.
pub fn watch(more: Vec<PathBuf>, data: PathBuf, tell: impl Fn(Vec<Arc<Ipod>>) + Send + 'static) -> Sender<Ask> {
    // SAFETY: a plain setting: no box "There is no disk in the drive", which an empty card reader would bring up.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    let (ask, asked) = channel();
    let to_self = ask.clone();
    std::thread::Builder::new().name("ipods".into()).spawn(move || run(&asked, &to_self, &more, &data, &tell)).expect("a thread");
    ask
}

fn run(asked: &Receiver<Ask>, to_self: &Sender<Ask>, more: &[PathBuf], data: &Path, tell: &dyn Fn(Vec<Arc<Ipod>>)) {
    let mut known: Vec<Arc<Ipod>> = vec![];
    // The drive may come a little after the message that says so: look again a few times.
    let mut again: &[u64] = &[];
    let mut look = true;
    loop {
        if look {
            let now = find(more, &known);
            let same = now.len() == known.len() && now.iter().zip(&known).all(|(a, b)| Arc::ptr_eq(a, b));
            for ipod in now.iter().filter(|i| !known.iter().any(|k| Arc::ptr_eq(k, i))) {
                read_files(ipod, data.to_path_buf(), to_self.clone());
            }
            if !same {
                known = now;
                tell(known.clone());
            }
        }
        let next = match again {
            [] => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            [wait, ..] => asked.recv_timeout(Duration::from_millis(*wait)),
        };
        look = true;
        match next {
            Ok(Ask::Look) => again = &[300, 1000, 2500],
            Ok(Ask::Files(root, files, reading)) => {
                look = false;
                let Some(ipod) = known.iter_mut().find(|i| i.root == root) else { continue };
                // The first ones only if they are more than those known from before.
                let new = if reading.is_some() { files.len() > ipod.files.len() } else { !same_songs(&ipod.files, &files) };
                if new || ipod.reading != reading {
                    let files = if new { files } else { ipod.files.clone() };
                    *ipod = Arc::new(Ipod { files, reading, ..Ipod::clone(ipod) });
                    tell(known.clone());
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
    letters.filter(|d| matches!(unsafe { GetDriveTypeW(&HSTRING::from(d)) }, 2 | 3)).map(PathBuf::from).collect()
}

fn space(root: &Path) -> Option<(u64, u64)> {
    let (mut free, mut all) = (0, 0);
    // SAFETY: both numbers outlive the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), None, Some(&mut all), Some(&mut free)) }.ok()?;
    Some((free, all))
}

fn find(more: &[PathBuf], known: &[Arc<Ipod>]) -> Vec<Arc<Ipod>> {
    let roots = drives().into_iter().chain(more.iter().cloned()).filter(|r| r.join("iPod_Control").is_dir());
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

fn stamp(root: &Path) -> Vec<Option<(u64, SystemTime)>> {
    let of = |name: &str| std::fs::metadata(root.join(name)).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    vec![of("iPod_Control/iTunes/iTunesDB"), of("Music"), of(".rockbox/rockbox.ipod")]
}

/// What is there, all but the songs outside of its database: those take longer.
fn read(root: &Path, stamp: Vec<Option<(u64, SystemTime)>>) -> Option<Ipod> {
    let space = space(root);
    let device = Device::find(root, space.map_or(0, |s| s.1))?;
    let model = device.model.or(device.model_number.as_deref()).unwrap_or("iPod").to_string();
    let mut ipod = Ipod { root: root.into(), name: model.clone(), model, system: System::find(root).name(), space, stamp, ..Ipod::default() };
    let library = match std::fs::read(device.database()) {
        Ok(bytes) => Library::read(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Library::default()),
        Err(e) => Err(e.to_string()),
    };
    match library {
        Ok(library) => fill(&mut ipod, &device, library),
        Err(why) => {
            ipod.trouble = Some(why);
            ipod.stamp.clear(); // try again the next time
        }
    }
    Some(ipod)
}

fn fill(ipod: &mut Ipod, device: &Device, library: Library) {
    ipod.damaged = library.warnings.len();
    // Which files there are: some fifty folders to read, instead of asking for each song.
    let folders = std::fs::read_dir(device.root.join("iPod_Control").join("Music")).into_iter().flatten().flatten();
    let names = |f: std::fs::DirEntry| {
        let folder = f.file_name().to_string_lossy().to_lowercase();
        std::fs::read_dir(f.path()).into_iter().flatten().flatten().map(move |f| format!("{folder}/{}", f.file_name().to_string_lossy().to_lowercase()))
    };
    let there: HashSet<String> = folders.flat_map(names).collect();
    let is_there = |location: &str, file: &Path| match location.to_lowercase().strip_prefix(":ipod_control:music:") {
        Some(rest) => there.contains(&rest.replace(':', "/")),
        None => file.is_file(),
    };

    let mut by_id = HashMap::new();
    for t in &library.tracks {
        if t.is_video() {
            ipod.videos += 1;
            continue;
        }
        let location = t.location.as_deref().unwrap_or_default();
        let file = device.file(location);
        let gone = !file.as_deref().is_some_and(|f| is_there(location, f));
        ipod.gone += gone as usize;
        // Without a file it still needs a path of its own: that is what tells songs apart.
        let path = file.unwrap_or_else(|| device.root.join(format!("song {} without a file", t.id)));
        let track = Arc::new(Track::on_ipod(t, path, gone));
        by_id.insert(t.id, track.clone());
        ipod.songs.push(track);
    }
    for p in &library.playlists {
        if p.is_master {
            if !p.name.trim().is_empty() {
                ipod.name = p.name.trim().into();
            }
            continue;
        }
        let name = if p.name.trim().is_empty() { "Without a name".into() } else { p.name.trim().to_string() };
        ipod.playlists.push((name, p.tracks.iter().filter_map(|id| by_id.get(id).cloned()).collect()));
    }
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

/// Windows tells every window that something was plugged in or out; the thread is to hear of it.
pub fn listen(window: isize, ask: Sender<Ask>) {
    unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, ask: usize) -> LRESULT {
        // Came, went, or "something is different".
        if message == WM_DEVICECHANGE && matches!(w.0, 0x8000 | 0x8004 | 0x0007) {
            // SAFETY: made below, and never freed.
            let _ = unsafe { &*(ask as *const Sender<Ask>) }.send(Ask::Look);
        }
        // SAFETY: what came is passed on as it is.
        unsafe { DefSubclassProc(window, message, w, l) }
    }
    let ask = Box::into_raw(Box::new(ask));
    // SAFETY: a window of this thread; the sender lives as long as the program.
    let _ = unsafe { SetWindowSubclass(HWND(window as *mut _), Some(heard), 1, ask as usize) };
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
            Arc::new(t)
        };
        let songs: Vec<_> = (0..6).map(song).collect();
        Ipod { root: root.into(), name: "ANNAIPOD".into(), model: "iPod mini (2nd gen)".into(), gone: 6 - files, space: Some((1 << 30, 4 << 30)),
            playlists: vec![("Party".into(), vec![songs[3].clone(), songs[0].clone(), songs[3].clone()]), ("Empty".into(), vec![])], songs, ..Ipod::default() }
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
        let ask = watch(vec![root.clone()], data.clone(), move |all| drop(tell.send(all.into_iter().filter(|i| i.root.starts_with(std::env::temp_dir())).collect::<Vec<_>>())));
        let next = || told.recv_timeout(Duration::from_secs(20)).expect("an answer");
        let first = next();
        assert_eq!((first[0].name.as_str(), first[0].songs.len(), first[0].trouble.is_some()), ("iPod mini (2nd gen)", 0, true));
        let with_files = next();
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
        // Pulled out.
        std::fs::rename(root.join("iPod_Control"), root.join("gone")).unwrap();
        ask.send(Ask::Look).unwrap();
        assert!(next().is_empty());
        assert!(std::fs::read_dir(&data).unwrap().count() == 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
