use super::*;
use crate::ipod::{List, tests::sample};

/// Sixty songs, and an iPod with six and two playlists.
fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.set_tracks((0..60).map(|i| Arc::new(Track::named(&format!("s{i:02}"), "Mono", ["Late", "Static"][i / 30]))).collect());
    let songs = ui.here.tracks.clone();
    ui.set_lists(vec![List { pid: 1, name: "Drive".into(), songs: [3, 1, 3, 4].map(|i: usize| songs[i].clone()).to_vec(), ..List::default() }]);
    ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6))]);
    ui.show(View::Songs);
    ui
}

fn paint(ui: &mut Ui, w: usize) {
    let (mut pixels, mut text) = (vec![0u8; w * 720 * 4], crate::text::Text::new());
    ui.paint(&mut Canvas::new(&mut pixels, w as u32, 720, &mut text).unwrap());
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn row(ui: &Ui, i: usize) -> (f32, f32) {
    middle(ui.spot(ui.places().list, i))
}

/// With Shift or Ctrl held, or neither.
fn click(ui: &mut Ui, i: usize, keys: &str) -> Vec<Act> {
    let (p, mut acts) = (row(ui, i), vec![]);
    (ui.shift, ui.control) = (keys.contains('s'), keys.contains('c'));
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    (ui.shift, ui.control) = (false, false);
    acts
}

/// A button of the bar; painted before, since only then it is known where it is.
fn press(ui: &mut Ui, which: u8) -> Vec<Act> {
    paint(ui, 1180);
    let r = ui.bar_spots.borrow().iter().skip(1).find(|b| b.0 == which).expect("on the bar").1;
    let mut acts = vec![];
    ui.mouse_moved(middle(r), &mut acts);
    assert_eq!(ui.hover, Hit::Bar(which));
    ui.mouse_down(middle(r), false, &mut acts);
    ui.mouse_up(middle(r), &mut acts);
    acts
}

fn titles(songs: &[Arc<Track>]) -> String {
    songs.iter().map(|t| t.title.as_str()).collect::<Vec<_>>().join(" ")
}

#[test]
fn with_the_mouse() {
    let mut ui = ui();
    let mut go = |i: usize, keys: &str| {
        assert!(click(&mut ui, i, keys).is_empty());
        assert!(ui.several.len() != 1 && (ui.several.is_empty() || ui.selected.is_some_and(|i| ui.several.contains(&i))));
        (ui.chosen_rows(), ui.selected, ui.has_bar())
    };
    assert_eq!(go(3, ""), (vec![3], Some(3), false));
    assert_eq!(go(5, "s"), (vec![3, 4, 5], Some(5), true));
    assert_eq!(go(1, "s"), (vec![1, 2, 3], Some(1), true)); // from the same one
    assert_eq!(go(7, "c"), (vec![1, 2, 3, 7], Some(7), true));
    assert_eq!(go(9, "sc"), (vec![1, 2, 3, 7, 8, 9], Some(9), true));
    assert_eq!(go(9, "c"), (vec![1, 2, 3, 7, 8], Some(8), true));
    assert_eq!(go(2, ""), (vec![2], Some(2), false)); // one of them: it alone
    assert_eq!(go(2, "c"), (vec![], None, false));
    assert_eq!(go(4, "c"), (vec![4], Some(4), false));
    assert_eq!(go(6, "c"), (vec![4, 6], Some(6), true));
    assert_eq!(go(6, "c"), (vec![4], Some(4), false));
}

#[test]
fn with_the_keys() {
    let mut ui = ui();
    let mut acts = vec![];
    let mut go = |keys: &[Key], shift: bool| {
        ui.shift = shift;
        keys.iter().for_each(|k| ui.key(*k, &mut acts));
        assert!(acts.is_empty());
        let rows = ui.chosen_rows();
        // The last one that was come to is seen.
        ui.scroll = ui.target;
        let (list, r) = (ui.places().list, ui.spot(ui.places().list, ui.selected.unwrap()));
        assert!(r.y >= list.y - 0.5 && r.bottom() <= list.bottom() + 0.5, "{keys:?}: {r:?} in {list:?}");
        (rows.first().copied().unwrap(), rows.len(), ui.selected.unwrap())
    };
    use Key::*;
    assert_eq!(go(&[Down, Down], false), (1, 1, 1));
    assert_eq!(go(&[Down, Down, Down], true), (1, 4, 4));
    assert_eq!(go(&[Up], true), (1, 3, 3));
    assert_eq!(go(&[Home], true), (0, 2, 0));
    assert_eq!(go(&[End], true), (1, 59, 59));
    assert_eq!(go(&[Up], false), (58, 1, 58));
    let (first, n, at) = go(&[PageUp], true);
    assert!(first == at && first + n == 59 && (5..20).contains(&n));
    ui.key(All, &mut acts);
    assert_eq!((ui.several.len(), ui.target), (60, ui.scroll));
    // First they are let go, then the search.
    (ui.shift, ui.control) = (false, false);
    ui.typed("s0");
    ui.key(All, &mut acts);
    assert_eq!((ui.several.len(), ui.typing), (10, false));
    ui.key(Escape, &mut acts);
    assert_eq!((ui.several.len(), ui.query.as_str(), ui.selected.is_some()), (0, "s0", true));
    ui.key(Escape, &mut acts);
    assert_eq!(ui.query, "");
    // Not in a list of albums.
    ui.show(View::Albums);
    ui.key(All, &mut acts);
    assert!(ui.several.is_empty() && !ui.has_bar());
}

#[test]
fn what_the_bar_does() {
    let mut ui = ui();
    let all = ui.places().list.h;
    click(&mut ui, 2, "");
    click(&mut ui, 4, "s");
    assert_eq!(ui.places().list.h, all - ROOM);
    assert!(matches!(&press(&mut ui, NEXT)[..], [Act::Queue(songs, true)] if titles(songs) == "s02 s03 s04"));
    assert!(matches!(&press(&mut ui, QUEUE)[..], [Act::Queue(songs, false)] if songs.len() == 3));
    assert_eq!(ui.several.len(), 3);
    // The menu stands above its button, and stays in the window.
    assert!(press(&mut ui, TO_LIST).is_empty());
    let menu = ui.menu_places(ui.menu.as_ref().unwrap()).0;
    let bar = ui.bar_spots.borrow()[0].1;
    assert!(menu.bottom() < bar.y + 8.0 && menu.y > 0.0, "{menu:?} {bar:?}");
    ui.key(Key::Escape, &mut vec![]);
    assert!(ui.menu.is_none() && ui.several.len() == 3);
    // Between the buttons nothing is hit, least of all a row or an end of the selection.
    paint(&mut ui, 1180);
    let p = (bar.x + 6.0, bar.y + 20.0);
    assert_eq!(ui.hit(p), Hit::BarRoom);
    ui.mouse_down(p, true, &mut vec![]);
    assert_eq!(ui.several.len(), 3);
    // On this computer nothing is deleted.
    assert!(ui.bar_spots.borrow().iter().all(|b| b.0 != OUT));
    assert!(press(&mut ui, NONE).is_empty() && ui.several.is_empty() && ui.selected == Some(4));
    paint(&mut ui, 1180);
    assert_ne!(ui.hit(middle(bar)), Hit::BarRoom);
}

#[test]
fn out_of_a_playlist_and_off_the_ipod() {
    let mut ui = ui();
    ui.show(View::Playlists);
    ui.key(Key::Down, &mut vec![]);
    ui.key(Key::Enter, &mut vec![]);
    assert!(matches!(ui.view, View::Playlist(_)) && ui.rows.len() == 4);
    click(&mut ui, 1, "");
    click(&mut ui, 2, "s");
    let is = |acts: &[Act]| matches!(acts, [Act::Change(None, Change::Remove((1, _), songs))] if songs.len() == 2 && (songs[0].0.title.as_str(), songs[0].1, songs[1].0.title.as_str(), songs[1].1) == ("s01", 0, "s03", 1));
    assert!(is(&press(&mut ui, OUT)));
    assert_eq!((ui.selected, ui.has_bar()), (Some(1), false));
    let mut acts = vec![];
    ui.choose_to(2, false);
    ui.key(Key::Delete, &mut acts);
    assert!(is(&acts));
    // They are out: what is at their place now.
    let songs = ui.here.tracks.clone();
    ui.set_lists(vec![List { pid: 1, name: "Drive".into(), songs: vec![songs[3].clone(), songs[4].clone()], ..List::default() }]);
    assert_eq!((ui.selected, ui.several.len()), (Some(1), 0));

    ui.show_ipod(0);
    ui.choose_all();
    assert_eq!(ui.several.len(), 6);
    assert!(press(&mut ui, OUT).is_empty() && ui.is_asking());
    ui.key(Key::Escape, &mut acts);
    // An iPod that may not be written to.
    let mut other = sample(Path::new("X:/"), 6);
    other.refuses = Some("no".into());
    ui.set_ipods(vec![Arc::new(other)]);
    paint(&mut ui, 1180);
    assert!(ui.has_bar() && ui.bar_spots.borrow().iter().all(|b| b.0 != OUT));
}

#[test]
fn the_menu_is_for_all_of_them() {
    let mut ui = ui();
    click(&mut ui, 2, "");
    click(&mut ui, 4, "s");
    let p = row(&ui, 3);
    ui.mouse_right(p);
    let texts = ui.menu_texts();
    assert_eq!(texts[..4], ["Play   (3)", "Play next   (3)", "Add to queue   (3)", "Add to playlist"].map(String::from));
    assert!(texts.iter().all(|t| !t.starts_with("Go to") && t != "Show in folder"), "{texts:?}");
    let mut acts = vec![];
    ui.key(Key::Down, &mut acts);
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Play(songs, 0)] if titles(songs) == "s02 s03 s04"));
    assert_eq!(ui.several.len(), 3);
    // Another one: it alone.
    let p = row(&ui, 6);
    ui.mouse_right(p);
    assert!(ui.menu_texts().contains(&"Play".into()) && ui.several.is_empty() && ui.selected == Some(6));
}

