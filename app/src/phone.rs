//! Mixtape for iPhone copies songs from this computer over the home's Wi-Fi: this answers it. The words of the two are in
//! the phone's `docs/phone-api.md`. Nothing that a phone sends changes anything here.
//!
//! It is a small HTTP/1.1 server with a thread for each connection. A phone shows the key that was in the QR code, or gets
//! it for the six digits; whoever guesses is soon not listened to any more. A song is named by a number that only this
//! gives out, so that nothing a request says ever becomes part of a path.

mod door;
mod http;
mod shelf;

pub use door::{Door, Link, address};

use crate::library::Track;
use crate::ipod::List;
use crate::words::t;
use door::{code_of, same};
use http::{Request, Span, head};
use serde_json::json;
use shelf::{Covers, Shelf};
use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const PORT: u16 = 8780;
/// What the phone's app calls its way to the scanner: it speaks English only.
pub const SCAN: &str = "Settings ▸ Your PC ▸ Scan code";

/// A request's first lines, and what may come after them.
const HEAD: usize = 8 * 1024;
const BODY: usize = 4 * 1024;
/// No next request for so long: the connection ends. A request has to be there so soon after its first letter.
const IDLE: Duration = Duration::from_secs(15);
const READS: Duration = Duration::from_secs(10);
const WRITES: Duration = Duration::from_secs(30);
/// Whoever hasn't shown the key is let go after this.
const STRANGER: Duration = Duration::from_secs(30);
const REQUESTS: u32 = 200;
/// Connections in all, and from one address; and songs that are being sent.
const MOST: usize = 64;
const EACH: usize = 16;
const SONGS: usize = 12;
const SONGS_EACH: usize = 4;
/// A song has to get on by so much in such a time.
const FLOOR: u64 = 512 * 1024;
const FLOOR_TIME: Duration = Duration::from_secs(30);
/// So many wrong keys or codes from one address in such a time, and it has to wait for the rest of it.
const STRIKES: u32 = 30;
const STRIKE_TIME: Duration = Duration::from_secs(600);
/// So many wrong codes from all together, and there is another code.
const GUESSES: u32 = 20;

/// What the window is told.
pub enum Told {
    /// Why it can't listen, or None if it does.
    Trouble(Option<String>),
    /// The code is another one now.
    Code,
}

type Tell = dyn Fn(Told) + Send + Sync;

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

struct Conn {
    stream: TcpStream,
    ip: IpAddr,
    opened: Instant,
    /// It has shown the key: it may stay.
    trusted: AtomicBool,
    requests: AtomicU32,
    /// Since when it waits for a next request, in milliseconds since `opened`; 0 if it doesn't.
    waits: AtomicU64,
}

impl Conn {
    /// So long something may take, for one that may have to go soon.
    fn within(&self, most: Duration) -> std::io::Result<Duration> {
        let left = if self.trusted.load(Relaxed) { most } else { most.min(STRANGER.saturating_sub(self.opened.elapsed())) };
        if left.is_zero() { Err(ErrorKind::TimedOut.into()) } else { Ok(left.max(Duration::from_millis(1))) }
    }

    fn read(&self, into: &mut [u8], most: Duration) -> std::io::Result<usize> {
        self.stream.set_read_timeout(Some(self.within(most)?))?;
        (&self.stream).read(into)
    }

    fn write(&self, mut bytes: &[u8]) -> std::io::Result<()> {
        while !bytes.is_empty() {
            self.stream.set_write_timeout(Some(self.within(WRITES)?))?;
            match (&self.stream).write(&bytes[..bytes.len().min(64 * 1024)])? {
                0 => return Err(ErrorKind::WriteZero.into()),
                n => bytes = &bytes[n..],
            }
        }
        Ok(())
    }

