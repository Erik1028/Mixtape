//! Shows on Discord what is playing: the song, the artist, how far it is, and the cover. It talks to the Discord that
//! runs on this computer, through its pipe; the thread that does it waits for it, nobody else does.
#![allow(unsafe_code)]

use crate::library::Track;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// Discord takes so many changes in such a time.
const MOST: usize = 5;
const WINDOW: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 20 });
/// So often it is looked for while it doesn't run, and whether it still does.
const AGAIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });
/// Who skips through songs doesn't want to show each.
const SETTLES: Duration = Duration::from_millis(120);
/// If the song is somewhere else than it would have come to by itself, it was moved.
const MOVED: i64 = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Off,
    /// Discord doesn't run, or doesn't answer.
    Looking,
    Connected,
    /// It doesn't know the application's number.
    Refused,
}

/// What it is to show.
#[derive(Clone, Debug)]
struct Card {
    song: Arc<Track>,
    playing: bool,
    /// When it began and when it will end, in milliseconds since 1970; or both 0.
    time: (i64, i64),
}

impl Card {
    fn shows_the_same(&self, other: &Card) -> bool {
        let names = |t: &Track| (t.title.clone(), t.artist.clone(), t.album.clone());
        self.playing == other.playing && (self.time.0 - other.time.0).abs() < MOVED && (self.time.1 - other.time.1).abs() < MOVED && (Arc::ptr_eq(&self.song, &other.song) || names(&self.song) == names(&other.song))
    }

    fn json(&self, cover: Option<&str>) -> Value {
        let mut all = json!({ "type": 2, "details": fit(&self.song.title).unwrap_or_else(|| "Unknown song".into()) });
        if let Some(artist) = fit(&self.song.artist) {
            all["state"] = artist.into();
        }
        if self.playing && self.time.1 > self.time.0 {
            all["timestamps"] = json!({ "start": self.time.0, "end": self.time.1 });
        }
        if let Some(cover) = cover {
            all["assets"] = json!({ "large_image": cover });
            if let Some(album) = fit(&self.song.album) {
                all["assets"]["large_text"] = album.into();
            }
        }
        all
    }
}

/// It takes from 2 to 128 letters.
fn fit(s: &str) -> Option<String> {
    let s = s.trim();
    match s.encode_utf16().count() {
        0 => None,
        1 => Some(format!("{s} ")),
        2..=128 => Some(s.into()),
        _ => {
            let mut left = 127;
            Some(s.chars().take_while(|c| { left -= c.len_utf16() as i32; left >= 0 }).chain(['…']).collect())
        }
    }
}

#[derive(Default)]
struct Work {
    card: Option<Card>,
    /// Where the song was when this was said last.
    at: f64,
    /// It is another one than before, or there is more to say of it.
    changes: u64,
    over: bool,
}

type Shared = Arc<(Mutex<Work>, Condvar)>;

fn lock(shared: &Shared) -> MutexGuard<'_, Work> {
    shared.0.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Discord {
    shared: Shared,
}

impl Discord {
    /// `id` is the number of the application on Discord whose name is shown. `covers`: also the cover, looked for on the internet.
    pub fn new(id: &str, covers: bool, pipe: String, tell: impl Fn(State) + Send + 'static) -> Discord {
        let shared: Shared = Arc::default();
        let (id, mine) = (id.to_string(), shared.clone());
        std::thread::spawn(move || work(&mine, &id, covers, &pipe, tell));
        Discord { shared }
    }