#[test]
fn they_stay_selected_when_the_list_changes() {
    let mut ui = ui();
    ui.typed("s1");
    ui.typing = false;
    click(&mut ui, 1, "");
    click(&mut ui, 3, "s");
    ui.query.clear();
    ui.refill(true);
    assert_eq!((ui.chosen_rows(), ui.selected), (vec![11, 12, 13], Some(13)));
    let mut songs: Vec<Arc<Track>> = ui.here.tracks.to_vec();
    songs.remove(12);
    songs.remove(0);
    ui.set_tracks(songs);
    assert_eq!((titles(&ui.chosen_songs()), ui.selected), ("s11 s13".into(), Some(11)));
    ui.set_tracks(vec![]);
    assert_eq!((ui.selected, ui.several.len()), (None, 0));
    paint(&mut ui, 1180);
}

#[test]
fn there_is_room_for_the_bar() {
    let mut ui = ui();
    ui.show_ipod(0);
    ui.choose_all();
    for (w, side) in [(860, false), (1010, false), (1010, true), (1180, false), (1180, true), (1920, true)] {
        (ui.size, ui.side) = ((w as f32, 720.0), side);
        paint(&mut ui, w);
        let l = ui.places();
        let spots: Vec<(u8, Rect)> = ui.bar_spots.borrow().clone();
        let all = spots[0].1;
        assert!(all.x >= l.card.x && all.right() <= l.card.right() && all.y >= l.list.bottom() && all.bottom() < l.card.bottom(), "{w}: {all:?} in {:?}", l.card);
        for pair in spots[1..].windows(2) {
            assert!(pair[0].1.right() < pair[1].1.x);
        }
        assert!(spots[1].1.x > all.x + 25.0 && spots.last().unwrap().1.right() < all.right());
        assert!([TO_LIST, NEXT, OUT, NONE].iter().all(|b| spots[1..].iter().any(|s: &(u8, Rect)| s.0 == *b)));
    }
}

