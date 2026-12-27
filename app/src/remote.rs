//! What OrbitOverlay's watch in VR shows of Mixtape and does with it: it asks through a pipe of this computer, one line
//! of JSON each time, and gets one back. The words of the two are in its `docs/mixtape-remote.md`. Only programs of
//! whoever is signed in to Windows can open the pipe.
#![allow(unsafe_code)]

use crate::cover;
use crate::ipod::List;
use crate::library::Track;
use crate::lyrics::{self, Answer, Kept};
use crate::queue::Repeat;
use crate::ui::key_of_album;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicU8, Ordering::AcqRel, Ordering::Acquire};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::Arc;
use std::time::Duration;

pub const PIPE: &str = "Mixtape.Remote.v1";
/// The window has to answer so soon, or it is busy.
const WAITS: Duration = Duration::from_secs(2);
/// A longer line is nonsense. One that plays a whole library is about 250 KB.
const LINE: u64 = 8 << 20;
/// So many of the songs that wait are named.
pub const QUEUE: usize = 100;
const BUSY: &str = "Mixtape is busy - try again in a moment";

/// What the window is asked.
pub enum Ask {
    Name,
    State,
    Songs,
    /// Which song's words are to be shown.
    Words,
    Do(Does),
}

#[derive(Debug, PartialEq)]
pub enum Does {
    /// None is the other of the two.
    Play(Option<bool>),
    Step(bool),
    Seek(f64),
    Volume(f32),
    Shuffle(bool),
    Repeat(Repeat),
    /// These, from the how manyth on.
    Songs(Vec<String>, usize),
    /// Before the others that wait, or after them.
    Add(Vec<String>, bool),
    Drop(Option<usize>),
    Move(usize, usize),
    Jump(usize),
    Rate(u8),
}

/// What it says.
pub enum Said {
    Name(Option<String>),
    State(State),
    Songs(Songs),
    Words(Option<(Arc<Track>, Kept, i32)>),
    /// Done, or why not.
    Done(Result<(), String>),
}

#[derive(Clone, Default)]
pub struct State {
    pub song: Option<Arc<Track>>,
    pub stars: u8,
    pub playing: bool,
    pub at: f64,
    pub seconds: f64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub queue: Vec<Arc<Track>>,
    /// Another number once there are other songs or playlists; and for the words of the song, with their shift in ms.
    pub songs: u64,
    pub words: (u64, i32),
}

pub struct Songs {
    pub which: u64,
    pub songs: Vec<Arc<Track>>,
    /// With what each is known by.
    pub lists: Vec<(String, List)>,
}

/// A question, and the way back.
pub struct Asked(Ask, SyncSender<Said>, Arc<AtomicU8>);

impl Asked {
    /// None if nobody waits for it any more: then it mustn't be done either.
    pub fn take(self) -> Option<(Ask, SyncSender<Said>)> {
        self.2.compare_exchange(0, 1, AcqRel, Acquire).is_ok().then_some((self.0, self.1))
    }
}

type Tell = dyn Fn(Asked) + Send;

/// A song's name there: that of an iPod is known by its number.
pub fn id(song: &Track) -> String {
    if song.more.is_some() && song.art.0 != 0 { song.art.0.to_string() } else { format!("file:{}", song.path.display()) }
}