    /// What plays now, and where it is, in seconds. This may be said as often as one likes.
    pub fn show(&self, now: Option<(&Arc<Track>, f64, f64, bool)>) {
        let card = now.map(|(song, at, long, playing)| {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            let start = now - (at.clamp(0.0, long.max(0.0)) * 1000.0) as i64;
            let time = if playing && long > 0.0 && long < 12.0 * 3600.0 { (start, start + (long * 1000.0) as i64) } else { (0, 0) };
            Card { song: song.clone(), playing, time }
        });
        let mut work = lock(&self.shared);
        let at = now.map_or(0.0, |n| n.1);
        let stands = std::mem::replace(&mut work.at, at) == at;
        let same = match (&work.card, &card) {
            // While it doesn't go on, for whatever reason, there is nothing to tell.
            (Some(a), Some(b)) if stands && a.playing && b.playing && Arc::ptr_eq(&a.song, &b.song) => true,
            (Some(a), Some(b)) => a.shows_the_same(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            work.card = card;
            work.changes += 1;
            self.shared.1.notify_all();
        }
    }
}

impl Drop for Discord {
    fn drop(&mut self) {
        // The pipe is closed then, and with that the card is gone.
        lock(&self.shared).over = true;
        self.shared.1.notify_all();
    }
}

fn work(shared: &Shared, id: &str, covers: bool, pipe: &str, tell: impl Fn(State)) {
    let mut line: Option<Line> = None;
    let mut sent: VecDeque<Instant> = VecDeque::new();
    let (mut done, mut tried, mut looked) = (0, None::<Instant>, String::new());
    let mut said = State::Off;
    let mut say = |s: State| {
        if s != said {
            said = s;
            tell(s);
        }
    };
    loop {
        let mut wait = AGAIN;
        // It may have been closed; and its answers are taken, that they don't pile up.
        if line.as_mut().is_some_and(|l| l.drain().is_none()) {
            (line, done) = (None, 0);
        }
        if line.is_none() {
            let rest = tried.map_or(Duration::ZERO, |t| AGAIN.saturating_sub(t.elapsed()));
            if rest.is_zero() {
                tried = Some(Instant::now());
                let (opened, state) = Line::open(pipe, id);
                line = opened;
                say(state);
            } else {
                wait = rest;
            }
        }
        while sent.front().is_some_and(|t| t.elapsed() >= WINDOW) {
            sent.pop_front();
        }
        let (card, changes) = {
            let work = lock(shared);
            (work.card.clone(), work.changes)
        };
        if let Some(open) = &mut line && changes != done {
            // Nothing was shown yet, and nothing is to be.
            if card.is_none() && done == 0 {
                done = changes;
            } else if sent.len() < MOST {
                let cover = card.as_ref().filter(|_| covers).map(|c| crate::art::address(&c.song, false));
                if let (Some(None), Some(card)) = (&cover, &card) {
                    // It takes a while to find it: the card doesn't wait for that.
                    let name = format!("{}\n{}\n{}", card.song.album_artist, card.song.album, card.song.title);
                    if name != looked {
                        looked = name;
                        let (shared, song) = (shared.clone(), card.song.clone());
                        std::thread::spawn(move || {
                            if let Some(Some(_)) = crate::art::address(&song, true) {
                                let mut work = lock(&shared);
                                if work.card.as_ref().is_some_and(|c| Arc::ptr_eq(&c.song, &song)) {
                                    work.changes += 1;
                                    shared.1.notify_all();
                                }
                            }
                        });
                    }
                }
                let mut args = json!({ "pid": std::process::id() });
                if let Some(card) = &card {
                    args["activity"] = card.json(cover.flatten().flatten().as_deref());
                }
                let all = json!({ "cmd": "SET_ACTIVITY", "nonce": format!("{}-{changes}", std::process::id()), "args": args });
                match open.write(1, &all) {
                    Some(()) => {
                        sent.push_back(Instant::now());
                        done = changes;
                    }
                    // It has just gone: once more at once, then every now and then.
                    None => {
                        (line, tried, done) = (None, None, 0);
                        wait = Duration::from_secs(1);
                        say(State::Looking);
                    }
                }
            }
        }
        if sent.len() >= MOST {
            wait = wait.min(WINDOW.saturating_sub(sent[0].elapsed()));
        }
        let work = lock(shared);
        if work.over {
            return;
        }
        // While nothing new can be sent, news don't wake it.
        let blocked = line.is_none() || sent.len() >= MOST;
        let since = work.changes;
        let (work, _) = shared.1.wait_timeout_while(work, wait, |w| !w.over && (blocked || w.changes == since && w.changes == done || line.is_none())).unwrap_or_else(|e| e.into_inner());
        if work.over {
            return;
        }
        drop(work);
        std::thread::sleep(SETTLES);
    }
}

/// The pipe to Discord. What goes through it: a number for what it is, how long it is, and JSON.
struct Line(End);

#[cfg(windows)]
type End = std::fs::File;
#[cfg(not(windows))]
type End = std::os::unix::net::UnixStream;

#[cfg(windows)]
fn end(pipe: &str, i: u32) -> Option<End> {
    std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\{pipe}-{i}")).ok()
}

/// It is in a folder of whoever sits here; a Discord that came as a Flatpak or a Snap has it one deeper.
#[cfg(not(windows))]
fn end(pipe: &str, i: u32) -> Option<End> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let deeper = ["", "app/com.discordapp.Discord", "app/dev.vencord.Vesktop", "snap.discord"];
    deeper.iter().find_map(|d| End::connect(folder.join(d).join(format!("{pipe}-{i}"))).ok())
}

