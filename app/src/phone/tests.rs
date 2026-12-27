use super::*;
use std::sync::mpsc::{Receiver, channel};

struct Try {
    server: Server,
    door: Arc<Door>,
    link: Link,
    told: Receiver<Told>,
    folder: PathBuf,
}

/// A server with three songs, two of them with the same cover beside them, and a playlist.
fn try_one(name: &str) -> Try {
    let folder = std::env::temp_dir().join(format!("mixtape-phone-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("b")).unwrap();
    let song = |path: &str, bytes: usize| {
        let path = folder.join(path);
        std::fs::write(&path, (0..bytes).map(|i| i as u8).collect::<Vec<_>>()).unwrap();
        path
    };
    let songs = crate::library::read_these(&[song("Egy.mp3", 1000), song("Kettő.flac", 300_000), song("b/Három.ogg", 10)], &[]);
    image::RgbImage::from_pixel(900, 450, image::Rgb([200, 30, 30])).save(folder.join("cover.png")).unwrap();
    let list = List { pid: 1, name: "Út".into(), songs: vec![songs[2].clone(), songs[0].clone()], lost: 0, fixed: false };
    let (door, link) = (Arc::new(Door::default()), Link::new());
    let (tell, told) = channel();
    let tell = Mutex::new(tell);
    let server = Server::new(SocketAddr::from(([127, 0, 0, 1], 0)), link.clone(), door.clone(), folder.join("phone.json"), move |t| drop(lock(&tell).send(t)));
    server.set_songs(Ok((songs, vec![list])));
    Try { server, door, link, told, folder }
}

impl Drop for Try {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

type Said = (u16, String, Vec<u8>);

fn read(stream: &mut TcpStream, has_body: bool) -> Option<Said> {
    let (mut all, mut one) = (vec![], [0]);
    while !all.ends_with(b"\r\n\r\n") {
        if stream.read(&mut one).ok()? == 0 {
            return None;
        }
        all.push(one[0]);
    }
    let head = String::from_utf8(all).unwrap();
    let long = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map_or(0, |n| n.parse().unwrap());
    let mut body = vec![0; if has_body { long } else { 0 }];
    stream.read_exact(&mut body).ok()?;
    Some((head[9..12].parse().unwrap(), head, body))
}

impl Try {
    fn stream(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.server.port())).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        stream
    }

    fn raw(&self, text: &str) -> Said {
        let mut stream = self.stream();
        stream.write_all(text.as_bytes()).unwrap();
        read(&mut stream, !text.starts_with("HEAD")).unwrap()
    }

    fn get(&self, path: &str, more: &str) -> Said {
        self.raw(&format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:1\r\nAuthorization: Bearer {}\r\n{more}\r\n", self.link.key))
    }

    fn pair(&self, code: &str) -> (u16, String) {
        let body = json!({ "code": code, "device": "iPhone" }).to_string();
        let (n, _, body) = self.raw(&format!("POST /api/pair HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
        (n, String::from_utf8(body).unwrap())
    }

    fn library(&self) -> serde_json::Value {
        let (n, head, body) = self.get("/api/library", "");
        assert_eq!(n, 200, "{head}");
        serde_json::from_slice(&body).unwrap()
    }
}

#[test]
fn it_says_what_songs_there_are() {
    let t = try_one("library");
    let (n, _, body) = t.raw("GET /api/hello HTTP/1.1\r\nHost: localhost:8780\r\n\r\n");
    let hello: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((n, &hello["app"], &hello["api"]), (200, &json!("Mixtape"), &json!(1)));
    let all = t.library();
    let songs = all["songs"].as_array().unwrap();
    let names: Vec<_> = songs.iter().map(|s| (s["title"].as_str().unwrap(), s["ext"].as_str().unwrap(), s["size"].as_u64().unwrap())).collect();
    assert_eq!(names, [("Egy", "mp3", 1000), ("Kettő", "flac", 300_000), ("Három", "ogg", 10)]);
    let of = |i: usize, what: &str| songs[i][what].as_str().unwrap().to_string();
    assert_eq!((of(0, "id").len(), of(0, "art").len(), of(0, "art") == of(1, "art"), of(2, "art")), (16, 16, true, String::new()));
    assert_eq!(all["playlists"], json!([{ "id": "pc:0", "name": "Út", "songs": [of(2, "id"), of(0, "id")] }]));
    // The same packed; and nothing, if it is known.
    let (_, head, packed) = t.get("/api/library", "Accept-Encoding: br, gzip\r\n");
    let mut text = String::new();
    flate2::read::GzDecoder::new(&packed[..]).read_to_string(&mut text).unwrap();
    assert!(head.contains("Content-Encoding: gzip\r\n") && serde_json::from_str::<serde_json::Value>(&text).unwrap() == all);
    let tag = format!("If-None-Match: \"{}\"\r\n", all["sig"]);
    assert_eq!(t.get("/api/library", &tag).0, 304);
    t.server.set_songs(Ok((vec![], vec![])));
    let (n, _, body) = t.get("/api/library", &tag);
    assert!(n == 200 && String::from_utf8(body).unwrap().ends_with("\"songs\":[],\"playlists\":[]}"));
    t.server.set_songs(Err("no library"));
    let (n, _, body) = t.get("/api/library", "");
    assert_eq!((n, &body[..]), (503, &b"{\"error\":\"no library\"}"[..]));
}

#[test]
fn a_file_that_is_away_is_asked_again() {
    let t = try_one("away");
    let kept = || std::fs::read_to_string(t.folder.join("phone.json")).unwrap();
    t.library();
    assert!(["Egy.mp3", "Kett", "rom.ogg"].iter().all(|n| kept().contains(n)));
    // Its drive is gone when a new Mixtape looks for the first time.
    std::fs::remove_file(t.folder.join("phone.json")).unwrap();
    let (here, away) = (t.folder.join("Egy.mp3"), t.folder.join("Egy.away"));
    std::fs::rename(&here, &away).unwrap();
    let songs = t.server.0.shelf.now().unwrap();
    let new = Shelf::new(t.folder.join("phone.json"));
    let ready = |shelf: &Shelf, looks: Option<&AtomicBool>| {
        shelf.make(looks);
        String::from_utf8(shelf.ready(Duration::ZERO).unwrap().reply().unwrap().json.clone()).unwrap()
    };
    new.set(Ok(songs.all()));
    assert_eq!(new.ready(Duration::from_millis(30)).err(), Some("scanning"));
    assert!(ready(&new, None).contains("Egy") && !kept().contains("Egy.mp3") && kept().contains("rom.ogg"));
    std::fs::rename(&away, &here).unwrap();
    let (before, looks) = (new.now().unwrap(), AtomicBool::new(true));
    ready(&new, None);
    assert!(Arc::ptr_eq(&before, &new.now().unwrap()) && !kept().contains("Egy.mp3"));
    assert!(ready(&new, Some(&looks)).contains("Egy") && kept().contains("Egy.mp3") && !looks.load(Relaxed));
    assert!(!Arc::ptr_eq(&before, &new.now().unwrap()));
}

#[test]
fn songs_and_covers_come_whole_or_in_part() {
    let t = try_one("songs");
    let all = t.library();
    let id = |i: usize| all["songs"][i]["id"].as_str().unwrap().to_string();
    let file = std::fs::read(t.folder.join("Kettő.flac")).unwrap();
    let song = format!("/api/song/{}", id(1));
    let (n, head, body) = t.get(&song, "");
    assert!(n == 200 && body == file && head.contains("Content-Type: audio/flac\r\n") && head.contains("X-Mixtape-File: Kett%C5%91.flac\r\n") && head.contains(" GMT\r\n"), "{head}");
    let (n, head, body) = t.get(&song, "Range: bytes=299990-\r\n");
    assert!(n == 206 && body == file[299_990..] && head.contains("Content-Range: bytes 299990-299999/300000\r\n"), "{head}");
    assert_eq!(t.get(&song, "Range: bytes=5-9\r\n").2, file[5..10]);
    assert_eq!(t.get(&song, "Range: bytes=300000-\r\n").0, 416);
    let (n, head, body) = t.get(&format!("/api/cover/{}?size=200", id(0)), "");
    let picture = image::load_from_memory(&body).unwrap();
    assert!(n == 200 && (picture.width(), picture.height()) == (300, 150) && head.contains("image/jpeg"), "{head}");
    // Never bigger than it is; and this one has none.
    assert_eq!(image::load_from_memory(&t.get(&format!("/api/cover/{}?size=5000", id(0)), "").2).unwrap().width(), 900);
    assert_eq!((t.get(&format!("/api/cover/{}", id(2)), "").0, t.get("/api/song/0123456789abcdef", "").0, t.get("/api/song/../../x", "").0), (404, 404, 404));
    std::fs::remove_file(t.folder.join("Egy.mp3")).unwrap();
    assert_eq!(t.get(&format!("/api/song/{}", id(0)), "").0, 404);
    // Several on one connection, and what only the head is wanted of.
    let mut stream = t.stream();
    for (method, path) in [("GET", &song[..]), ("HEAD", &song[..]), ("GET", "/api/nothing"), ("DELETE", "/api/library"), ("GET", "/")] {
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: 10.0.0.1\r\nauthorization: bearer {}\r\n\r\n", t.link.key).unwrap();
        let (n, head, body) = read(&mut stream, method != "HEAD").unwrap();
        assert_eq!(n, match (method, path) { ("DELETE", _) => 405, (_, "/api/nothing") => 404, _ => 200 }, "{head}");
        assert!(path != "/" || !String::from_utf8(body).unwrap().contains(&t.link.key));
    }
    // It ends where it was: the connection is gone.
    drop(t.server.0.clone());
}

#[test]
fn only_who_has_the_key_comes_in() {
    let t = try_one("key");
    let ask = |more: &str| t.raw(&format!("GET /api/library HTTP/1.1\r\nHost: 192.168.1.5:8780\r\n{more}\r\n")).0;
    assert_eq!((ask(""), ask("Authorization: Basic eDp4\r\n"), ask("Authorization: Bearer x\r\n"), ask(&format!("Authorization: Bearer {}\r\n", t.link.key))), (401, 401, 401, 200));
    // A page that has given this computer a name of its own.
    for (host, good) in [("evil.example", false), ("127.0.0.1.evil.example", false), ("1.2.3.256", false), ("[::1]:80", true), ("localhost", true), (&door::name(), true), (&format!("{}.local:8780", door::name().to_lowercase()), true), ("1.2.3.4:x", false)] {
        assert_eq!(t.raw(&format!("GET /api/hello HTTP/1.1\r\nHost: {host}\r\n\r\n")).0, if good { 200 } else { 421 }, "{host}");
    }
    for wrong in ["GET /api/hello\r\n\r\n", "GET x HTTP/1.1\r\n\r\n", "GET / HTTP/1.1\r\nno colon\r\n\r\n", "POST /api/pair HTTP/1.1\r\nContent-Length: +5\r\n\r\n"] {
        assert_eq!(t.raw(wrong).0, 400, "{wrong}");
    }
    assert_eq!(t.raw("POST /api/pair HTTP/1.1\r\nContent-Length: 99999\r\n\r\n").0, 413);
    assert_eq!(t.raw("POST /api/pair HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").0, 411);
    assert_eq!(t.raw(&format!("GET /{} HTTP/1.1\r\n\r\n", "x".repeat(9000))).0, 431);
    // Whoever guesses is told to wait; who has the key isn't, even from there.
    for _ in 0..STRIKES {
        ask("Authorization: Bearer x\r\n");
    }
    assert_eq!((ask("Authorization: Bearer x\r\n"), ask(&format!("Authorization: Bearer {}\r\n", t.link.key))), (429, 200));
}

#[test]
fn a_code_is_good_for_one_phone() {
    let t = try_one("pair");
    let code = t.link.code.clone();
    let wrong = if code == "111111" { "222222" } else { "111111" };
    assert_eq!(t.pair(&code), (403, "{\"error\":\"closed\"}".into()));
    t.door.show(true);
    assert_eq!(t.raw("POST /api/pair HTTP/1.1\r\nHost: localhost\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\n{}").0, 415);
    assert_eq!(t.pair(wrong), (403, "{\"error\":\"code\"}".into()));
    let (n, said) = t.pair(&format!("{} {}", &code[..3], &code[3..]));
    assert!(n == 200 && serde_json::from_str::<serde_json::Value>(&said).unwrap()["key"] == t.link.key[..]);
    // There is another one now, and it doesn't count before it was seen.
    let new = t.server.link();
    assert!(new.key == t.link.key && new.code != code && new.is_whole() && matches!((t.told.recv(), t.told.recv()), (Ok(Told::Trouble(None)), Ok(Told::Code))));
    assert_eq!(t.pair(&new.code).1, "{\"error\":\"closed\"}");
    t.door.show(false);
    assert_eq!(t.pair(&new.code).1, "{\"error\":\"closed\"}");
    t.door.show(true);
    t.door.show(false);
    // For a while it counts, although it isn't seen any more. Too many guesses, and it is another one.
    let wrong = if new.code == "111111" { "222222" } else { "111111" };
    for _ in 0..GUESSES {
        assert_eq!(t.pair(wrong).1, "{\"error\":\"code\"}");
    }
    assert!(t.pair(&new.code).1 == "{\"error\":\"closed\"}" && t.server.link().code != new.code);
    // Another link, and the old one is worth nothing.
    t.server.set_link(Link::new());
    assert_eq!(t.get("/api/library", "").0, 401);
}

#[test]
fn nobody_takes_all_the_room() {
    let t = try_one("room");
    // They have asked for something each, and wait.
    let mut all: Vec<_> = (0..EACH).map(|_| t.stream()).collect();
    for stream in &mut all {
        stream.write_all(b"GET /api/hello HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!(read(stream, true).unwrap().0, 200);
    }
    // However much else the computer has to do.
    let until = |what: &dyn Fn(&[Arc<Conn>]) -> bool| {
        let began = Instant::now();
        while !what(&lock(&t.server.0.open).all) {
            assert!(began.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    until(&|all| all.len() == EACH && all.iter().all(|c| c.waits.load(Relaxed) > 0));
    // One more: that which has waited longest goes.
    assert_eq!(t.raw("GET /api/hello HTTP/1.1\r\n\r\n").0, 200);
    assert!(read(&mut all[0], true).is_none());
    until(&|all| all.len() == EACH - 1);
    // Those that say nothing don't make room.
    let _silent: Vec<_> = (0..EACH).map(|_| t.stream()).collect();
    until(&|all| all.len() == EACH && all.iter().all(|c| c.requests.load(Relaxed) == 0));
    let mut more = t.stream();
    let _ = more.write_all(b"GET /api/hello HTTP/1.1\r\n\r\n");
    assert!(read(&mut more, true).is_none());
    // It ends at once, and so do they.
    let (port, began) = (t.server.port(), Instant::now());
    drop(t);
    std::thread::sleep(Duration::from_millis(200));
    assert!(began.elapsed() < Duration::from_secs(2) && TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(500)).is_err());
}

#[test]
fn small_things() {
    assert_eq!(http::date(1_798_380_309), "Sun, 27 Dec 2026 14:05:09 GMT");
    let link = Link::new();
    assert!(link.is_whole() && link != Link::new() && format!("{link:?}") == "Link(…)");
    assert_eq!(link.text(Ipv4Addr::new(192, 168, 1, 5)), format!("http://192.168.1.5:8780/#k={}", link.key));
    assert_eq!([&b"{\"code\":\"12 34 56\"}"[..], b"{\"code\":42}", b"{\"code\":[]}", b"x"].map(code_of), [Some("123456".into()), Some("000042".into()), None, None]);
    for (range, long, span) in [("bytes=0-", 10, Span::Part(0, 10)), ("bytes=-3", 10, Span::Part(7, 10)), ("bytes=-30", 10, Span::Part(0, 10)), ("bytes=-0", 10, Span::Bad), ("bytes=3-99", 10, Span::Part(3, 10)), ("bytes=5-3", 10, Span::All), ("bytes=0-1,4-5", 10, Span::All), ("lines=1-", 10, Span::All), ("bytes=x-", 10, Span::All), ("bytes=10-", 10, Span::Bad), ("bytes=0-", 0, Span::Bad)] {
        assert_eq!(Span::read(Some(range), long), span, "{range}");
    }
    if let Some(at) = address() {
        assert!(!at.is_loopback() && !at.is_link_local());
    }
}
