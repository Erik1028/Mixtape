//! The player with an output that is a list: what would be heard, sample by sample. Nothing sounds.

use crate::feed::Feed;
use crate::output::{Output, Running};
use crate::{Event, Player, Song};
use std::f64::consts::TAU;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Lost = Box<dyn Fn(String) + Send>;

/// The pretend sound card. A rate of 0: there is none.
#[derive(Default)]
struct Card {
    rate: AtomicU32,
    looked: AtomicUsize,
    opened: AtomicUsize,
    closed: AtomicUsize,
    lost: Mutex<Option<Lost>>,
}

struct Fake(Arc<Card>);
struct Open(Arc<Card>);
impl Running for Open {}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.closed.fetch_add(1, SeqCst);
    }
}

impl Output for Fake {
    fn find(&mut self) -> Result<u32, String> {
        self.0.looked.fetch_add(1, SeqCst);
        match self.0.rate.load(SeqCst) {
            0 => Err("no device".into()),
            rate => Ok(rate),
        }
    }

    fn open(&mut self, _: Arc<Mutex<Feed>>, lost: Lost) -> Result<Box<dyn Running>, String> {
        self.find()?;
        *self.0.lost.lock().unwrap() = Some(lost);
        self.0.opened.fetch_add(1, SeqCst);
        Ok(Box::new(Open(self.0.clone())))
    }
}

struct Bench {
    player: Player,
    feed: Arc<Mutex<Feed>>,
    card: Arc<Card>,
    events: Arc<Mutex<Vec<Event>>>,
    folder: PathBuf,
    heard: Vec<f32>,
}

/// The tone all test songs are cut from, at a time in seconds.
fn tone(at: f64) -> f32 {
    ((at * 441.7 * TAU).sin() * 0.5) as f32
}

