use super::*;
use crate::ipod::{List, tests::sample};

const MS: Duration = Duration::from_millis(1);

/// Songs, a playlist of forty of them that has one twice, and two iPods.
fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.can_convert = true;
    ui.set_tracks((0..60).map(|i| Arc::new(Track::named(&format!("s{i:02}"), "Mono", ["Late", "Static"][i / 30]))).collect());
    let songs = ui.here.tracks.clone();
    ui.set_lists(vec![List { pid: 1, name: "Drive".into(), songs: [0, 1, 0].into_iter().chain(3..40).map(|i: usize| songs[i].clone()).collect(), ..List::default() }]);
    let mut other = sample(Path::new("Y:/"), 6);
    other.refuses = Some("This one is only read".into());
    ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6)), Arc::new(other)]);
    ui.show(View::Songs);
    ui
}

fn drive(ui: &mut Ui) {
    ui.show(View::Playlists);
    ui.key(Key::Down, &mut vec![]);
    ui.key(Key::Enter, &mut vec![]);
    assert_eq!(ui.rows.len(), 40);
}

fn paint(ui: &mut Ui) {
    let (mut pixels, mut text) = (vec![0u8; 1180 * 720 * 4], crate::text::Text::new());
    ui.paint(&mut Canvas::new(&mut pixels, 1180, 720, &mut text).unwrap());
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn row(ui: &Ui, i: usize) -> (f32, f32) {
    middle(ui.spot(ui.places().list, i))
}

/// By this row to there, painted on the way.
fn drag(ui: &mut Ui, from: usize, to: (f32, f32)) -> Vec<Act> {
    let (p, mut acts) = (row(ui, from), vec![]);
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_moved((p.0 + 3.0, p.1 + 3.0), &mut acts);
    assert!(!ui.is_carrying());
    ui.mouse_moved((p.0 + 30.0, p.1 + 3.0), &mut acts);
    ui.mouse_moved(to, &mut acts);
    assert!(ui.is_carrying() && acts.is_empty());
    paint(ui);
    ui.mouse_up(to, &mut acts);
    assert!(!ui.is_carrying() && ui.held == Hit::None);
    acts
}

fn titles(ui: &Ui, n: usize) -> String {
    let Rows::Songs(songs) = &ui.rows else { panic!("no songs") };
    songs.iter().take(n).map(|t| &t.title[1..]).collect::<Vec<_>>().join(" ")
}

#[test]
fn to_another_place_in_the_playlist() {
    let mut ui = ui();
    drive(&mut ui);
    assert_eq!(titles(&ui, 6), "00 01 00 03 04 05");
    let above = |ui: &Ui, i: usize| { let r = ui.spot(ui.places().list, i); (r.x + 200.0, r.y + 3.0) };
    // The second one of the two that are the same, before the fourth of them all: it is there. Nothing to do.
    let to = above(&ui, 3);
    assert!(drag(&mut ui, 2, to).is_empty() && titles(&ui, 6) == "00 01 00 03 04 05");
    let to = above(&ui, 5);
    let acts = drag(&mut ui, 2, to);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Order((1, _), songs, Some((before, 0))))] if songs.len() == 1 && songs[0].0.title == "s00" && songs[0].1 == 1 && before.title == "s05"));
    // It is seen before it is written, and it is selected where it is now.
    assert_eq!((titles(&ui, 6).as_str(), ui.selected), ("00 01 03 04 00 05", Some(4)));
    // Several, that aren't beside each other; to the very end.
    ui.choose(Some(0));
    ui.choose_too(2);
    ui.key(Key::End, &mut vec![]);
    ui.choose(Some(0));
    ui.choose_too(2);
    ui.scroll = ui.most_scroll();
    ui.target = ui.scroll;
    let list = ui.places().list;
    let seen = ui.seen(list).start + 2;
    ui.choose_too(seen);
    ui.scroll = ui.most_scroll();
    let acts = drag(&mut ui, seen, (list.x + 100.0, list.bottom() + 4.0));
    assert!(matches!(&acts[..], [Act::Change(None, Change::Order(_, songs, None))] if songs.len() == 3 && songs[0].1 == 0 && songs[1].0.title == "s03"));
    assert_eq!((ui.chosen_rows(), ui.rows.len()), (vec![37, 38, 39], 40));
    // The list as it was, if that couldn't be done.
    ui.show_again();
    assert_eq!(titles(&ui, 6), "00 01 00 03 04 05");
}

#[test]
fn where_there_is_no_order_of_ones_own() {
    let mut ui = ui();
    let to = row(&ui, 5);
    assert!(drag(&mut ui, 2, to).is_empty() && titles(&ui, 4) == "00 01 02 03");
    drive(&mut ui);
    ui.typed("s0");
    ui.typing = false;
    let to = row(&ui, 5);
    assert!(drag(&mut ui, 2, to).is_empty() && ui.orderable().is_none());
    ui.key(Key::Escape, &mut vec![]);
    // Never mind; and the button that comes up later does nothing.
    let (p, mut acts) = (row(&ui, 1), vec![]);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_moved((p.0, p.1 + 200.0), &mut acts);
    assert!(ui.is_carrying() && !ui.is_nowhere());
    ui.key(Key::Escape, &mut acts);
    assert!(!ui.is_carrying() && matches!(ui.view, View::Playlist(_)));
    ui.mouse_up((p.0, p.1 + 200.0), &mut acts);
    assert!(acts.is_empty() && titles(&ui, 4) == "00 01 00 03");
}