impl Line {
    fn open(pipe: &str, id: &str) -> (Option<Line>, State) {
        let mut state = State::Looking;
        for i in 0..10 {
            let Some(file) = end(pipe, i) else { continue };
            let mut line = Line(file);
            let answer = line.write(0, &json!({ "v": 1, "client_id": id })).and_then(|_| line.answer(Duration::from_secs(4)));
            match answer {
                Some((1, _)) => return (Some(line), State::Connected),
                Some((2, _)) => state = State::Refused,
                _ => {}
            }
        }
        (None, state)
    }

    fn write(&mut self, what: u32, json: &Value) -> Option<()> {
        let text = json.to_string();
        let mut all = [what.to_le_bytes(), (text.len() as u32).to_le_bytes()].concat();
        all.extend_from_slice(text.as_bytes());
        std::io::Write::write_all(&mut self.0, &all).ok()
    }

    /// How much there is to read. None if nobody is at the other end any more.
    #[cfg(not(windows))]
    fn there(&self) -> Option<usize> {
        let (line, mut n, mut one) = (std::os::fd::AsRawFd::as_raw_fd(&self.0), 0, 0u8);
        // SAFETY: the line is open; one call writes a number, the other one byte at most, and both outlive the calls.
        let (counted, came) = unsafe { (libc::ioctl(line, libc::FIONREAD, &mut n), libc::recv(line, (&raw mut one).cast(), 1, libc::MSG_PEEK | libc::MSG_DONTWAIT)) };
        // "Nothing yet" is no end.
        let waits = came < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock;
        (counted == 0 && (came > 0 || waits)).then_some(n as usize)
    }

    /// How much there is to read. None if nobody is at the other end any more.
    #[cfg(windows)]
    fn there(&self) -> Option<usize> {
        use std::os::windows::io::AsRawHandle;
        let mut n = 0u32;
        // SAFETY: the handle is open as long as the file is, and `n` lives longer than the call.
        unsafe { windows::Win32::System::Pipes::PeekNamedPipe(windows::Win32::Foundation::HANDLE(self.0.as_raw_handle()), None, 0, None, Some(&raw mut n), None) }.ok()?;
        Some(n as usize)
    }