impl Bench {
    fn new(name: &str, rate: u32) -> Bench {
        let folder = std::env::temp_dir().join(format!("mixtape-player-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let card = Arc::new(Card::default());
        card.rate.store(rate, SeqCst);
        let events = Arc::new(Mutex::new(vec![]));
        let told = events.clone();
        let (player, feed) = Player::build(Fake(card.clone()), None, move |e| told.lock().unwrap().push(e));
        Bench { player, feed, card, events, folder, heard: vec![] }
    }

    /// A song: the tone from one second to another.
    fn song(&self, id: u64, rate: u32, from: f64, to: f64) -> Song {
        let path = self.folder.join(format!("{id}.wav"));
        let samples: Vec<f32> = ((from * rate as f64) as u64..(to * rate as f64) as u64).map(|i| tone(i as f64 / rate as f64)).collect();
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x12\0\0\0\x03\0\x02\0".to_vec();
        b.extend(rate.to_le_bytes());
        b.extend((rate * 8).to_le_bytes());
        b.extend([8, 0, 32, 0, 0, 0]);
        b.extend(b"data");
        b.extend((samples.len() as u32 * 8).to_le_bytes());
        samples.iter().for_each(|s| (0..2).for_each(|_| b.extend(s.to_le_bytes())));
        let size = b.len() as u32 - 8;
        b[4..8].copy_from_slice(&size.to_le_bytes());
        std::fs::write(&path, b).unwrap();
        Song { id, path }
    }

    fn broken(&self, id: u64) -> Song {
        let path = self.folder.join(format!("{id}.wav"));
        std::fs::write(&path, [7; 5000]).unwrap();
        Song { id, path }
    }

    fn until(&self, what: &str, done: impl Fn(&Bench) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(5), "{what}: never, after {:?}", self.events());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn events(&self) -> Vec<Event> {
        self.events.lock().unwrap().clone()
    }

    fn started(&self, id: u64) -> bool {
        self.events().contains(&Event::Started(id))
    }

    fn output_open(&self) -> bool {
        self.card.opened.load(SeqCst) > self.card.closed.load(SeqCst)
    }

    /// Start a song, tell what follows, and wait until it can be heard.
    fn play(&self, song: &Song, at: f64, next: Option<&Song>) {
        self.player.start(song.clone(), at, true);
        self.player.set_next(next.cloned());
        self.until("the output opens", |b| b.output_open() && b.feed.lock().unwrap().holds() + b.waiting() > 0);
        self.settle();
    }

    fn waiting(&self) -> usize {
        self.player.controls.waiting().unwrap_or(0)
    }

    /// Until the player has done all it was told.
    fn settle(&self) {
        std::thread::sleep(Duration::from_millis(60));
    }

    /// The sound card takes this many seconds, as fast as the player can deliver them.
    fn listen(&mut self, seconds: f64) {
        let rate = self.card.rate.load(SeqCst);
        let mut frames = (seconds * rate as f64).round() as usize;
        let mut patience = Instant::now();
        let mut dry = false; // nothing came for a while: silence, and no more waiting until there is something
        while frames > 0 {
            let n = frames.min(441);
            let mut feed = self.feed.lock().unwrap();
            let enough = feed.holds() + self.waiting() >= n;
            dry = !enough && (dry || patience.elapsed() >= Duration::from_millis(250));
            if !enough && !dry {
                drop(feed);
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let mut out = vec![0.0; n * 2];
            feed.fill(&mut out, 2, rate);
            self.heard.extend(out.iter().step_by(2));
            frames -= n;
            patience = Instant::now();
        }
    }

    /// The part heard from one second to another is the tone from `at` on: how far below it all else is, in dB.
    fn error_db(&self, from: f64, to: f64, at: f64) -> f64 {
        let rate = self.card.rate.load(SeqCst) as f64;
        let (mut wrong, mut right) = (0.0, 0.0);
        for (i, heard) in self.heard[(from * rate) as usize..(to * rate) as usize].iter().enumerate() {
            let want = tone(at + i as f64 / rate) as f64;
            wrong += (*heard as f64 - want).powi(2);
            right += want * want;
        }
        10.0 * (wrong / right).log10()
    }

    /// The biggest step from one sample to the next: a click is a big one.
    fn biggest_step(&self) -> f32 {
        self.heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The steepest the tone itself gets at 44.1 kHz, and a little.
const NO_CLICK: f32 = 0.5 * (441.7 * TAU / 44100.0) as f32 * 1.1;

#[test]
fn one_song_goes_into_the_next_without_a_gap() {
    for (name, rate) in [("gapless-48", 48000), ("gapless-44", 44100)] {
        let mut b = Bench::new(name, rate);
        let (one, two, three) = (b.song(1, 44100, 0.0, 1.3), b.song(2, 44100, 1.3, 1.9), b.song(3, 44100, 1.9, 4.0));
        b.play(&one, 0.0, Some(&two));
        b.listen(1.4);
        b.until("the second song", |b| b.started(2));
        b.player.set_next(Some(three));
        b.settle();
        b.listen(2.0);
        let db = b.error_db(0.05, 3.4, 0.05);
        assert!(db < -80.0, "at {rate}: {db:.1} dB");
        b.until("the third song", |b| b.started(3));
        assert_eq!(b.events(), [Event::Started(1), Event::Started(2), Event::Started(3)]);
        assert!((b.player.position().at - 1.5).abs() < 0.001 && b.player.position().id == Some(3), "{:?}", b.player.position());
    }
}

#[test]
fn another_rate_follows_without_a_gap_too() {
    let mut b = Bench::new("rates", 48000);
    let (one, two) = (b.song(1, 44100, 0.0, 1.0), b.song(2, 96000, 1.0, 3.0));
    b.play(&one, 0.0, Some(&two));
    b.listen(2.5);
    assert!(b.error_db(0.05, 0.99, 0.05) < -80.0 && b.error_db(1.01, 2.5, 1.01) < -80.0);
    assert!(b.error_db(0.99, 1.01, 0.99) < -25.0 && b.biggest_step() < NO_CLICK * 1.3, "{} {}", b.error_db(0.99, 1.01, 0.99), b.biggest_step());
}

#[test]
fn a_jump_lands_on_the_sample_and_does_not_click() {
    let mut b = Bench::new("seek", 48000);
    let (one, two) = (b.song(1, 44100, 0.0, 10.0), b.song(2, 44100, 10.0, 12.0));
    b.play(&one, 0.0, Some(&two));
    b.listen(0.5);
    b.player.seek(3.0);
    b.player.seek(8.5);
    // It says so at once, before it is there.
    assert!((8.5..8.7).contains(&b.player.position().at));
    b.settle();
    assert!((8.5..8.7).contains(&b.player.position().at));
    let from = b.heard.len() as f64 / 48000.0;
    b.listen(2.5);
    // 5 ms of the old place fade out first.
    let db = b.error_db(from + 0.05, from + 2.4, 8.5 + 0.045);
    let near = (-3..=3).map(|n| b.error_db(from + 0.05, from + 2.4, 8.545 + n as f64 / 48000.0)).fold(db, f64::min);
    assert!(near < -75.0, "{near:.1} dB");
    assert!(b.biggest_step() < NO_CLICK, "{}", b.biggest_step());
    b.until("the next song, after the jump", |b| b.started(2));
    assert_eq!(b.events(), [Event::Started(1), Event::Started(2)]);
}

/// A FLAC file, each block of which has the same sample all along.
fn flac(blocks: &[(u16, i16)]) -> Vec<u8> {
    let crc = |bytes: &[u8], bits: u32, by: u32| bytes.iter().fold(0u32, |c, b| (0..8).fold(c ^ (*b as u32) << (bits - 8), |c, _| (c << 1 ^ if c >> (bits - 1) & 1 == 1 { by } else { 0 }) & ((1 << bits) - 1)));
    let all: u64 = blocks.iter().map(|b| b.0 as u64).sum();
    let mut out = b"fLaC\x80\0\0\x22\x10\0\x10\0\0\0\0\0\0\0".to_vec();
    out.extend((44100u64 << 44 | 15 << 36 | all).to_be_bytes());
    out.extend([0; 16]);
    for (i, (length, sample)) in blocks.iter().enumerate() {
        let mut frame = vec![0xff, 0xf8, 0x79, 0x08, i as u8];
        frame.extend((length - 1).to_be_bytes());
        frame.push(crc(&frame, 8, 0x07) as u8);
        frame.push(0);
        frame.extend(sample.to_be_bytes());
        frame.extend((crc(&frame, 16, 0x8005) as u16).to_be_bytes());
        out.extend(frame);
    }
    out
}

#[test]
fn the_very_end_of_a_flac_is_no_fault() {
    let file = std::env::temp_dir().join(format!("mixtape-end-{}.flac", std::process::id()));
    let blocks: Vec<(u16, i16)> = (0..30).map(|i| (4096, 100 * i)).chain([(1000, 5000)]).collect();
    let all = 30 * 4096 + 1000;
    let bytes = flac(&blocks);
    let left = |at: f64| {
        let (mut source, mut out) = (crate::decode::Source::open(&file, at)?, vec![]);
        while source.read(&mut out)? {}
        Ok::<_, String>(out.len())
    };
    std::fs::write(&file, &bytes).unwrap();
    let seconds = all as f64 / 44100.0;
    let found: Vec<_> = [0.0, 1.0, seconds - 0.01, seconds, seconds + 1.0].map(left).into();
    // Cut in the middle: what is behind that isn't there.
    std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    let cut: Vec<_> = [1.0, 2.0, seconds].map(left).into();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(found, [Ok(all), Ok(all - 44100), Ok(441), Ok(0), Ok(0)]);
    assert!(cut[0].as_ref().is_ok_and(|n| *n > 4096 && *n < 30000) && cut[1..] == [Ok(0), Ok(0)], "{cut:?}");
}

#[test]
fn a_jump_to_the_very_end_does_not_lose_the_next_song() {
    for fade in [0.0, 3.0] {
        let mut b = Bench::new(&format!("seek-end-{fade}"), 48000);
        b.player.set_fade(fade);
        let (one, two) = (b.song(1, 48000, 0.0, 4.0), b.song(2, 48000, 4.0, 12.0));
        b.play(&one, 0.0, Some(&two));
        for at in [3.0, 3.5, 2.9, 3.8] {
            b.player.seek(at);
            b.settle();
            b.listen(0.02);
        }
        // The last jump may be done only now, if the computer has much else to do.
        for _ in 0..40 {
            if !b.started(2) {
                b.listen(0.1);
                b.settle();
            }
        }
        assert_eq!(b.events(), [Event::Started(1), Event::Started(2)]);
    }
}

#[test]
fn pause_keeps_the_place_and_gives_the_output_back() {
    let mut b = Bench::new("pause", 48000);
    let one = b.song(1, 48000, 0.0, 5.0);
    b.play(&one, 0.0, None);
    b.listen(1.0);
    b.player.set_playing(false);
    b.settle();
    b.listen(0.3);
    let at = b.player.position();
    assert!(!at.playing && (1.0..1.013).contains(&at.at), "{at:?}");
    assert!(b.heard[(1.05 * 48000.0) as usize..].iter().all(|s| *s == 0.0));
    b.until("the output is given back", |b| !b.output_open());
    b.player.set_playing(true);
    b.until("the output is open again", |b| b.output_open());
    b.settle();
    b.listen(1.0);
    assert!((b.player.position().at - at.at - 1.0).abs() < 0.001);
    assert!(b.error_db(1.35, 2.2, at.at + 0.05) < -60.0 && b.biggest_step() < NO_CLICK);
}

#[test]
fn a_lost_output_is_opened_again_in_the_same_place() {
    for (name, after) in [("lost-same", 48000), ("lost-other", 44100)] {
        let mut b = Bench::new(name, 48000);
        let (one, two) = (b.song(1, 44100, 0.0, 3.0), b.song(2, 44100, 3.0, 5.0));
        b.play(&one, 0.0, Some(&two));
        b.listen(1.0);
        b.card.rate.store(after, SeqCst);
        let lost = b.card.lost.lock().unwrap().take().unwrap();
        lost("unplugged".into());
        b.until("another output", |b| b.card.opened.load(SeqCst) == 2 && b.output_open());
        lost("the old one says it again".into());
        b.settle();
        b.heard.clear();
        b.listen(3.0);
        b.until("the next song", |b| b.started(2));
        // First this: while the rest is counted out, nobody listens, and then the output seems to hang.
        assert_eq!(b.events(), [Event::Started(1), Event::OutputLost("unplugged".into()), Event::Started(2)]);
        assert_eq!(b.card.opened.load(SeqCst), 2, "{name}: the old output's word counted");
        let near = (-60..=60).map(|n| b.error_db(0.05, 2.9, 1.05 + n as f64 / after as f64 / 2.0)).fold(0.0, f64::min);
        assert!(near < -50.0, "{name}: {near:.1} dB");
    }
}

#[test]
fn an_output_that_stands_still_is_opened_again() {
    let mut b = Bench::new("hangs", 48000);
    let one = b.song(1, 48000, 0.0, 5.0);
    b.play(&one, 0.0, None);
    b.listen(0.5);
    b.until("a new output", |b| b.card.opened.load(SeqCst) == 2);
    b.listen(0.5);
    assert!((b.player.position().at - 1.0).abs() < 0.001 && b.player.position().playing);
}

#[test]
fn no_output_for_long_means_paused_and_play_tries_again() {
    let mut b = Bench::new("none", 48000);
    let one = b.song(1, 48000, 0.0, 5.0);
    b.play(&one, 0.0, None);
    b.listen(1.0);
    b.card.rate.store(0, SeqCst);
    b.card.lost.lock().unwrap().take().unwrap()("unplugged".into());
    b.until("it gives up", |b| b.events().contains(&Event::NoOutput("no device".into())));
    assert!(!b.player.position().playing && (b.player.position().at - 1.0).abs() < 0.001);
    b.card.rate.store(48000, SeqCst);
    b.player.set_playing(true);
    b.until("it plays again", |b| b.output_open());
    b.listen(1.0);
    assert!((b.player.position().at - 2.0).abs() < 0.001);
}

#[test]
fn a_short_absence_is_bridged() {
    let mut b = Bench::new("absence", 48000);
    let one = b.song(1, 48000, 0.0, 5.0);
    b.play(&one, 0.0, None);
    b.listen(1.0);
    b.card.rate.store(0, SeqCst);
    let looked = b.card.looked.load(SeqCst);
    b.card.lost.lock().unwrap().take().unwrap()("unplugged".into());
    b.until("a few tries", |b| b.card.looked.load(SeqCst) > looked + 2);
    b.card.rate.store(48000, SeqCst);
    b.until("it is back", |b| b.events().contains(&Event::OutputBack));
    b.listen(1.0);
    assert!(b.player.position().playing && (b.player.position().at - 2.0).abs() < 0.001);
}

#[test]
fn what_follows_can_change_until_it_begins() {
    let mut b = Bench::new("change", 48000);
    let (one, two, three) = (b.song(1, 48000, 0.0, 1.0), b.song(2, 48000, 5.0, 7.0), b.song(3, 48000, 1.0, 3.0));
    b.play(&one, 0.0, Some(&two)); // so short that the second is in the ring at once
    b.listen(0.5);
    b.player.set_next(Some(three));
    b.settle();
    b.listen(1.5);
    b.until("the third", |b| b.started(3));
    assert_eq!(b.events(), [Event::Started(1), Event::Started(3)]);
    let near = (-300..=300).map(|n| b.error_db(0.6, 1.9, 0.6 + n as f64 / 48000.0)).fold(0.0, f64::min);
    assert!(near < -50.0 && b.biggest_step() < NO_CLICK, "{near:.1} dB, {}", b.biggest_step());
}

#[test]
fn damaged_files_are_told_and_another_can_follow() {
    let mut b = Bench::new("damaged", 48000);
    let (one, two) = (b.song(1, 48000, 0.0, 1.0), b.song(2, 48000, 1.0, 3.0));
    let failed = |id| move |b: &Bench| b.events().iter().any(|e| matches!(e, Event::Failed { id: i, .. } if *i == id));
    b.player.start(b.broken(8), 0.0, true);
    b.until("the damaged one is told", failed(8));
    b.player.start(Song { id: 7, path: b.folder.join("not there.mp3") }, 0.0, true);
    b.until("the missing one is told", failed(7));
    assert!(!b.player.position().playing);
    b.play(&one, 0.0, Some(&b.broken(9)));
    b.until("the damaged next one is told", failed(9));
    b.player.set_next(Some(two));
    b.settle();
    b.listen(2.0);
    assert!(b.error_db(0.05, 2.0, 0.05) < -80.0);
}

#[test]
fn the_end_is_told_once_and_play_begins_again() {
    let mut b = Bench::new("end", 44100);
    let one = b.song(1, 44100, 0.0, 0.7);
    b.play(&one, 0.0, None);
    b.listen(0.8);
    b.until("the end", |b| b.events().contains(&Event::Ended));
    assert!(!b.player.position().playing);
    b.listen(0.02); // the sound card goes on asking
    b.player.set_playing(true);
    b.settle();
    b.heard.clear();
    b.listen(0.5);
    assert!(b.error_db(0.05, 0.5, 0.05) < -40.0 && (b.player.position().at - 0.5).abs() < 0.01, "{:?}", b.player.position());
    b.listen(0.3);
    b.until("the end again", |b| b.events().iter().filter(|e| **e == Event::Ended).count() == 2);
}

#[test]
fn it_can_wait_paused_and_is_quieter_when_told() {
    let mut b = Bench::new("wait", 48000);
    let one = b.song(1, 48000, 0.0, 5.0);
    b.player.set_volume(0.25);
    b.player.start(one, 2.0, false);
    b.until("it is there", |b| b.started(1));
    b.settle();
    assert!(!b.output_open() && b.player.position().at == 2.0 && b.player.position().seconds == Some(5.0));
    b.player.set_playing(true);
    b.until("it plays", |b| b.output_open());
    b.settle();
    b.listen(1.0);
    let loudest = b.heard.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((loudest - 0.125).abs() < 0.001, "{loudest}");
}

/// How loud it is around a second: the tone's height.
fn height(b: &Bench, at: f64) -> f32 {
    let rate = b.card.rate.load(SeqCst) as f64;
    let part = &b.heard[((at - 0.02) * rate) as usize..((at + 0.02) * rate) as usize];
    (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32 * 2.0).sqrt()
}

#[test]
fn songs_fade_into_each_other() {
    for (name, rate) in [("fade-44", 44100), ("fade-48", 48000)] {
        let mut b = Bench::new(name, rate);
        // The same tone goes on in the second song from where the first one's fade begins: in the middle of the fade
        // both are heard at 0.707, and as they are the same, together at 1.414.
        let (one, two) = (b.song(1, 44100, 0.0, 6.0), b.song(2, 44100, 4.0, 10.0));
        b.player.set_fade(2.0);
        b.play(&one, 0.0, Some(&two));
        b.listen(4.9);
        b.settle();
        assert_eq!(b.player.position().id, Some(1), "before the middle the first one is shown");
        b.listen(0.2);
        b.until("the second song", |b| b.started(2));
        assert!((b.player.position().at - 1.1).abs() < 0.001, "{:?}", b.player.position());
        b.listen(4.7);
        assert!(b.error_db(0.05, 3.99, 0.05) < -80.0 && b.error_db(6.01, 9.7, 6.01) < -80.0, "outside the fade nothing is touched");
        for (at, want) in [(3.9, 0.5), (4.5, 0.653), (5.0, 0.707), (5.5, 0.653), (6.1, 0.5)] {
            assert!((height(&b, at) - want).abs() < 0.005, "at {at}: {}", height(&b, at));
        }
        assert!(b.biggest_step() < NO_CLICK * 1.45);
        b.listen(0.4);
        b.until("the end", |b| b.events().contains(&Event::Ended));
        assert_eq!(b.events(), [Event::Started(1), Event::Started(2), Event::Ended]);
        assert!(height(&b, 9.9) > 0.49, "with nothing to follow the last song is played to its end");
    }
}

#[test]
fn short_songs_fade_too_and_late_wishes_are_heard() {
    let mut b = Bench::new("fade-short", 48000);
    b.player.set_fade(6.0);
    let songs: Vec<Song> = (0..4).map(|i| b.song(i + 1, 48000, i as f64, i as f64 + 1.0)).collect();
    b.play(&songs[0], 0.0, Some(&songs[1]));
    for i in 1..4 {
        b.listen(if i == 1 { 1.05 } else { 1.0 });
        b.until("the next song", |b| b.started(i as u64 + 1));
        b.player.set_next(songs.get(i + 1).cloned());
        b.settle();
    }
    b.listen(1.0);
    b.until("the end", |b| b.events().contains(&Event::Ended));
    assert_eq!(b.events().len(), 5);
    // So short that all is on its way to the sound card before the next one is named: no fade, but no gap either.
    let last = b.heard.iter().rposition(|s| *s != 0.0).unwrap() as f64 / 48000.0;
    assert!((last - 4.0).abs() < 0.01 && (1..39).all(|i| height(&b, i as f64 / 10.0) > 0.3), "{last}");

    // The song that follows is only named when the last seconds are being played: it fades over what is left.
    let mut b = Bench::new("fade-late", 48000);
    b.player.set_fade(3.0);
    let (one, two) = (b.song(1, 48000, 0.0, 5.0), b.song(2, 48000, 0.0, 9.0));
    b.play(&one, 0.0, None);
    b.listen(3.5);
    b.settle();
    b.player.set_next(Some(two));
    b.settle();
    b.listen(3.0);
    b.until("the second song", |b| b.started(2));
    assert!(!b.events().contains(&Event::Ended) && (0..30).all(|i| height(&b, 3.4 + i as f64 / 10.0) > 0.3));
}

#[test]
fn a_song_that_is_heard_already_stays_the_next() {
    let mut b = Bench::new("fade-change", 48000);
    b.player.set_fade(2.0);
    let (one, two, three) = (b.song(1, 48000, 0.0, 5.0), b.song(2, 48000, 5.0, 12.0), b.song(3, 48000, 5.0, 12.0));
    b.play(&one, 0.0, Some(&two));
    b.listen(2.5);
    b.player.set_next(Some(three.clone())); // still time
    b.settle();
    b.listen(1.0);
    b.player.set_next(Some(two)); // too late: the third one is heard, though the first is still shown
    b.settle();
    b.listen(1.0);
    b.until("the third", |b| b.started(3));
    b.settle();
    assert_eq!(b.events(), [Event::Started(1), Event::Started(3)]);
}

#[test]
fn all_songs_are_equally_loud() {
    let mut b = Bench::new("even", 48000);
    let one = b.song(1, 48000, 0.0, 8.0); // a tone of -6 dB in both sides: -6 LUFS, a little less at 441 Hz
    b.player.set_even(true);
    b.play(&one, 0.0, None);
    b.listen(1.0);
    let level = crate::level::measure(&one.path).unwrap();
    assert!((level.loudness + 6.7).abs() < 0.3 && (level.peak - 0.5).abs() < 0.001, "{level:?}");
    assert!((height(&b, 0.5) - 0.5 * level.gain()).abs() < 0.003 && height(&b, 0.5) < 0.25, "{}", height(&b, 0.5));
    // Off while it plays: as loud as it is, in the same place, without a click.
    b.player.set_even(false);
    b.settle();
    b.listen(1.0);
    assert!((height(&b, 1.8) - 0.5).abs() < 0.003 && (b.player.position().at - 2.0).abs() < 0.006, "{:?}", b.player.position());
    assert!(b.biggest_step() < NO_CLICK && b.events() == [Event::Started(1)]);
}

#[test]
fn the_equalizer_is_heard_at_once() {
    let mut b = Bench::new("eq", 48000);
    let one = b.song(1, 48000, 0.0, 9.0);
    b.play(&one, 0.0, None);
    b.listen(0.5);
    let mut bands = [0.0; 10];
    bands[4] = -12.0; // 500 Hz; the tone is at 442
    b.player.set_eq(Some(bands));
    b.listen(0.5);
    let low = height(&b, 0.9);
    assert!(low < 0.18, "{low}");
    bands[4] = 12.0;
    b.player.set_eq(Some(bands));
    b.listen(0.5);
    assert!((0.98..=1.0).contains(&b.heard.iter().fold(0.0f32, |m, s| m.max(*s))), "held below the top");
    b.player.set_eq(None);
    b.listen(1.0);
    assert!((height(&b, 2.4) - 0.5).abs() < 0.003, "{}", height(&b, 2.4));
}

/// MP3 frames of silence: 26 ms each.
fn mp3(frames: usize) -> Vec<u8> {
    (0..frames).flat_map(|_| [0xff, 0xfb, 0x90, 0].into_iter().chain([0; 413])).collect()
}

#[test]
fn a_tag_before_the_sound_is_no_sound() {
    let b = Bench::new("tag", 44100);
    // Letters that are the head of an MP1 frame, which would be 136 bytes long: the next one is just there.
    let mut tag = b"ID3\x03\0\0\0\0\x0a\x40".to_vec();
    (0..9).for_each(|_| tag.extend([0xff, 0xfe, b'A', 0].into_iter().chain([0; 132])));
    tag.resize(10 + (10 << 7 | 0x40), 0);
    let write = |id: u64, parts: &[&[u8]]| {
        let path = b.folder.join(format!("{id}.mp3"));
        std::fs::write(&path, parts.concat()).unwrap();
        path
    };
    let sound = mp3(80);
    let (plain, tagged, twice) = (write(1, &[&sound]), write(2, &[&tag, &sound]), write(3, &[&tag, &tag, &sound]));
    let read = |path: &std::path::Path, at: f64| {
        let mut source = crate::decode::Source::open(path, at).unwrap();
        let mut frames = vec![];
        while source.read(&mut frames).unwrap() {}
        frames.len()
    };
    assert_eq!((read(&tagged, 0.0), read(&twice, 0.0)), (read(&plain, 0.0), read(&plain, 0.0)));
    assert!(read(&plain, 0.0) > 79 * 1152 && read(&tagged, 1.0) == read(&plain, 1.0) && read(&tagged, 1.0) < read(&plain, 0.0));
    assert_eq!((crate::decode::same_sound(&plain, &tagged), crate::decode::same_sound(&plain, &twice)), (Ok(true), Ok(true)));
    // A tag that says it is longer than the file is none.
    let cut = write(4, &[&tag[..600]]);
    assert!(crate::decode::same_sound(&plain, &cut) != Ok(true));
}

#[test]
fn one_channel_for_both_ears_and_getting_quiet() {
    let mut b = Bench::new("mono", 48000);
    let song = b.song(1, 48000, 0.0, 30.0);
    // Nothing in the right ear.
    let mut bytes = std::fs::read(&song.path).unwrap();
    let start = bytes.len() - 30 * 48000 * 8;
    bytes[start..].as_chunks_mut::<8>().0.iter_mut().for_each(|f| f[4..].fill(0));
    std::fs::write(&song.path, bytes).unwrap();
    b.play(&song, 0.0, None);
    b.listen(1.0);
    b.player.set_mono(true);
    b.listen(1.0);
    let bars = b.player.bars::<4>();
    assert!(bars[1] > 0.2 && bars[1] > bars[3], "{bars:?}");
    b.player.set_mono(false);
    b.player.set_ebb(true);
    b.listen(6.0);
    b.player.set_ebb(false);
    b.listen(1.0);
    let all = [0.5, 1.5, 4.5, 7.5, 8.5].map(|at| height(&b, at));
    let near = |a: f32, b: f32| (a - b).abs() < 0.03;
    assert!(near(all[0], 0.5) && near(all[1], 0.25) && near(all[2], 0.25) && all[3] == 0.0 && near(all[4], 0.5), "{all:?}");
    assert!(b.biggest_step() < 0.05, "it clicks: {}", b.biggest_step());
}
