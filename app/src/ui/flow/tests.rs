use super::*;
use std::collections::BTreeSet;
use crate::text::Text;

fn ui(n: usize, size: (f32, f32)) -> Ui {
    let mut ui = Ui::new(1.0, size, (1, false));
    let song = |i: usize| Arc::new(Track::named(&format!("{} song {i:03}", ["Ä", "the b", "c"][i % 3]), &format!("Artist {}", i / 4), &format!("Album {:03}", i / 2)));
    ui.set_tracks((0..n).map(song).collect());
    ui
}

fn flow(ui: &Ui) -> &Flow {
    ui.flow.as_ref().expect("it is open")
}

/// The middle of a cover as it is seen now.
fn cover(ui: &Ui, i: usize) -> (f32, f32) {
    let pose = ui.flow_spots().pose(i as f32 - flow(ui).pos);
    (pose.x + pose.wide() / 2.0, pose.middle)
}

fn click(ui: &mut Ui, p: (f32, f32)) -> Vec<Act> {
    let mut acts = vec![];
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn paint(ui: &mut Ui) -> Vec<u8> {
    let (w, h) = (ui.size.0 as u32, ui.size.1 as u32);
    let mut pixels = vec![0; (w * h * 4) as usize];
    ui.paint(&mut Canvas::new(&mut pixels, w, h, &mut Text::new()).unwrap());
    pixels
}

/// Time goes on by so many frames.
fn wait(ui: &mut Ui, frames: usize) {
    for _ in 0..frames {
        ui.motion.clock += motion::FRAME;
        ui.step_flow();
    }
}

fn open(n: usize) -> Ui {
    let mut ui = ui(n, (1199.0, 593.0));
    ui.set_motion(false);
    ui.open_flow();
    ui
}

#[test]
fn a_cover_is_where_it_is_said_to_be() {
    let mut ui = open(60);
    assert_eq!((flow(&ui).items.len(), flow(&ui).items[3].title.as_str(), flow(&ui).items[3].second.as_str()), (30, "Album 003", "Artist 1   ·   2 songs"));
    ui.show_flow(12);
    let (pose, at) = (ui.flow_spots().pose(0.0), ui.flow_spots());
    assert!(pose.x.fract() == 0.0 && pose.wide() == pose.high && (at.away(cover(&ui, 12).0)).abs() < 0.01);
    for i in [5, 11, 13, 17] {
        assert!((at.away(cover(&ui, i).0) - (i as f32 - 12.0)).abs() < 0.02, "{i}");
        assert_ne!(ui.flow_cover_at(cover(&ui, i)), None);
    }
    assert_eq!(ui.flow_cover_at(cover(&ui, 12)), Some(12));
    ui.open_flow();
    assert!(!ui.has_flow(), "opening it again closes it");
}

#[test]
fn by_mouse() {
    let mut ui = open(60);
    ui.key(Key::End, &mut vec![]);
    assert_eq!(flow(&ui).target, 29);
    ui.key(Key::Home, &mut vec![]);
    ui.key(Key::Right, &mut vec![]);
    ui.key(Key::PageDown, &mut vec![]);
    let at = flow(&ui).target;
    assert!(at > 6, "{at}");
    // One beside the middle comes there; the one in the middle plays.
    let beside = cover(&ui, at + 1);
    assert!(click(&mut ui, (beside.0 + 6.0, beside.1)).is_empty());
    assert_eq!((flow(&ui).target, flow(&ui).pos), (at + 1, at as f32 + 1.0));
    let p = cover(&ui, at + 1);
    let acts = click(&mut ui, p);
    assert!(matches!(&acts[..], [Act::Play(songs, 0)] if songs.len() == 2 && songs[0].album == format!("Album {:03}", at + 1)), "{at}");
    // Where no cover is, nothing happens.
    let below = (p.0, ui.flow_spots().all.bottom() - 6.0);
    assert!(click(&mut ui, below).is_empty() && flow(&ui).target == at + 1);
    // The other modes keep the place: its artist, its first song.
    let modes = ui.flow_spots().modes.map(|r| (r.x + 20.0, r.y + 9.0));
    assert!(matches!(&click(&mut ui, modes[2])[..], [Act::Look]));
    assert_eq!((ui.flow_mode, flow(&ui).items[flow(&ui).target].title.clone()), (2, format!("Artist {}", at.div_ceil(2))));
    click(&mut ui, modes[0]);
    assert_eq!(flow(&ui).items.len(), 60);
    let song = flow(&ui).items[flow(&ui).target].song.clone();
    assert_eq!(song.album_artist, format!("Artist {}", at.div_ceil(2)));
    // A song plays with all of them around it.
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Play(songs, i)] if songs.len() == 60 && songs[*i].title == song.title));
    // The right button: what can be done with it.
    let p = cover(&ui, flow(&ui).target);
    ui.mouse_right(p);
    assert!(ui.menu.is_some());
    ui.key(Key::Escape, &mut vec![]);
    assert!(ui.menu.is_none() && ui.has_flow());
    let close = ui.flow_close();
    click(&mut ui, (close.x + 9.0, close.y + 9.0));
    assert!(!ui.has_flow() && ui.flow.is_none());
}