#[test]
fn a_press_on_one_of_several() {
    let mut ui = ui();
    ui.choose(Some(1));
    ui.choose_to(4, false);
    let (p, mut acts) = (row(&ui, 2), vec![]);
    ui.mouse_down(p, false, &mut acts);
    assert_eq!(ui.several.len(), 4);
    ui.mouse_up(p, &mut acts);
    assert_eq!((ui.several.len(), ui.selected), (0, Some(2)));
}

#[test]
fn into_the_queue() {
    let mut ui = ui();
    let songs = ui.here.tracks.clone();
    ui.side = true;
    ui.choose(Some(1));
    ui.choose_to(3, false);
    let all = ui.places().side.unwrap();
    assert!(matches!(&drag(&mut ui, 2, middle(all))[..], [Act::QueueAt(songs, 0)] if songs.len() == 3));
    ui.waiting = songs[10..13].to_vec();
    // Between the first two that wait.
    let first = ui.queue_rows(all).into_iter().find(|(e, _)| matches!(e, queue::Entry::Song(Hit::Waits(0), _))).unwrap().1;
    assert!(matches!(&drag(&mut ui, 2, (first.x + 40.0, first.bottom()))[..], [Act::QueueAt(songs, 1)] if songs.len() == 3));
    // An album as well.
    ui.show(View::Albums);
    assert!(matches!(&drag(&mut ui, 0, middle(all))[..], [Act::QueueAt(songs, 3)] if songs.len() == 30));
    assert_eq!(ui.view, View::Albums);
}

#[test]
fn to_a_playlist_or_an_ipod() {
    let mut ui = ui();
    ui.cards = true;
    ui.choose(Some(1));
    ui.choose_to(3, false);
    let nav = ui.places().nav[3];
    assert!(drag(&mut ui, 2, middle(nav)).is_empty());
    assert!(ui.menu_texts().contains(&"Drive".into()), "{:?}", ui.menu_texts());
    let r = ui.menu_places(ui.menu.as_ref().unwrap()).1[ui.menu_texts().iter().position(|t| t == "Drive").unwrap()];
    let mut acts = vec![];
    ui.mouse_down(middle(r), false, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Add((1, _), songs))] if songs.len() == 3));
    // Onto an iPod: the same question as with the button.
    let there = ui.places().ipods[0];
    assert!(drag(&mut ui, 2, middle(there)).is_empty());
    assert!(ui.question.as_ref().is_some_and(|q| q.all.order.songs.len() == 3 && q.one.is_none()));
    ui.key(Key::Escape, &mut vec![]);
    let there = ui.places().ipods[1];
    drag(&mut ui, 2, middle(there));
    assert!(ui.question.is_none() && ui.message.as_ref().unwrap().0 == "This one is only read");
    ui.show(View::Playlists);
    let there = ui.places().ipods[0];
    drag(&mut ui, 0, middle(there));
    assert!(ui.question.as_ref().is_some_and(|q| q.all.order.lists.len() == 1));
    ui.key(Key::Escape, &mut vec![]);
    // Songs of an iPod go to its own playlists only.
    ui.show_ipod(0);
    let l = ui.places();
    assert!(drag(&mut ui, 1, middle(l.nav[3])).is_empty() && ui.menu.is_none());
    drag(&mut ui, 1, middle(l.ipods[1]));
    assert!(ui.question.is_none());
    drag(&mut ui, 1, middle(l.tabs[3]));
    assert!(ui.menu_texts().contains(&"Party".into()));
}

#[test]
fn the_list_comes_along() {
    let mut ui = ui();
    ui.set_motion(true);
    ui.step(ui.motion.clock + MS);
    drive(&mut ui);
    ui.step(ui.motion.clock + MS * 500);
    let (p, list, mut acts) = (row(&ui, 1), ui.places().list, vec![]);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_moved((p.0, list.bottom() - 4.0), &mut acts);
    for _ in 0..40 {
        ui.step(ui.motion.clock + MS * 16);
    }
    let there = ui.scroll;
    assert!((150.0..450.0).contains(&there), "{there}");
    ui.mouse_moved((p.0, middle(list).1), &mut acts);
    ui.step(ui.motion.clock + MS * 16);
    assert_eq!(ui.scroll, there);
    ui.mouse_moved((p.0, list.y + 2.0), &mut acts);
    for _ in 0..200 {
        ui.step(ui.motion.clock + MS * 16);
    }
    assert_eq!(ui.scroll, 0.0);
    ui.mouse_up((p.0, list.y + 2.0), &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Order(_, songs, Some((before, 0))))] if songs[0].0.title == "s01" && before.title == "s00"));
}
