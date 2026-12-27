use super::*;
use std::fs::OpenOptions;
use std::sync::Mutex;

fn song(n: u64, album: &str) -> Arc<Track> {
    let mut t = Track::named(&format!("Song {n}"), "Somebody", album);
    if n > 100 {
        (t.art, t.more) = ((n, 0), Some(Default::default()));
    }
    Arc::new(t)
}

/// A window that knows a few songs and writes down what it is to do.
fn window(pipe: &str, now: Arc<Mutex<State>>) -> Arc<Mutex<Vec<Does>>> {
    let done: Arc<Mutex<Vec<Does>>> = Arc::default();
    let (does, slow) = (done.clone(), Mutex::new(0));
    begin(pipe.into(), move |asked| {
        // Once it is too busy to look.
        if now.lock().unwrap().seconds < 0.0 && matches!(asked.0, Ask::State) {
            *slow.lock().unwrap() += 1;
            return;
        }
        let (ask, back) = asked.take().unwrap();
        let state = now.lock().unwrap().clone();
        let said = match ask {
            Ask::Name => Said::Name(Some("Local Music".into())),
            Ask::State => Said::State(state),
            Ask::Songs => Said::Songs(Songs { which: state.songs, songs: vec![song(1, "A"), song(2, "A"), song(300, "B")], lists: vec![("7".into(), List { pid: 7, name: "Mix".into(), songs: vec![song(2, "A")], ..List::default() })] }),
            Ask::Words => Said::Words(None),
            Ask::Do(Does::Rate(5)) => Said::Done(Err("not this one".into())),
            Ask::Do(what) => {
                does.lock().unwrap().push(what);
                Said::Done(Ok(()))
            }
        };
        back.send(said).unwrap();
    });
    done
}

struct Watch(BufReader<File>);

impl Watch {
    fn new(pipe: &str) -> Watch {
        let path = format!(r"\\.\pipe\{pipe}");
        let file = (0..200).find_map(|_| OpenOptions::new().read(true).write(true).open(&path).inspect_err(|_| std::thread::sleep(Duration::from_millis(20))).ok());
        Watch(BufReader::new(file.expect("nobody there")))
    }