#[test]
fn it_glides_and_is_dragged() {
    let mut ui = ui(60, (1199.0, 593.0));
    ui.set_motion(true);
    ui.open_flow();
    ui.show_flow(10);
    ui.key(Key::Right, &mut vec![]);
    let mut most = 0f32;
    let mut before = 10.0;
    for n in 0..60 {
        wait(&mut ui, 1);
        let pos = flow(&ui).pos;
        assert!((pos - before).abs() < 0.25, "a jump at {n}: {before} {pos}");
        (before, most) = (pos, most.max(pos));
    }
    assert!(flow(&ui).pos == 11.0 && most > 11.0 && most < 11.2, "{most}");
    // Farther away it doesn't go over it.
    ui.wheel(-5.0, &mut vec![]);
    let mut most = 0f32;
    for _ in 0..90 {
        wait(&mut ui, 1);
        most = most.max(flow(&ui).pos);
    }
    assert_eq!((flow(&ui).pos, most), (16.0, 16.0));
    // Parts of a step add up, but not over a pause.
    ui.wheel(0.6, &mut vec![]);
    assert_eq!(flow(&ui).target, 16);
    ui.wheel(0.6, &mut vec![]);
    assert_eq!(flow(&ui).target, 15);
    wait(&mut ui, 90);
    ui.wheel(0.9, &mut vec![]);
    assert_eq!(flow(&ui).target, 15);

    // What is held stays under the mouse.
    let mut acts = vec![];
    let from = cover(&ui, 17);
    ui.mouse_moved(from, &mut acts);
    ui.mouse_down(from, false, &mut acts);
    ui.mouse_moved((from.0 - 2.0, from.1), &mut acts);
    assert_eq!(flow(&ui).pos, 15.0, "a hand is never quite still");
    for x in [30.0, 80.0, 140.0, 200.0] {
        ui.mouse_moved((from.0 - x, from.1), &mut acts);
    }
    assert!((cover(&ui, 17).0 - (from.0 - 200.0)).abs() < 1.0);
    ui.mouse_up((from.0 - 200.0, from.1), &mut acts);
    wait(&mut ui, 90);
    assert_eq!((acts.len(), flow(&ui).pos, flow(&ui).target), (0, 17.0, 17));
    // As far as there are covers, and no farther.
    ui.mouse_down(from, false, &mut acts);
    ui.mouse_moved((from.0 + 5000.0, from.1), &mut acts);
    assert_eq!(flow(&ui).pos, 0.0);
    ui.mouse_up((from.0 + 5000.0, from.1), &mut acts);
    wait(&mut ui, 90);
    assert_eq!(flow(&ui).target, 0);
}

#[test]
fn by_letters() {
    let mut ui = open(60);
    ui.renew_flow(0);
    let title = |ui: &Ui| flow(ui).items[flow(ui).target].title.clone();
    // "The" at the beginning doesn't count, and signs above letters neither.
    ui.typed("b");
    assert_eq!(title(&ui), "the b song 001");
    ui.typed("b");
    assert_eq!(title(&ui), "the b song 004");
    ui.motion.clock += WORD * 2;
    ui.typed("a");
    assert_eq!(title(&ui), "Ä song 000");
    ui.typed(" song 03");
    assert_eq!(title(&ui), "Ä song 030");
    ui.typed("x");
    assert_eq!(title(&ui), "Ä song 030");
    assert!(ui.query.is_empty() && !ui.typing);
    // To search, it goes away.
    ui.key(Key::Find, &mut vec![]);
    ui.typed("song 01");
    assert!(ui.flow.is_none() && ui.query == "song 01" && (1..60).contains(&ui.rows.len()));
}