    fn cut(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// What is open now.
#[derive(Default)]
struct Open {
    all: Vec<Arc<Conn>>,
    songs: Vec<IpAddr>,
}

/// What the phone's side is about to say.
struct Answer {
    status: u16,
    kind: &'static str,
    body: Vec<u8>,
    more: Vec<(&'static str, String)>,
}

impl Answer {
    fn json(status: u16, what: &serde_json::Value) -> Answer {
        Answer { status, kind: "application/json; charset=utf-8", body: what.to_string().into_bytes(), more: vec![] }
    }

    fn no(status: u16, why: &str) -> Answer {
        Answer::json(status, &json!({ "error": why }))
    }

    fn with(mut self, name: &'static str, what: impl Into<String>) -> Answer {
        self.more.push((name, what.into()));
        self
    }
}

struct Inner {
    at: SocketAddr,
    /// Where it really is: with port 0 Windows chooses one.
    bound: Mutex<Option<SocketAddr>>,
    ends: AtomicBool,
    bell: (Mutex<()>, Condvar),
    link: Mutex<Link>,
    /// Wrong codes so far for the one there is.
    guesses: Mutex<u32>,
    door: Arc<Door>,
    open: Mutex<Open>,
    strikes: Mutex<HashMap<IpAddr, (Instant, u32)>>,
    shelf: Shelf,
    covers: Covers,
    /// It will soon look which covers there are.
    looks: AtomicBool,
    tell: Box<Tell>,
}

/// The answer with all songs is waited for so long, then the phone is told that it takes longer.
const READY: Duration = Duration::from_secs(5);

/// Answers until it is dropped.
pub struct Server(Arc<Inner>);

impl Server {
    /// `kept`: a file for what the songs' tags say besides what the library knows.
    pub fn new(at: SocketAddr, link: Link, door: Arc<Door>, kept: PathBuf, tell: impl Fn(Told) + Send + Sync + 'static) -> Server {
        let inner = Arc::new(Inner { at, bound: Mutex::default(), ends: AtomicBool::new(false), bell: Default::default(), link: Mutex::new(link), guesses: Mutex::new(0), door, open: Mutex::default(), strikes: Mutex::default(), shelf: Shelf::new(kept), covers: Covers::default(), looks: AtomicBool::new(false), tell: Box::new(tell) });
        let mine = inner.clone();
        std::thread::spawn(move || mine.listen());
        Server(inner)
    }

    /// Another key and code: only they count from now on.
    pub fn set_link(&self, link: Link) {
        let mut now = lock(&self.0.link);
        *now = link;
        *lock(&self.0.guesses) = 0;
    }

    /// What counts now: a code that was used is another one.
    pub fn link(&self) -> Link {
        lock(&self.0.link).clone()
    }

    /// The songs and playlists of this computer, or why there are none.
    pub fn set_songs(&self, songs: Result<(Vec<Arc<Track>>, Vec<List>), &'static str>) {
        self.0.shelf.set(songs);
        self.make_ready(Duration::from_millis(300), |_| {});
    }

    /// There may be other covers from the internet now. Many can come one after the other.
    pub fn look_for_covers(&self) {
        if !self.0.looks.swap(true, Relaxed) {
            self.make_ready(Duration::from_secs(2), |inner| {
                inner.looks.store(false, Relaxed);
                inner.shelf.again();
            });
        }
    }

    /// The answer is made before the phone asks for it.
    fn make_ready(&self, after: Duration, first: impl FnOnce(&Inner) + Send + 'static) {
        let inner = self.0.clone();
        std::thread::spawn(move || {
            std::thread::sleep(after);
            if inner.ends() {
                return;
            }
            first(&inner);
            if let Ok(books) = inner.shelf.now() {
                books.make_reply(&inner.shelf);
            }
        });
    }

    #[cfg(test)]
    fn port(&self) -> u16 {
        loop {
            if let Some(at) = *lock(&self.0.bound) {
                return at.port();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.0.ends.store(true, Relaxed);
        drop(lock(&self.0.bell.0));
        self.0.bell.1.notify_all();
        lock(&self.0.open).all.iter().for_each(|c| c.cut());
        // It waits for a connection: here is one.
        if let Some(at) = *lock(&self.0.bound) {
            let _ = TcpStream::connect_timeout(&SocketAddr::new(Ipv4Addr::LOCALHOST.into(), at.port()), Duration::from_millis(300));
        }
    }
}

impl Inner {
    fn ends(&self) -> bool {
        self.ends.load(Relaxed)
    }

    fn rest(&self, time: Duration) {
        let held = lock(&self.bell.0);
        if !self.ends() {
            let _ = self.bell.1.wait_timeout(held, time);
        }
    }

    fn listen(self: Arc<Self>) {
        while !self.ends() {
            let listener = match TcpListener::bind(self.at) {
                Ok(listener) => listener,
                Err(e) => {
                    (self.tell)(Told::Trouble(Some(e.to_string())));
                    self.rest(Duration::from_secs(5));
                    continue;
                }
            };
            *lock(&self.bound) = listener.local_addr().ok();
            (self.tell)(Told::Trouble(None));
            while !self.ends() {
                match listener.accept() {
                    Ok((stream, from)) if !self.ends() => self.clone().let_in(stream, from.ip()),
                    Ok(_) => {}
                    // One that was gone before it was let in is no reason to stop.
                    Err(e) if [ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted, ErrorKind::Interrupted].contains(&e.kind()) => {}
                    Err(_) => {
                        self.rest(Duration::from_secs(1));
                        break;
                    }
                }
            }
            *lock(&self.bound) = None;
        }
    }

    /// An address that has too many gives up one of its own that waits; if there are too many in all, the oldest that
    /// never showed the key goes. Else the new one can't come in.
    fn let_in(self: Arc<Self>, stream: TcpStream, ip: IpAddr) {
        let conn = Arc::new(Conn { stream, ip: ip.to_canonical(), opened: Instant::now(), trusted: AtomicBool::new(false), requests: AtomicU32::new(0), waits: AtomicU64::new(0) });
        {
            let mut open = lock(&self.open);
            if open.all.iter().filter(|c| c.ip == conn.ip).count() >= EACH {
                let idle = |c: &Conn| Some(c.waits.load(Relaxed)).filter(|w| *w > 0 && c.requests.load(Relaxed) > 0).map(|w| c.opened + Duration::from_millis(w));
                let longest = open.all.iter().enumerate().filter(|(_, c)| c.ip == conn.ip).filter_map(|(i, c)| idle(c).map(|w| (w, i))).min();
                let Some((_, i)) = longest else { return conn.cut() };
                open.all.swap_remove(i).cut();
            }
            if open.all.len() >= MOST {
                let oldest = open.all.iter().enumerate().filter(|(_, c)| !c.trusted.load(Relaxed)).min_by_key(|(_, c)| c.opened).map(|(i, _)| i);
                let Some(i) = oldest else { return conn.cut() };
                open.all.swap_remove(i).cut();
            }
            open.all.push(conn.clone());
        }
        let mine = conn.clone();
        let inner = self.clone();
        let begun = std::thread::Builder::new().name("phone".into()).stack_size(512 * 1024).spawn(move || {
            let _ = inner.serve(&mine);
            mine.cut();
            lock(&inner.open).all.retain(|c| !Arc::ptr_eq(c, &mine));
        });
        if begun.is_err() {
            conn.cut();
            lock(&self.open).all.retain(|c| !Arc::ptr_eq(c, &conn));
        }
    }

    fn serve(&self, conn: &Conn) -> std::io::Result<()> {
        conn.stream.set_nodelay(true)?;
        let mut have = vec![];
        while !self.ends() && let Some(request) = self.read(conn, &mut have)? {
            let n = conn.requests.fetch_add(1, Relaxed) + 1;
            let keep = request.keeps() && n < REQUESTS && !self.ends();
            if !self.answer(conn, &request, keep)? {
                break;
            }
        }
        Ok(())
    }

    /// The next request; None if there is none any more. One that is wrong is answered here. `have` is what came already.
    fn read(&self, conn: &Conn, have: &mut Vec<u8>) -> std::io::Result<Option<Request>> {
        let refuse = |status, why| {
            self.say(conn, None, Answer::no(status, why), false)?;
            // If it ended while something is still coming, the answer wouldn't get there.
            conn.stream.shutdown(Shutdown::Write)?;
            for _ in 0..16 {
                if conn.read(&mut [0; 4096], Duration::from_millis(200)).unwrap_or(0) == 0 {
                    break;
                }
            }
            Ok(None)
        };
        let mut piece = [0; 4096];
        let mut until = (!have.is_empty()).then(|| Instant::now() + READS);
        let left = |until: Option<Instant>| until.map_or(IDLE, |u| u.saturating_duration_since(Instant::now()));
        let end = loop {
            if let Some(end) = have.windows(4).position(|w| w == b"\r\n\r\n") {
                break end;
            }
            if have.len() >= HEAD {
                return refuse(431, "headers too large");
            }
            if until.is_none() {
                conn.waits.store(conn.opened.elapsed().as_millis().max(1) as u64, Relaxed);
            }
            let time = left(until);
            let read = if time.is_zero() { Ok(0) } else { conn.read(&mut piece[..(HEAD - have.len()).min(4096)], time) };
            conn.waits.store(0, Relaxed);
            match read? {
                0 => return Ok(None),
                n => have.extend_from_slice(&piece[..n]),
            }
            until.get_or_insert_with(|| Instant::now() + READS);
        };
        let request = Request::read(&have[..end]);
        have.drain(..end + 4);
        let Some(mut request) = request else { return refuse(400, "bad request") };
        if request.of("transfer-encoding").is_some() {
            return refuse(411, "length required");
        }
        let long = match request.of("content-length").map(|l| l.bytes().all(|b| b.is_ascii_digit()).then(|| l.parse::<usize>().ok()).flatten()) {
            None => 0,
            Some(Some(n)) => n,
            Some(None) => return refuse(400, "bad request"),
        };
        if long > BODY {
            return refuse(413, "too large");
        }
        if have.len() < long && request.of("expect").is_some_and(|e| e.eq_ignore_ascii_case("100-continue")) {
            conn.write(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        while have.len() < long {
            let time = left(until);
            match if time.is_zero() { 0 } else { conn.read(&mut piece, time)? } {
                0 => return Ok(None),
                n => have.extend_from_slice(&piece[..n]),
            }
        }
        request.body = have.drain(..long).collect();
        Ok(Some(request))
    }

    /// False if the connection ends with it.
    fn say(&self, conn: &Conn, request: Option<&Request>, mut answer: Answer, keep: bool) -> std::io::Result<bool> {
        let keep = keep && ![400, 411, 413, 431, 500].contains(&answer.status);
        if answer.kind.starts_with("application/json") && answer.body.len() > 1024 {
            answer = answer.with("Vary", "Accept-Encoding");
            if request.is_some_and(Request::takes_gzip) {
                answer.body = shelf::gzip(&answer.body);
                answer = answer.with("Content-Encoding", "gzip");
            }
        }
        let mut all = head(answer.status, answer.kind, answer.body.len() as u64, keep, &answer.more);
        if request.is_none_or(|r| r.method != "HEAD") {
            all.append(&mut answer.body);
        }
        conn.write(&all)?;
        Ok(keep)
    }

    fn answer(&self, conn: &Conn, r: &Request, keep: bool) -> std::io::Result<bool> {
        let gets = r.method == "GET" || r.method == "HEAD";
        let song = r.path.strip_prefix("/api/song/");
        let known = song.is_some() || r.path == "/api/library" || r.path.starts_with("/api/cover/");
        // A page on the internet may give this computer a name of its own, and read what it says.
        if !http::is_us(r.of("host")) {
            return self.say(conn, Some(r), Answer::no(421, "host"), keep);
        }
        let shown = r.of("authorization").and_then(|a| a.split_once(' ')).filter(|(how, _)| how.eq_ignore_ascii_case("bearer")).map(|(_, key)| key.trim());
        // The key first: whoever has it isn't slowed down, whatever else came from there.
        let trusted = shown.is_some_and(|key| same(key, &lock(&self.link).key));
        if trusted {
            conn.trusted.store(true, Relaxed);
        }
        let method = |takes: &str| Answer::no(405, "method").with("Allow", takes);
        let answer = match &r.path[..] {
            "/" | "/api/hello" if !gets => method("GET, HEAD"),
            "/" => Answer { status: 200, kind: "text/html; charset=utf-8", body: page().into(), more: vec![("Cache-Control", "no-store".into()), ("Referrer-Policy", "no-referrer".into()), ("X-Content-Type-Options", "nosniff".into())] },
            "/api/hello" => Answer::json(200, &json!({ "app": "Mixtape", "api": 1, "name": door::name(), "version": env!("CARGO_PKG_VERSION") })),
            "/api/pair" if r.method != "POST" => method("POST"),
            "/api/pair" => self.pair(conn, r, trusted),
            _ if !known => Answer::no(404, "not found"),
            _ if !gets => method("GET, HEAD"),
            _ if !trusted => match self.waits(conn.ip) {
                Some(no) => no,
                None => {
                    // One without a key has made a mistake; one with a wrong one may be guessing.
                    if shown.is_some() {
                        self.strike(conn.ip);
                    }
                    Answer::no(401, "key").with("WWW-Authenticate", "Bearer")
                }
            },
            _ => match (if r.path == "/api/library" { self.shelf.ready(READY) } else { self.shelf.now() }, song) {
                (Err(why), _) => Answer::no(503, why).with("Retry-After", "2"),
                (Ok(books), None) if r.path == "/api/library" => {
                    let Some(reply) = books.reply() else { return Ok(false) };
                    let tag = format!("\"{}\"", reply.sig);
                    if r.of("if-none-match").is_some_and(|known| known.split(',').any(|k| ["*", &tag, tag.trim_matches('"')].contains(&k.trim().trim_start_matches("W/")))) {
                        let all = format!("HTTP/1.1 304 Not Modified\r\nServer: Mixtape\r\nETag: {tag}\r\nConnection: {}\r\n\r\n", if keep { "keep-alive" } else { "close" });
                        conn.write(all.as_bytes())?;
                        return Ok(keep);
                    }
                    let (body, more) = if r.takes_gzip() { (&reply.gzip, vec![("Content-Encoding", "gzip".to_string())]) } else { (&reply.json, vec![]) };
                    let more = [vec![("ETag", tag), ("Cache-Control", "no-cache".into()), ("Vary", "Accept-Encoding".into())], more].concat();
                    conn.write(&head(200, "application/json; charset=utf-8", body.len() as u64, keep, &more))?;
                    if r.method == "GET" {
                        conn.write(body)?;
                    }
                    return Ok(keep);
                }
                (Ok(books), Some(id)) => match books.song(id) {
                    Some(song) => return self.send_song(conn, r, &song.path, keep),
                    None => Answer::no(404, "not found"),
                },
                (Ok(books), None) => {
                    let song = books.song(&r.path["/api/cover/".len()..]);
                    let size = r.query.split('&').find_map(|q| q.strip_prefix("size=")).and_then(|s| s.parse().ok()).unwrap_or(600);
                    match song.map(|s| self.covers.of(s, size, &self.shelf)) {
                        Some(Some(jpeg)) => Answer { status: 200, kind: "image/jpeg", body: jpeg.to_vec(), more: vec![("Cache-Control", "max-age=86400".into())] },
                        Some(None) => Answer::no(404, "no cover"),
                        None => Answer::no(404, "not found"),
                    }
                }
            },
        };
        self.say(conn, Some(r), answer, keep)
    }

    /// The key for the six digits.
    fn pair(&self, conn: &Conn, r: &Request, trusted: bool) -> Answer {
        // A page on the internet can send other things here without asking, but not this.
        if !r.of("content-type").is_some_and(|k| k.split(';').next().is_some_and(|k| k.trim().eq_ignore_ascii_case("application/json"))) {
            return Answer::no(415, "content type");
        }
        if !trusted && let Some(no) = self.waits(conn.ip) {
            return no;
        }
        let tried = code_of(&r.body);
        // All of it at once, or a guess could slip in beside a new code.
        let (key, new) = {
            let mut link = lock(&self.link);
            let mut guesses = lock(&self.guesses);
            if !self.door.is_open() {
                return Answer::no(403, "closed");
            }
            let right = tried.is_some_and(|c| same(&c, &link.code));
            *guesses += !right as u32;
            let new = right || *guesses >= GUESSES;
            if new {
                *guesses = 0;
                self.door.close();
                link.renew_code();
            }
            (right.then(|| link.key.clone()), new)
        };
        if new {
            (self.tell)(Told::Code);
        }
        match key {
            Some(key) => Answer::json(200, &json!({ "key": key, "name": door::name() })).with("Cache-Control", "no-store"),
            None => {
                self.strike(conn.ip);
                Answer::no(403, "code")
            }
        }
    }

    fn strike(&self, ip: IpAddr) {
        let mut strikes = lock(&self.strikes);
        if strikes.len() > 4096 {
            strikes.retain(|_, (since, _)| since.elapsed() < STRIKE_TIME);
        }
        let entry = strikes.entry(ip).or_insert((Instant::now(), 0));
        if entry.0.elapsed() >= STRIKE_TIME {
            *entry = (Instant::now(), 0);
        }
        entry.1 += 1;
    }

    fn waits(&self, ip: IpAddr) -> Option<Answer> {
        let left = lock(&self.strikes).get(&ip).filter(|(since, n)| *n >= STRIKES && since.elapsed() < STRIKE_TIME).map(|(since, _)| STRIKE_TIME.saturating_sub(since.elapsed()))?;
        Some(Answer::no(429, "slow down").with("Retry-After", (left.as_secs() + 1).to_string()))
    }

    fn send_song(&self, conn: &Conn, r: &Request, path: &Path, keep: bool) -> std::io::Result<bool> {
        let busy = |after: &str| Answer::no(503, "busy").with("Retry-After", after);
        let sends = r.method == "GET";
        if sends {
            let mut open = lock(&self.open);
            if open.songs.len() >= SONGS || open.songs.iter().filter(|ip| **ip == conn.ip).count() >= SONGS_EACH {
                drop(open);
                return self.say(conn, Some(r), busy("3"), keep);
            }
            open.songs.push(conn.ip);
        }
        let done = self.send_file(conn, r, path, keep);
        if sends {
            let mut open = lock(&self.open);
            if let Some(i) = open.songs.iter().position(|ip| *ip == conn.ip) {
                open.songs.swap_remove(i);
            }
        }
        match done? {
            Ok(keep) => Ok(keep),
            Err(e) if e.kind() == ErrorKind::NotFound => self.say(conn, Some(r), Answer::no(404, "not found"), keep),
            Err(_) => self.say(conn, Some(r), busy("5"), keep),
        }
    }

    /// The inner error is the file's: nothing was said yet.
    fn send_file(&self, conn: &Conn, r: &Request, path: &Path, keep: bool) -> std::io::Result<std::io::Result<bool>> {
        let opened = std::fs::File::open(path).and_then(|f| f.metadata().map(|m| (f, m)));
        let (mut file, meta) = match opened {
            Ok(opened) => opened,
            Err(e) => return Ok(Err(e)),
        };
        let long = meta.len();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
        let mut more = vec![("Accept-Ranges", "bytes".to_string()), ("X-Mixtape-File", http::escaped(&name)), ("Last-Modified", http::date(changed))];
        let (status, from, to) = match Span::read(r.of("range"), long) {
            Span::All => (200, 0, long),
            Span::Part(from, to) => {
                more.push(("Content-Range", format!("bytes {from}-{}/{long}", to - 1)));
                (206, from, to)
            }
            Span::Bad => {
                more.push(("Content-Range", format!("bytes */{long}")));
                return self.say(conn, Some(r), Answer { more, ..Answer::no(416, "range") }, keep).map(Ok);
            }
        };
        if from > 0 && let Err(e) = file.seek(SeekFrom::Start(from)) {
            return Ok(Err(e));
        }
        conn.write(&head(status, http::kind(path), to - from, keep, &more))?;
        if r.method == "HEAD" {
            return Ok(Ok(keep));
        }
        let mut piece = vec![0; 64 * 1024];
        // When how much was sent: what was sent since the first of them has to be enough.
        let mut marks = VecDeque::from([(Instant::now(), 0)]);
        let (mut sent, all) = (0, to - from);
        while sent < all {
            let n = file.read(&mut piece[..(all - sent).min(64 * 1024) as usize])?;
            if n == 0 {
                // It got shorter, and its length was promised.
                return Err(ErrorKind::UnexpectedEof.into());
            }
            let mut rest = &piece[..n];
            while !rest.is_empty() {
                while marks.len() > 1 && marks[0].1 + FLOOR <= sent {
                    marks.pop_front();
                }
                let left = (marks[0].0 + FLOOR_TIME).saturating_duration_since(Instant::now());
                if left.is_zero() || self.ends() {
                    return Err(ErrorKind::TimedOut.into());
                }
                conn.stream.set_write_timeout(Some(left.min(WRITES)))?;
                match (&conn.stream).write(rest)? {
                    0 => return Err(ErrorKind::WriteZero.into()),
                    n => {
                        rest = &rest[n..];
                        sent += n as u64;
                        marks.push_back((Instant::now(), sent));
                    }
                }
            }
        }
        Ok(Ok(keep))
    }
}

/// What a phone's camera shows when it opens the address in the QR code: where to go instead. The key isn't on it.
fn page() -> String {
    let say = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta name=\"referrer\" content=\"no-referrer\"><title>Mixtape</title><style>\
         body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#16181c;color:#f2f2f3;\
         font:17px/1.45 -apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;text-align:center}}\
         main{{padding:32px;max-width:420px}}h1{{font-size:30px;margin:0 0 14px}}p{{color:#b4b8bd;margin:0 0 10px}}b{{color:#f2f2f3}}\
         </style></head><body><main><h1>Mixtape</h1><p>{}</p><p><b>{}</b></p></main></body></html>",
        say(t("To copy songs from this PC, open Mixtape on your iPhone:")),
        say(SCAN)
    )
}

#[cfg(test)]
mod tests;