    fn line(&mut self, text: &[u8]) -> Value {
        self.0.get_mut().write_all(text).unwrap();
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn ask(&mut self, what: Value) -> Value {
        self.line(format!("{what}\n").as_bytes())
    }
}

#[test]
fn a_watch_asks_and_is_answered() {
    let pipe = format!("Mixtape.Test.{}", std::process::id());
    let now = Arc::new(Mutex::new(State { song: Some(song(1, "A")), playing: true, at: 61.2344, seconds: 100.0, volume: 0.8, songs: 3, queue: vec![song(2, "A"), song(300, "B")], ..State::default() }));
    let done = window(&pipe, now.clone());
    let mut watch = Watch::new(&pipe);
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(watch.line(b"\xef\xbb\xbf{\"id\": 7, \"cmd\": \"hello\"}\r\n"), json!({ "id": 7, "ok": true, "app": "Mixtape", "version": version, "api": 1, "library": "Local Music" }));

    let first = watch.ask(json!({ "id": "a", "cmd": "state" }));
    let a = first["track"]["cover"].clone();
    assert_eq!(first["track"], json!({ "id": "file:Somebody/A/Song 1.flac", "title": "Song 1", "artist": "Somebody", "album": "A", "durationMs": 100_000, "rating": 0, "cover": a }));
    assert_eq!((&first["id"], &first["positionMs"], &first["volume"], &first["repeat"], &first["playing"]), (&json!("a"), &json!(61_234), &json!(0.8), &json!("off"), &json!(true)));
    assert_eq!((&first["queue"][0]["cover"], &first["queue"][1]["id"]), (&a, &json!("300")));
    // Only what has changed is counted.
    let versions = |s: &Value| ["v", "queueV", "libraryV", "lyricsV"].map(|n| s[n].as_u64().unwrap());
    let mut last = versions(&first);
    let change = |watch: &mut Watch, last: &mut [u64; 4], what: &dyn Fn(&mut State)| {
        what(&mut now.lock().unwrap());
        let new = versions(&watch.ask(json!({ "cmd": "state" })));
        let up = [0, 1, 2, 3].map(|i| new[i] - last[i]);
        *last = new;
        up
    };
    assert_eq!(change(&mut watch, &mut last, &|s| s.at = 62.0), [0; 4]);
    assert_eq!(change(&mut watch, &mut last, &|s| s.playing = false), [1, 0, 0, 0]);
    assert_eq!(change(&mut watch, &mut last, &|s| s.stars = 3), [1, 0, 0, 0]);
    assert_eq!(change(&mut watch, &mut last, &|s| drop(s.queue.pop())), [1, 1, 0, 0]);
    assert_eq!(change(&mut watch, &mut last, &|s| s.words.1 = 200), [1, 0, 0, 1]);
    assert_eq!(change(&mut watch, &mut last, &|s| s.song = Some(song(2, "A"))), [1, 0, 0, 1]);
    now.lock().unwrap().songs = 4;
    let all = watch.ask(json!({ "id": 1, "cmd": "library" }));
    assert_eq!(all["v"].as_u64(), Some(last[2] + 1));
    assert_eq!((all["songs"].as_array().unwrap().len(), &all["songs"][0]["cover"], &all["playlists"]), (3, &a, &json!([{ "key": "7", "name": "Mix", "songs": ["file:Somebody/A/Song 2.flac"] }])));
    assert_eq!(change(&mut watch, &mut last, &|_| ()), [1, 0, 1, 0]);

    let says = |watch: &mut Watch, what: Value| {
        let said = watch.ask(what);
        (said["ok"].as_bool().unwrap(), said["error"].as_str().unwrap_or_default().to_string())
    };
    let good = |s: (bool, String)| assert_eq!(s, (true, String::new()));
    let bad = |s: (bool, String), why: &str| assert_eq!(s, (false, why.into()));
    good(says(&mut watch, json!({ "cmd": "pause" })));
    good(says(&mut watch, json!({ "cmd": "seek", "ms": 1500 })));
    good(says(&mut watch, json!({ "cmd": "volume", "v": 7 })));
    good(says(&mut watch, json!({ "cmd": "playSongs", "ids": ["300", 300], "start": 1 })));
    good(says(&mut watch, json!({ "cmd": "queueMove", "from": 0, "to": 2 })));
    good(says(&mut watch, json!({ "cmd": "queueRemove", "index": -1 })));
    assert_eq!(*done.lock().unwrap(), [Does::Play(Some(false)), Does::Seek(1.5), Does::Volume(1.0), Does::Songs(vec!["300".into(), "300".into()], 1), Does::Move(0, 2), Does::Drop(Some(usize::MAX))]);
    bad(says(&mut watch, json!({ "cmd": "rate", "stars": 5 })), "not this one");
    bad(says(&mut watch, json!({ "cmd": "rate", "stars": 6 })), "rate needs stars (0..5)");
    bad(says(&mut watch, json!({ "cmd": "queueAdd", "ids": [] })), "queueAdd needs ids");
    bad(says(&mut watch, json!({ "cmd": "explode" })), "unknown command: explode");
    bad(says(&mut watch, json!({ "cmd": 3 })), "no cmd");
    bad(says(&mut watch, json!({ "cmd": "cover", "key": "c0" })), "unknown cover");
    bad(says(&mut watch, json!({ "cmd": "cover", "key": a })), "no cover");
    assert_eq!(watch.line(b"what?\n"), json!({ "id": null, "ok": false, "error": "not JSON" }));
    assert_eq!(watch.line(b"[1]\n"), json!({ "id": null, "ok": false, "error": "a request is a JSON object" }));
    assert_eq!(watch.ask(json!({ "id": 5, "cmd": "lyrics" })), json!({ "id": null, "ok": true, "trackId": null, "synced": false, "lines": [] }));

    // A busy window: what was said last. And the next one that comes is served as well.
    let before = watch.ask(json!({ "cmd": "state" }));
    now.lock().unwrap().seconds = -1.0;
    assert_eq!(watch.ask(json!({ "cmd": "state" })), before);
    drop(watch);
    assert_eq!(Watch::new(&pipe).ask(json!({ "id": 1, "cmd": "next" })), json!({ "id": 1, "ok": true }));
}

#[test]
fn bytes_as_letters() {
    let all = [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")];
    all.iter().for_each(|(a, b)| assert_eq!(base64(a.as_bytes()), *b));
}