/// From now on, for as long as the program runs. If somebody else has the pipe, it is tried again.
pub fn begin(pipe: String, tell: impl Fn(Asked) + Send + 'static) {
    std::thread::spawn(move || {
        let mut server = Server { tell: Box::new(tell), seen: None, versions: [1; 4], covers: HashMap::new(), all: false };
        loop {
            if let Some(file) = pipe::open(&pipe) {
                while pipe::connect(&file) {
                    let _ = server.serve(&file);
                    pipe::disconnect(&file);
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

struct Server {
    tell: Box<Tell>,
    seen: Option<State>,
    /// Of everything, the queue, the songs and the words: each goes up when that has changed.
    versions: [u64; 4],
    /// The words for covers that were said, and a song with each; and whether those of all songs are among them.
    covers: HashMap<String, Arc<Track>>,
    all: bool,
}

fn number(all: &Value, name: &str) -> Option<i64> {
    all[name].as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e15).map(|n| n as i64)
}

/// A place in a list; one before its beginning is as wrong as one behind its end.
fn place(all: &Value, name: &str) -> Option<usize> {
    number(all, name).map(|n| usize::try_from(n).unwrap_or(usize::MAX))
}

fn ids(all: &Value) -> Option<Vec<String>> {
    let ids: Option<Vec<_>> = all["ids"].as_array()?.iter().map(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string()))).collect();
    ids.filter(|i| !i.is_empty())
}

fn command(name: &str, all: &Value) -> Result<Does, String> {
    let needs = |what: &str| format!("{name} needs {what}");
    Ok(match name {
        "play" => Does::Play(Some(true)),
        "pause" => Does::Play(Some(false)),
        "toggle" => Does::Play(None),
        "next" => Does::Step(true),
        "prev" => Does::Step(false),
        "seek" => Does::Seek(all["ms"].as_f64().ok_or_else(|| needs("ms"))? / 1000.0),
        "volume" => Does::Volume(all["v"].as_f64().ok_or_else(|| needs("v (0..1)"))?.clamp(0.0, 1.0) as f32),
        "shuffle" => Does::Shuffle(all["on"].as_bool().ok_or_else(|| needs("on (true or false)"))?),
        "repeat" => Does::Repeat(match all["mode"].as_str() {
            Some("off") => Repeat::Off,
            Some("all") => Repeat::All,
            Some("one") => Repeat::One,
            _ => return Err(needs("mode \"off\", \"all\" or \"one\"")),
        }),
        "playSongs" => Does::Songs(ids(all).ok_or_else(|| needs("ids"))?, if all.get("start").is_some() { place(all, "start").ok_or("start is a number")? } else { 0 }),
        "queueAdd" | "queueNext" => Does::Add(ids(all).ok_or_else(|| needs("ids"))?, name == "queueNext"),
        "queueRemove" => Does::Drop(Some(place(all, "index").ok_or_else(|| needs("index"))?)),
        "queueClear" => Does::Drop(None),
        "queueJump" => Does::Jump(place(all, "index").ok_or_else(|| needs("index"))?),
        "queueMove" => Does::Move(place(all, "from").ok_or_else(|| needs("from and to"))?, place(all, "to").ok_or_else(|| needs("from and to"))?),
        "rate" => Does::Rate(number(all, "stars").filter(|n| (0..=5).contains(n)).ok_or_else(|| needs("stars (0..5)"))? as u8),
        _ => return Err(format!("unknown command: {name}")),
    })
}

fn ms(seconds: f64) -> i64 {
    (seconds.max(0.0) * 1000.0).round() as i64
}

impl Server {
    fn ask(&self, what: Ask) -> Result<Said, String> {
        let (to, from) = sync_channel(1);
        let taken = Arc::new(AtomicU8::new(0));
        (self.tell)(Asked(what, to, taken.clone()));
        match from.recv_timeout(WAITS) {
            Ok(said) => Ok(said),
            // It has begun with it: that is waited for.
            Err(_) if taken.compare_exchange(0, 2, AcqRel, Acquire).is_err() => from.recv_timeout(Duration::from_secs(30)).map_err(|_| BUSY.into()),
            Err(_) => Err(BUSY.into()),
        }
    }

    fn serve(&mut self, mut to: &File) -> std::io::Result<()> {
        let mut from = BufReader::with_capacity(16 * 1024, to);
        loop {
            let mut line = vec![];
            if (&mut from).take(LINE).read_until(b'\n', &mut line)? == 0 {
                return Ok(());
            }
            let answer = if line.last() == Some(&b'\n') || (line.len() as u64) < LINE {
                let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&line).trim_ascii();
                if line.is_empty() {
                    continue;
                }
                self.answer(line)
            } else {
                while line.last() != Some(&b'\n') {
                    line.clear();
                    if (&mut from).take(LINE).read_until(b'\n', &mut line)? == 0 {
                        return Ok(());
                    }
                }
                r#"{"id":null,"ok":false,"error":"the line is too long"}"#.into()
            };
            to.write_all((answer + "\n").as_bytes())?;
        }
    }

    fn answer(&mut self, line: &[u8]) -> String {
        let asked: Result<Value, _> = serde_json::from_slice(line);
        let id = asked.as_ref().ok().and_then(|a| a.get("id")).cloned().unwrap_or_default();
        let said = match &asked {
            Err(_) => Err("not JSON".into()),
            Ok(all) if !all.is_object() => Err("a request is a JSON object".into()),
            Ok(all) => all["cmd"].as_str().ok_or("no cmd".to_string()).and_then(|name| self.does(name, all)),
        };
        let (ok, rest) = match said {
            Ok(rest) => (true, rest),
            Err(why) => (false, json!({ "error": why })),
        };
        // The words of a song have an "id" of their own, after this one: so it was agreed.
        let rest = rest.to_string();
        format!("{{\"id\":{id},\"ok\":{ok}{}{}", if rest.len() > 2 { "," } else { "" }, &rest[1..])
    }

    fn does(&mut self, name: &str, all: &Value) -> Result<Value, String> {
        match name {
            "hello" => match self.ask(Ask::Name)? {
                Said::Name(library) => Ok(json!({ "app": "Mixtape", "version": env!("CARGO_PKG_VERSION"), "api": 1, "library": library })),
                _ => Err(BUSY.into()),
            },
            "state" => {
                match self.ask(Ask::State) {
                    Ok(Said::State(now)) => self.note(now),
                    // It is busy with something long: then what was said last.
                    _ if self.seen.is_none() => return Err(BUSY.into()),
                    _ => {}
                }
                Ok(self.state())
            }
            "library" => {
                let songs = self.songs()?;
                let list = |(key, l): &(String, List)| json!({ "key": key, "name": l.name, "songs": l.songs.iter().map(|t| id(t)).collect::<Vec<_>>() });
                let song = |t: &Arc<Track>, cover: String| json!({ "id": id(t), "title": t.title, "artist": t.artist, "album": t.album, "albumArtist": t.album_artist, "durationMs": ms(t.seconds), "track": t.place % 1000, "disc": t.place / 1000, "year": t.more.as_ref().map_or(t.year(), |m| m.year), "cover": cover });
                let all: Vec<_> = songs.songs.iter().map(|t| song(t, self.cover_of(t))).collect();
                Ok(json!({ "v": self.versions[2], "songs": all, "playlists": songs.lists.iter().map(list).collect::<Vec<_>>() }))
            }
            "cover" => self.cover(all),
            "lyrics" => {
                let Said::Words(song) = self.ask(Ask::Words)? else { return Err(BUSY.into()) };
                let Some((song, kept, shift)) = song else { return Ok(json!({ "trackId": null, "id": null, "synced": false, "lines": [] })) };
                let sheet = if let Answer::Found(sheet) = lyrics::find(&song, &kept, false, false, &|| false) { sheet } else { Default::default() };
                let lines: Vec<_> = sheet.lines.iter().map(|l| json!({ "ms": if sheet.timed { (ms(l.at) + shift as i64).max(0) } else { 0 }, "text": l.text })).collect();
                Ok(json!({ "trackId": id(&song), "id": id(&song), "synced": sheet.timed && !lines.is_empty(), "lines": lines }))
            }
            _ => match self.ask(Ask::Do(command(name, all)?))? {
                Said::Done(done) => done.map(|_| json!({})),
                _ => Err(BUSY.into()),
            },
        }
    }

    /// Count up what is another than it was.
    fn note(&mut self, now: State) {
        if let Some(was) = &self.seen {
            let same = |a: &Track, b: &Track| a.path == b.path && a.title == b.title && a.artist == b.artist;
            let queue = was.queue.len() != now.queue.len() || was.queue.iter().zip(&now.queue).any(|(a, b)| !Arc::ptr_eq(a, b) && !same(a, b));
            let song = match (&was.song, &now.song) {
                (Some(a), Some(b)) => !same(a, b),
                (a, b) => a.is_some() != b.is_some(),
            };
            let changed = [queue, was.songs != now.songs, song || was.words != now.words];
            let small = was.playing != now.playing || was.shuffle != now.shuffle || was.repeat != now.repeat || was.stars != now.stars || (was.volume - now.volume).abs() >= 0.0005;
            self.versions[0] += (small || changed.contains(&true)) as u64;
            self.versions[1..].iter_mut().zip(changed).for_each(|(v, c)| *v += c as u64);
            self.all &= !changed[1];
            if changed[1] {
                self.covers.clear(); // they may be gone with their songs
            }
        }
        self.seen = Some(now);
    }

    fn state(&mut self) -> Value {
        let now = self.seen.clone().unwrap_or_default();
        let song = now.song.as_ref().map(|t| json!({ "id": id(t), "title": t.title, "artist": t.artist, "album": t.album, "durationMs": ms(now.seconds), "rating": now.stars.min(5), "cover": self.cover_of(t) }));
        let queue: Vec<_> = now.queue.iter().take(QUEUE).map(|t| json!({ "id": id(t), "title": t.title, "artist": t.artist, "durationMs": ms(t.seconds), "cover": self.cover_of(t) })).collect();
        let repeat = match now.repeat {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        };
        let [v, queues, songs, words] = self.versions;
        json!({ "v": v, "playing": now.playing && song.is_some(), "track": song, "positionMs": ms(now.at.min(now.seconds)), "volume": (now.volume as f64 * 1000.0).round() / 1000.0, "shuffle": now.shuffle, "repeat": repeat, "queue": queue, "queueV": queues, "libraryV": songs, "lyricsV": words })
    }

    fn songs(&mut self) -> Result<Songs, String> {
        let Said::Songs(songs) = self.ask(Ask::Songs)? else { return Err(BUSY.into()) };
        if let Some(seen) = self.seen.as_mut().filter(|s| s.songs != songs.which) {
            seen.songs = songs.which;
            self.versions[0] += 1;
            self.versions[2] += 1;
        }
        self.covers.clear();
        songs.songs.iter().for_each(|t| drop(self.cover_of(t)));
        // What plays and waits may be from elsewhere, and its covers were named already.
        let seen: Vec<_> = self.seen.iter().flat_map(|s| s.song.iter().chain(s.queue.iter().take(QUEUE))).cloned().collect();
        seen.iter().for_each(|t| drop(self.cover_of(t)));
        self.all = true;
        Ok(songs)
    }

    /// The word for a song's cover: the same for all of an album.
    fn cover_of(&mut self, song: &Arc<Track>) -> String {
        let of = if song.album.is_empty() { song.path.to_string_lossy().into() } else { key_of_album(&song.album, &song.album_artist) };
        let word: String = "c".chars().chain(Sha256::digest(of).iter().take(8).flat_map(|b| format!("{b:02x}").into_bytes()).map(char::from)).collect();
        self.covers.entry(word.clone()).or_insert_with(|| song.clone());
        word
    }

    fn cover(&mut self, all: &Value) -> Result<Value, String> {
        let key = all["key"].as_str().ok_or("cover needs key")?;
        // It may know this one from another time.
        if !self.covers.contains_key(key) && !self.all {
            self.songs()?;
        }
        let song = self.covers.get(key).ok_or("unknown cover")?;
        let size = [64, 128].into_iter().find(|s| number(all, "size").unwrap_or(256) <= *s as i64).unwrap_or(256u32);
        let picture = cover::large(song, size).or_else(|| cover::on_ipod(song)).ok_or("no cover")?;
        let k = size as f32 / picture.width().max(picture.height()) as f32;
        let [w, h] = [picture.width(), picture.height()].map(|n| ((n as f32 * k).round() as u32).clamp(1, size));
        let small = image::imageops::resize(&picture, w, h, image::imageops::FilterType::Triangle);
        let mut pixels = vec![0; (size * size * 4) as usize];
        let (left, top) = ((size - w) / 2, (size - h) / 2);
        for (x, y, p) in small.enumerate_pixels() {
            let [r, g, b, a] = p.0;
            let at = (((y + top) * size + x + left) * 4) as usize;
            let k = |v: u8| ((v as u32 * a as u32 + 127) / 255) as u8;
            pixels[at..at + 4].copy_from_slice(&[k(b), k(g), k(r), a]);
        }
        Ok(json!({ "w": size, "h": size, "bgra": base64(&pixels) }))
    }
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let n = three.iter().chain([&0; 2]).take(3).fold(0, |n, b| n << 8 | *b as usize);
        (0..4).for_each(|i| out.push(if i <= three.len() { LETTERS[n >> (18 - i * 6) & 63] as char } else { '=' }));
    }
    out
}

#[cfg(windows)]
mod pipe {
    use std::fs::File;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Security::{ACL, ACL_REVISION, AddAccessAllowedAce, GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::Storage::FileSystem::{FILE_ALL_ACCESS, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{HSTRING, Owned, Result};

    /// Only for whoever is signed in, but for all programs of theirs: OrbitOverlay runs as an administrator.
    pub fn open(name: &str) -> Option<File> {
        make(name).ok()
    }

    fn make(name: &str) -> Result<File> {
        // SAFETY: what Windows fills in is as large as it is told and aligned; all of it lives until the pipe is made, which
        // copies what it needs. The pipe is ours, and then the file's.
        unsafe {
            let mut token = Owned::new(HANDLE::default());
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut *token)?;
            let (mut user, mut n) = ([0u64; 32], 0);
            GetTokenInformation(*token, TokenUser, Some(user.as_mut_ptr().cast()), size_of_val(&user) as u32, &mut n)?;
            let me = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let mut list = [0u64; 32];
            let acl = list.as_mut_ptr().cast::<ACL>();
            InitializeAcl(acl, size_of_val(&list) as u32, ACL_REVISION)?;
            AddAccessAllowedAce(acl, ACL_REVISION, FILE_ALL_ACCESS.0, me)?;
            let mut all = SECURITY_DESCRIPTOR::default();
            let who = PSECURITY_DESCRIPTOR((&raw mut all).cast());
            InitializeSecurityDescriptor(who, 1)?;
            SetSecurityDescriptorDacl(who, true, Some(acl), false)?;
            let with = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: who.0, bInheritHandle: false.into() };
            let how = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
            let handle = CreateNamedPipeW(&HSTRING::from(format!(r"\\.\pipe\{name}")), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, how, 1, 1 << 16, 1 << 16, 0, Some(&with));
            if handle.is_invalid() {
                return Err(windows::core::Error::from_thread());
            }
            Ok(File::from_raw_handle(handle.0))
        }
    }

    fn handle(file: &File) -> HANDLE {
        HANDLE(file.as_raw_handle())
    }

    /// Waits until somebody comes. False if the pipe is broken.
    pub fn connect(file: &File) -> bool {
        // SAFETY: the handle is open for as long as the file is.
        match unsafe { ConnectNamedPipe(handle(file), None) } {
            Ok(()) => true,
            Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        }
    }

    pub fn disconnect(file: &File) {
        // SAFETY: as above.
        let _ = unsafe { DisconnectNamedPipe(handle(file)) };
    }
}

#[cfg(not(windows))]
mod pipe {
    use std::fs::File;

    pub fn open(_: &str) -> Option<File> {
        None
    }

    pub fn connect(_: &File) -> bool {
        false
    }

    pub fn disconnect(_: &File) {}
}

#[cfg(all(test, windows))]
mod tests;