#[test]
fn what_comes_after() {
    let mut ui = ui();
    // Sorted another way, it begins where the selected song is now.
    click(&mut ui, 3, "");
    ui.sort = (0, true);
    ui.refill(true);
    let at = ui.selected.unwrap();
    assert!(at > 3 && ui.anchor == Some(at));
    ui.choose_to(at - 2, false);
    assert_eq!(ui.several.len(), 3);
    ui.sort = (1, false);
    ui.refill(true);

    // The other copies of what was taken out aren't selected.
    let songs = ui.here.tracks.clone();
    let list = |all: &[usize]| vec![List { pid: 1, name: "Drive".into(), songs: all.iter().map(|i| songs[*i].clone()).collect(), ..List::default() }];
    ui.set_lists(list(&[1, 2, 3, 4, 1, 2]));
    ui.show(View::Playlists);
    ui.key(Key::Down, &mut vec![]);
    ui.key(Key::Enter, &mut vec![]);
    for (rows, now) in [(0..=1, vec![3, 4, 1, 2]), (0..=0, vec![4, 1, 2])] {
        click(&mut ui, *rows.start(), "");
        click(&mut ui, *rows.end(), "s");
        let mut acts = vec![];
        ui.key(Key::Delete, &mut acts);
        assert!(matches!(&acts[..], [Act::Change(..)]) && !ui.has_bar());
        ui.set_lists(list(&now));
        assert_eq!((ui.selected, ui.several.len()), (Some(0), 0));
    }
    // The same by the menu.
    ui.set_lists(list(&[1, 3, 4, 1]));
    let p = row(&ui, 0);
    ui.mouse_right(p);
    let at = ui.menu_texts().iter().position(|t| t == "Remove from this playlist").unwrap();
    let mut acts = vec![];
    for _ in 0..at {
        ui.key(Key::Down, &mut acts);
    }
    ui.key(Key::Down, &mut acts);
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Remove(_, songs))] if songs[0].1 == 0));
    ui.set_lists(list(&[3, 4, 1]));
    assert_eq!(ui.selected, Some(0));
    // The last ones of the list.
    ui.set_lists(list(&[1, 2, 3, 1]));
    ui.choose(Some(3));
    ui.key(Key::Delete, &mut vec![]);
    ui.set_lists(list(&[1, 2, 3]));
    assert_eq!(ui.selected, Some(2));
}