#[test]
fn other_songs_come() {
    let mut ui = open(60);
    ui.key(Key::Right, &mut vec![]);
    ui.key(Key::Right, &mut vec![]);
    let mut tracks = ui.here.tracks.clone();
    tracks.insert(0, Arc::new(Track::named("first", "someone", "Aaa")));
    ui.set_tracks(tracks.clone());
    assert_eq!((flow(&ui).target, flow(&ui).items[3].title.as_str()), (3, "Album 002"));
    tracks.retain(|t| t.album != "Album 002");
    ui.set_tracks(tracks);
    assert_eq!((flow(&ui).target, flow(&ui).items[3].title.as_str()), (3, "Album 003"));
    paint(&mut ui);
    ui.set_tracks(vec![]);
    assert!(ui.flow.is_none());
    ui.open_flow();
    assert!(ui.flow.is_none(), "there is nothing to be seen");
    paint(&mut ui);
}

#[test]
fn covers_are_asked_for_once() {
    let mut ui = open(200);
    ui.show_flow(50);
    paint(&mut ui);
    let wishes: Vec<_> = ui.missing().into_iter().filter(|w| w.key.0.starts_with(OURS)).collect();
    assert!(wishes.len() > 12 && matches!(&wishes[0].of, Shown::Song(s) if s.album == "Album 050"), "{}", wishes.len());
    // Every second one has one.
    let mut red = Pixmap::new(wishes[0].key.1, wishes[0].key.1).unwrap();
    red.fill(tiny_skia::Color::from_rgba8(0, 0, 255, 255));
    for (i, w) in wishes.into_iter().enumerate() {
        ui.set_thumb(w.key, (i % 2 == 0).then(|| red.clone()));
    }
    let pixels = paint(&mut ui);
    assert!(ui.missing().iter().all(|w| !w.key.0.starts_with(OURS)));
    assert!(!flow(&ui).unfinished);
    let (x, y) = cover(&ui, 50);
    let pixel = &pixels[(y as usize * 1199 + x as usize) * 4..][..3];
    assert!(pixel[2] > 250 && pixel[0] < 5, "{pixel:?}");
    // Far away the old ones are given back.
    ui.show_flow(99);
    paint(&mut ui);
    ui.key(Key::End, &mut vec![]);
    paint(&mut ui);
    assert!(flow(&ui).sources.len() < 50, "{}", flow(&ui).sources.len());
}

#[test]
fn with_the_lyrics_and_other_pages() {
    let mut ui = open(60);
    ui.now.track = Some(ui.here.tracks[9].clone());
    let playing = ui.flow_spots().playing;
    assert_eq!(ui.hit((playing.x + 5.0, playing.y + 9.0)), Hit::FlowPlaying);
    click(&mut ui, (playing.x + 5.0, playing.y + 9.0));
    assert_eq!(flow(&ui).target, 4);
    // They lie over it, and it is there again after them.
    ui.open_stage(&mut vec![]);
    assert!(ui.has_stage() && ui.has_flow());
    ui.key(Key::Escape, &mut vec![]);
    assert!(!ui.has_stage() && ui.has_flow());
    ui.show(View::Artists);
    assert!(ui.flow.is_none());
    // What was open is in the middle.
    ui.now.track = None;
    ui.show(View::Songs);
    ui.show(View::Album(album_key(&ui.here.tracks[20])));
    ui.open_flow();
    assert_eq!(flow(&ui).items[flow(&ui).target].title, "Album 010");
}

/// How long a frame takes while the covers move: `cargo test --profile quick -p mixtape-app frames -- --ignored --nocapture`
#[test]
#[ignore]
fn frames() {
    let mut text = Text::new();
    for (w, h) in [(1199, 593), (1656, 948), (1920, 1080), (2560, 1440)] {
        let mut ui = ui(400, (w as f32, h as f32));
        ui.open_flow();
        ui.settle();
        let mut pixels = vec![0u8; w * h * 4];
        let mut times = vec![];
        for frame in 0..160 {
            ui.flow.as_mut().unwrap().pos = 60.0 + frame as f32 * 0.13;
            let start = Instant::now();
            ui.paint(&mut Canvas::new(&mut pixels, w as u32, h as u32, &mut text).unwrap());
            times.push(start.elapsed());
            // Nothing has a cover, and that is known one after the other.
            ui.missing().into_iter().take(2).for_each(|w| ui.set_thumb(w.key, None));
        }
        let start = Instant::now();
        let picture = Pixmap::new(445, 445).unwrap();
        (0..10).for_each(|_| drop(Cover::new(&picture, WHITE)));
        eprintln!("the first {:?}, a cover {:?}", times[0], start.elapsed() / 10);
        times.sort();
        eprintln!("{w}×{h}: {:?} in the middle, {:?} at most", times[80], times[159]);
    }
}