    /// Reading waits for as long as it takes: so only what is there is read.
    fn read(&mut self, n: usize, until: Instant) -> Option<Vec<u8>> {
        while self.there()? < n {
            if Instant::now() > until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut all = vec![0; n];
        std::io::Read::read_exact(&mut self.0, &mut all).ok()?;
        Some(all)
    }

    fn answer(&mut self, within: Duration) -> Option<(u32, Value)> {
        let until = Instant::now() + within;
        let head = self.read(8, until)?;
        let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let long = Some(number(4) as usize).filter(|n| *n < 1 << 16)?;
        let text = if long > 0 { self.read(long, until)? } else { vec![] };
        Some((number(0), serde_json::from_slice(&text).unwrap_or_default()))
    }

    /// Take all answers. None if it is closed, or says that it closes.
    fn drain(&mut self) -> Option<()> {
        while self.there()? >= 8 {
            match self.answer(Duration::from_secs(1))? {
                (2, _) => return None,
                // It asks whether anybody is there.
                (3, said) => self.write(4, &said)?,
                _ => {}
            }
        }
        Some(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::windows::io::FromRawHandle;
    use std::sync::mpsc::{Receiver, channel};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::*;
    use windows::core::HSTRING;

    /// Something that answers as Discord does, once somebody comes.
    fn pretend(pipe: &str) -> File {
        // SAFETY: the name lives as long as the call; the handle is owned by the file.
        unsafe {
            let handle = CreateNamedPipeW(&HSTRING::from(format!(r"\\.\pipe\{pipe}-0")), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 1 << 16, 1 << 16, 0, None);
            assert!(!handle.is_invalid());
            File::from_raw_handle(handle.0)
        }
    }

    fn frame(from: &mut File) -> Option<(u32, Value)> {
        let mut head = [0; 8];
        from.read_exact(&mut head).ok()?;
        let mut text = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
        from.read_exact(&mut text).ok()?;
        Some((u32::from_le_bytes(head[..4].try_into().unwrap()), serde_json::from_slice(&text).unwrap()))
    }

    fn say(to: &mut File, what: u32, text: &str) {
        let mut all = [what.to_le_bytes(), (text.len() as u32).to_le_bytes()].concat();
        all.extend_from_slice(text.as_bytes());
        to.write_all(&all).unwrap();
    }

    /// All that it is told, on a thread of its own.
    fn listen(mut pipe: File, hello: (u32, &'static str)) -> Receiver<(u32, Value)> {
        use std::os::windows::io::AsRawHandle;
        let (tell, told) = channel();
        std::thread::spawn(move || {
            // SAFETY: the handle is open as long as the file.
            let _ = unsafe { ConnectNamedPipe(windows::Win32::Foundation::HANDLE(pipe.as_raw_handle()), None) };
            while let Some(f) = frame(&mut pipe) {
                match f.0 {
                    0 => say(&mut pipe, hello.0, hello.1),
                    _ => say(&mut pipe, 1, "{\"evt\":null}"),
                }
                if tell.send(f).is_err() {
                    return;
                }
            }
        });
        told
    }

    fn next(from: &Receiver<(u32, Value)>) -> Value {
        from.recv_timeout(Duration::from_secs(20)).expect("something is said").1
    }

    #[test]
    fn what_fits() {
        assert_eq!([fit("  "), fit("U"), fit(" Ők ")], [None, Some("U ".into()), Some("Ők".into())]);
        let long = fit(&"é".repeat(300)).unwrap();
        assert_eq!((long.chars().count(), long.ends_with('…')), (128, true));
        assert!(fit(&"😀".repeat(100)).unwrap().encode_utf16().count() <= 128);
    }

    #[test]
    fn it_is_told_what_plays() {
        let name = format!("mixtape-test-{}", std::process::id());
        let told = listen(pretend(&name), (1, "{\"evt\":\"READY\"}"));
        let (tell, states) = channel();
        let discord = Discord::new("123", false, name.clone(), move |s| tell.send(s).unwrap_or(()));
        assert_eq!(next(&told), json!({ "v": 1, "client_id": "123" }));
        assert_eq!(states.recv_timeout(Duration::from_secs(5)), Ok(State::Connected));
        let song = Arc::new(Track::named("Őszi séta", "Árvíz", "Kék"));
        discord.show(None);
        discord.show(Some((&song, 10.0, 200.0, true)));
        let first = next(&told);
        let activity = &first["args"]["activity"];
        assert_eq!((&activity["details"], &activity["state"], &activity["type"]), (&json!("Őszi séta"), &json!("Árvíz"), &json!(2)));
        let (start, end) = (activity["timestamps"]["start"].as_i64().unwrap(), activity["timestamps"]["end"].as_i64().unwrap());
        assert_eq!(end - start, 200_000);
        // As it goes on by itself there is nothing to say.
        (0..5).for_each(|i| discord.show(Some((&song, 10.0 + i as f64 * 0.1, 200.0, true))));
        assert!(told.recv_timeout(Duration::from_millis(500)).is_err());
        discord.show(Some((&song, 100.0, 200.0, true)));
        let moved = next(&told)["args"]["activity"]["timestamps"]["start"].as_i64().unwrap();
        assert!((start - moved - 90_000).abs() < 1500, "{start} {moved}");
        discord.show(Some((&song, 100.0, 200.0, false)));
        assert!(next(&told)["args"]["activity"]["timestamps"].is_null());
        discord.show(None);
        assert!(next(&told)["args"]["activity"].is_null());
        // Not more than it takes: what comes too soon waits, and only the last of it is said.
        discord.show(Some((&song, 0.0, 200.0, true)));
        next(&told);
        for i in 0..5 {
            discord.show(Some((&Arc::new(Track::named(&format!("song {i}"), "a", "b")), 0.0, 100.0, true)));
            std::thread::sleep(Duration::from_millis(150));
        }
        assert!(told.try_recv().is_err());
        assert_eq!(next(&told)["args"]["activity"]["details"], "song 4");
        // Without it, there is nobody at the other end.
        drop(discord);
        assert_eq!(told.recv_timeout(Duration::from_secs(5)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
    }

    #[test]
    fn a_song_that_stands_still() {
        let name = format!("mixtape-still-{}", std::process::id());
        let told = listen(pretend(&name), (1, "{}"));
        let discord = Discord::new("1", false, name, |_| ());
        next(&told);
        let song = Arc::new(Track::named("One", "A", "B"));
        for _ in 0..13 {
            discord.show(Some((&song, 10.0, 200.0, true)));
            std::thread::sleep(Duration::from_millis(200));
        }
        let start = |v: Value| v["args"]["activity"]["timestamps"]["start"].as_i64().unwrap();
        let first = start(next(&told));
        assert!(told.try_recv().is_err());
        // As soon as it goes on, the times are put right.
        discord.show(Some((&song, 10.1, 200.0, true)));
        assert!((2000..4000).contains(&(start(next(&told)) - first)));
    }

    #[test]
    fn discord_starts_again() {
        let name = format!("mixtape-again-{}", std::process::id());
        let told = listen(pretend(&name), (1, "{}"));
        let (tell, states) = channel();
        let discord = Discord::new("1", false, name.clone(), move |s| tell.send(s).unwrap_or(()));
        let song = Arc::new(Track::named("One", "A", "B"));
        discord.show(Some((&song, 0.0, 200.0, true)));
        assert_eq!((next(&told)["v"].clone(), next(&told)["args"]["activity"]["details"].clone()), (json!(1), json!("One")));
        // It goes with the next thing that it is told.
        drop(told);
        discord.show(Some((&song, 0.0, 200.0, false)));
        assert_eq!(states.recv_timeout(Duration::from_secs(5)), Ok(State::Connected));
        assert_eq!(states.recv_timeout(Duration::from_secs(5)), Ok(State::Looking));
        // All is said again to the new one, though nothing has changed.
        let told = listen(pretend(&name), (1, "{}"));
        assert_eq!((next(&told)["v"].clone(), next(&told)["args"]["activity"]["details"].clone()), (json!(1), json!("One")));
        assert_eq!(states.recv_timeout(Duration::from_secs(5)), Ok(State::Connected));
    }

    #[test]
    fn it_does_not_know_the_number() {
        let name = format!("mixtape-no-{}", std::process::id());
        let told = listen(pretend(&name), (2, "{\"code\":4000,\"message\":\"Invalid Client ID\"}"));
        let (tell, states) = channel();
        let discord = Discord::new("1", false, name, move |s| tell.send(s).unwrap_or(()));
        next(&told);
        assert_eq!(states.recv_timeout(Duration::from_secs(5)), Ok(State::Refused));
        // And nobody at all.
        drop(discord);
        let (tell, states) = channel();
        let nobody = Discord::new("1", false, "mixtape-nobody".into(), move |s| tell.send(s).unwrap_or(()));
        assert_eq!(states.recv_timeout(Duration::from_secs(5)), Ok(State::Looking));
        nobody.show(None);
    }
}