#[test]
fn the_list_comes_back_when_the_bar_goes() {
    let mut ui = ui();
    let step = |ui: &mut Ui, ms: u64| { for _ in 0..ms / 10 { ui.step(ui.motion.clock + Duration::from_millis(10)); } };
    ui.set_tracks((0..60).map(|i| Arc::new(Track::named(&format!("s{i:02}"), "Mono", "Late"))).collect());
    let most = ui.most_scroll();
    for with_mouse in [false, true] {
        ui.choose_all();
        ui.target = ui.most_scroll();
        step(&mut ui, 600);
        assert_eq!(ui.scroll, most + ROOM);
        if with_mouse {
            let l = ui.places();
            let p = row(&ui, ui.seen(l.list).start + 4);
            ui.mouse_moved(p, &mut vec![]);
            ui.mouse_down(p, false, &mut vec![]);
            ui.mouse_up(p, &mut vec![]);
            // The second half of a double click is for the same row.
            step(&mut ui, 400);
            assert!(!ui.has_bar() && ui.scroll == most + ROOM && ui.hit(p) == Hit::Row(ui.selected.unwrap()));
            // Also if the list has changed meanwhile, above it.
            let (is, mut acts) = (titles(&ui.chosen_songs()), vec![]);
            let before = ui.here.tracks.clone();
            ui.set_tracks([Arc::new(Track::named("a", "Abba", "A"))].into_iter().chain(before.iter().cloned()).collect());
            ui.mouse_down(p, true, &mut acts);
            assert!(matches!(&acts[..], [Act::Play(songs, i)] if songs[*i].title == is));
            ui.mouse_up(p, &mut acts);
            ui.set_tracks(before);
        } else {
            ui.key(Key::Escape, &mut vec![]);
        }
        step(&mut ui, 900);
        assert_eq!((ui.scroll, ui.target), (most, most));
    }
}