#[test]
fn a_double_click_plays_what_was_clicked() {
    let mut ui = ui(60, (1199.0, 593.0));
    ui.set_motion(true);
    ui.open_flow();
    ui.show_flow(10);
    let p = cover(&ui, 11);
    let twice = |ui: &mut Ui, p: (f32, f32)| {
        let mut acts = click(ui, p);
        wait(ui, 9);
        ui.mouse_down(p, true, &mut acts);
        ui.mouse_up(p, &mut acts);
        wait(ui, 60);
        acts
    };
    // By then another one is under the mouse.
    assert!(matches!(&twice(&mut ui, p)[..], [Act::Play(songs, 0)] if songs[0].album == "Album 011") && flow(&ui).target == 11);
    // The one in the middle is played by the first click already.
    let p = cover(&ui, 11);
    assert!(matches!(&twice(&mut ui, p)[..], [Act::Play(..)]));
}

#[test]
fn names_of_several_words_and_the_search() {
    let mut ui = open(60);
    let mut acts = vec![];
    ui.typed("album");
    ui.key(Key::Space, &mut acts);
    ui.typed("017");
    assert!(acts.is_empty() && flow(&ui).target == 17);
    // Later it is what it always is: here it plays, as nothing does yet.
    ui.motion.clock += WORD * 2;
    ui.key(Key::Space, &mut acts);
    assert!(matches!(&acts[..], [Act::Play(songs, 0)] if songs[0].album == "Album 017"));
    // The list is there again before anything is typed.
    let r = ui.places().search;
    click(&mut ui, (r.x + 40.0, r.y + r.h / 2.0));
    assert!(!ui.has_flow() && ui.typing);
}

#[test]
fn more_songs_come_meanwhile() {
    let mut ui = ui(60, (1199.0, 593.0));
    ui.set_motion(true);
    // Its clock is ahead: so it doesn't matter how much else the computer has to do.
    ui.motion.clock += std::time::Duration::from_secs(600);
    ui.open_flow();
    ui.show_flow(10);
    ui.key(Key::PageDown, &mut vec![]);
    wait(&mut ui, 3);
    let (pos, target) = (flow(&ui).pos, flow(&ui).target);
    assert!(pos > 10.0 && pos < target as f32);
    let mut more = ui.here.tracks.clone();
    more.push(Arc::new(Track::named("x", "Artist 0", "Album 000a")));
    ui.scanning = Some((61, 100));
    ui.set_tracks(more.clone());
    assert_eq!((flow(&ui).pos, flow(&ui).target), (pos + 1.0, target + 1));
    wait(&mut ui, 60);
    assert_eq!(flow(&ui).pos, target as f32 + 1.0);
    // What is held stays in the hand.
    let p = cover(&ui, target + 1);
    ui.mouse_moved(p, &mut vec![]);
    ui.mouse_down(p, false, &mut vec![]);
    ui.mouse_moved((p.0 - 200.0, p.1), &mut vec![]);
    let held = flow(&ui).pos;
    more.push(Arc::new(Track::named("y", "Artist 0", "Album 000b")));
    ui.set_tracks(more);
    ui.mouse_moved((p.0 - 201.0, p.1), &mut vec![]);
    assert!((flow(&ui).pos - held - 1.0).abs() < 0.1 && flow(&ui).grab.is_some());
}

#[test]
fn letters_of_another_name_or_size() {
    let mut ui = open(8);
    let answer = |ui: &mut Ui| {
        for _ in 0..3 {
            paint(ui);
            ui.missing().into_iter().for_each(|w| ui.set_thumb(w.key, None));
        }
        paint(ui);
        flow(ui).sources.values().map(|s| s.letters).collect::<BTreeSet<_>>()
    };
    let small = answer(&mut ui);
    let names = |ui: &Ui| flow(ui).items.iter().map(|i| ui.flow_name(i).0.to_string()).collect::<Vec<_>>();
    assert!(small.len() == 1 && !small.contains(&0) && names(&ui)[0] == "Album 000");
    ui.size = (1600.0, 900.0);
    let big = answer(&mut ui);
    assert!(big.len() == 1 && big.first() > small.first(), "{small:?} {big:?}");
    ui.renew_flow(2);
    assert!(flow(&ui).sources.is_empty() && names(&ui)[0] == "Artist 0");
    assert_eq!(answer(&mut ui), big);
}

#[test]
fn the_line_about_a_copying_hides_no_names() {
    for size in [(860.0, 480.0), (1180.0, 720.0)] {
        let mut ui = ui(8, size);
        ui.open_flow();
        let before = ui.flow_spots().title;
        ui.copying = Some(Progress { to: None, root: "X:/".into(), done: 1, of: 2, ..Progress::default() });
        let (at, card) = (ui.flow_spots(), ui.places().card);
        assert!(at.title.y <= before.y && at.title.bottom() + 22.0 <= card.bottom() - 54.0, "{size:?}");
    }
}
