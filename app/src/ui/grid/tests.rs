use super::*;
use crate::ipod::tests::sample;

const MS: Duration = Duration::from_millis(1);

/// Sixty albums of twenty artists, and two songs that say nothing.
fn ui(size: (f32, f32), scale: f32) -> Ui {
    let mut ui = Ui::new(scale, size, (1, false));
    ui.cards = true;
    let mut all: Vec<_> = (0..120).map(|i| Arc::new(Track::named(&format!("s{i:03}"), &format!("Artist {:02}", i / 6), &format!("Album {:02}", i / 2)))).collect();
    all.extend(["x", "y"].map(|t| Arc::new(Track::named(t, "", ""))));
    ui.set_tracks(all);
    ui.show(View::Albums);
    ui
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn card(ui: &Ui, i: usize) -> (f32, f32) {
    middle(ui.card(ui.places().list, i))
}

fn click(ui: &mut Ui, p: (f32, f32)) -> Vec<Act> {
    let mut acts = vec![];
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn names(ui: &Ui) -> Vec<&str> {
    match &ui.rows {
        Rows::Songs(s) => s.iter().map(|t| t.title.as_str()).collect(),
        Rows::Groups(g) => g.iter().map(|g| g.name.as_str()).collect(),
        _ => vec![],
    }
}

#[test]
fn cards_fill_the_width() {
    for (w, h, scale) in [(860.0, 480.0, 1.0), (1010.0, 600.0, 1.0), (1180.0, 720.0, 1.0), (1920.0, 1040.0, 1.0), (1720.0, 960.0, 1.5), (3840.0, 2100.0, 2.0)] {
        let mut ui = ui((w, h), scale);
        for side in [false, true] {
            ui.side = side;
            let list = ui.places().list;
            let (g, n) = (ui.grid(list), ui.rows.len());
            assert!((110.0..156.0).contains(&(g.cover / scale)), "{w} {scale}: {}", g.cover);
            for i in 0..n {
                let r = ui.card(list, i);
                assert!(r.x >= list.x + 5.0 * scale && r.right() <= list.right() - 5.0 * scale + 1.0, "{w} {scale}: {r:?} in {list:?}");
                assert!(i % g.columns == 0 || ui.card(list, i - 1).right() < r.x);
                assert!(i < g.columns || ui.card(list, i - g.columns).bottom() < r.y);
                assert_eq!(ui.card_at(list, middle(r)), Some(i));
                assert_eq!(ui.card_at(list, (r.right() + 3.0 * scale, r.y + 5.0)), None);
            }
            // The last one can be seen whole, and those that can be seen are painted.
            ui.scroll = ui.most_scroll();
            assert!(ui.card(list, n - 1).bottom() <= list.bottom());
            for scroll in [0.0, 100.0, 333.0, ui.most_scroll()] {
                ui.scroll = scroll;
                let seen = ui.seen(list);
                assert!((0..n).all(|i| seen.contains(&i) || { let r = ui.card(list, i); r.bottom() < list.y || r.y >= list.bottom() }), "{w} {scale} {scroll}");
            }
            ui.scroll = 0.0;
        }
    }
}

#[test]
fn a_click_opens_and_the_way_back_is_the_same_place() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    // Those that name no album are at the end, and don't count.
    assert_eq!((names(&ui).len(), *names(&ui).last().unwrap(), ui.here.counts), (61, NO_ALBUM, [122, 60, 20]));
    ui.wheel(-5.0, &mut vec![]);
    ui.scroll = ui.target;
    let before = ui.scroll;
    assert!(before > 300.0);
    let list = ui.places().list;
    let i = ui.seen(list).find(|i| { let r = ui.card(list, *i); r.y > list.y && r.bottom() < list.bottom() }).unwrap();
    let p = card(&ui, i);
    // Let go somewhere else: nothing.
    let mut acts = vec![];
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_moved((p.0 + 200.0, p.1), &mut acts);
    ui.mouse_up((p.0 + 200.0, p.1), &mut acts);
    assert_eq!(ui.view, View::Albums);
    let name = names(&ui)[i].to_string();
    assert!(click(&mut ui, p).is_empty() && names(&ui).len() == 2 && matches!(&ui.view, View::Album(_)) && ui.is_inside());
    assert!(ui.faces()[0].2 == name);
    let back = middle(ui.places().back.unwrap());
    click(&mut ui, back);
    assert_eq!((&ui.view, ui.selected, ui.scroll, ui.keyed), (&View::Albums, Some(i), before, false));
    // Out of a search all of them are there again, and the one that was opened can be seen.
    ui.typed("album 41");
    assert_eq!(names(&ui), ["Album 41"]);
    let p = card(&ui, 0);
    click(&mut ui, p);
    ui.key(Key::Backspace, &mut acts);
    assert!(ui.selected == Some(41) && names(&ui).len() == 61 && ui.seen(list).contains(&41));

    ui.key(Key::End, &mut acts);
    ui.key(Key::Enter, &mut acts);
    assert_eq!((names(&ui), &ui.view), (vec!["x", "y"], &View::Album(String::new())));
    ui.show(View::Artists);
    assert_eq!((names(&ui).len(), *names(&ui).last().unwrap()), (21, NO_ARTIST));
    ui.key(Key::End, &mut acts);
    ui.key(Key::Enter, &mut acts);
    assert_eq!(names(&ui).len(), 2);
    assert!(acts.is_empty());
}

#[test]
fn the_arrows_go_from_card_to_card() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    let columns = ui.grid(ui.places().list).columns;
    let mut go = |keys: &[Key]| {
        let mut acts = vec![];
        keys.iter().for_each(|k| ui.key(*k, &mut acts));
        assert!(acts.is_empty());
        (ui.selected.unwrap(), ui.keyed)
    };
    use Key::*;
    assert_eq!(columns, 6);
    assert_eq!(go(&[Down]), (0, true));
    assert_eq!(go(&[Right, Right, Down]), (8, true));
    assert_eq!(go(&[Left, Up, Up, Up]), (1, true));
    assert_eq!(go(&[End]).0, 60);
    assert_eq!(go(&[Down, Right, Left]).0, 59);
    assert_eq!(go(&[Down]).0, 60); // the last row has only one
    assert_eq!(go(&[Up, Home, PageDown]).0, 12);
    // What was come to can always be seen whole.
    for key in [End, PageUp, Up, PageUp, Home, Down, PageDown, PageDown, PageDown] {
        ui.key(key, &mut vec![]);
        ui.scroll = ui.target;
        let (list, i) = (ui.places().list, ui.selected.unwrap());
        let r = ui.card(list, i);
        assert!(r.y >= list.y && r.bottom() <= list.bottom(), "{key:?}: {r:?}");
    }
}

#[test]
fn covers_or_rows() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    ui.key(Key::End, &mut vec![]);
    ui.scroll = ui.target;
    let list = ui.places().list;
    let first = ui.seen(list).start;
    let look = middle(ui.places().look.unwrap());
    assert!(matches!(click(&mut ui, look)[..], [Act::Look]) && !ui.is_grid());
    let list = ui.places().list;
    assert!(list.y > ui.places().captions.y && ui.seen(list).contains(&first) && ui.scroll <= ui.most_scroll());
    // There a double click opens, as in every list.
    let p = middle(ui.spot(list, ui.seen(list).start + 1));
    click(&mut ui, p);
    assert_eq!(ui.view, View::Albums);
    ui.mouse_down(p, true, &mut vec![]);
    assert!(ui.is_inside());
}

#[test]
fn an_ipod_has_them_too() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6))]);
    ui.show_ipod(0);
    ui.open_tab(1);
    assert!(ui.is_grid() && ui.places().list.y > ui.places().tabs[0].bottom());
    let p = card(&ui, 0);
    ui.mouse_right(p);
    assert!(ui.menu_texts().contains(&"Open".to_string()) && ui.selected == Some(0));
    ui.close_menu();
    click(&mut ui, p);
    assert!(ui.is_inside() && ui.on == Some(0));
}

#[test]
fn what_moves() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    ui.set_motion(true);
    let step = |ui: &mut Ui, ms: u32| (0..ms.div_ceil(8)).for_each(|_| { ui.step(ui.motion.clock + MS * 8); });
    let paint = |ui: &mut Ui| {
        let (mut pixels, mut text) = (vec![0u8; 1180 * 720 * 4], crate::text::Text::new());
        ui.paint(&mut Canvas::new(&mut pixels, 1180, 720, &mut text).unwrap());
    };
    step(&mut ui, 8);
    paint(&mut ui);
    // Every cover that is seen is wanted once; then they are there.
    let wishes = ui.missing();
    assert!(wishes.len() >= 24 && wishes.iter().all(|w| w.key.1 == 160 && w.radius == 0.0));
    wishes.into_iter().for_each(|w| ui.set_thumb(w.key, tile(160, Shape::Round, 0.0, rgb(42, 130, 246), WHITE, 0.0)));
    step(&mut ui, 300);
    paint(&mut ui);
    assert!(ui.missing().is_empty());
    let p = card(&ui, 7);
    ui.mouse_moved(p, &mut vec![]);
    step(&mut ui, 40);
    let lift = ui.warm(Hit::Row(7));
    assert!((0.1..0.999).contains(&lift) && ui.warm(Hit::Row(8)) == 0.0);
    // The list moves under the mouse: another card is under it.
    ui.wheel(-3.0, &mut vec![]);
    step(&mut ui, 600);
    assert!(ui.scroll > 200.0 && ui.hover != Hit::Row(7), "{:?}", ui.hover);
    ui.wheel(9.0, &mut vec![]);
    step(&mut ui, 900);
    click(&mut ui, p);
    ui.step(ui.motion.clock + MS);
    paint(&mut ui);
    assert!(ui.motion.moves(Thing::Fly) && ui.flies.as_ref().is_some_and(|f| f.from.w == ui.grid(ui.places().list).cover));
    step(&mut ui, 400);
    paint(&mut ui);
    assert!(ui.flies.is_none() && !ui.motion.moves(Thing::Page) && matches!(ui.view, View::Album(_)));
}

#[test]
fn names_on_tiles() {
    assert_eq!(["Paper Boats", "1984", "1984 (Remastered)", "the verges and more", "“Ősz”", "Őszi", "???", "", "R 2"].map(letters), ["PB", "19", "19", "TV", "Ő", "Ő", "", "", "R2"]);
    assert!((0..120).all(|i| { let (a, b) = colors(rgb(42, 130, 246), i); a != b && a.2 > 40 }) && hsv(0.0, 1.0, 1.0) == rgb(255, 0, 0) && hsv(120.0, 1.0, 1.0) == rgb(0, 255, 0) && hsv(210.0, 0.0, 1.0) == WHITE);
}

#[test]
fn another_width_shows_the_same_albums() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    let first = |ui: &Ui| { let list = ui.places().list; (0..ui.rows.len()).find(|i| ui.card(list, *i).bottom() > list.y).unwrap() };
    let step = |ui: &mut Ui, ms: u32| (0..ms.div_ceil(8)).for_each(|_| { ui.step(ui.motion.clock + MS * 8); });
    ui.set_motion(true);
    ui.scroll = 14.0 + 3.0 * ui.grid(ui.places().list).down + 20.0;
    ui.target = ui.scroll;
    step(&mut ui, 8);
    let (was, scroll) = (first(&ui), ui.scroll);
    assert_eq!(was, 18);
    for (size, side) in [((900.0, 480.0), false), ((1500.0, 480.0), false), ((1180.0, 480.0), true), ((1180.0, 720.0), false)] {
        ui.size = size;
        ui.settle();
        if ui.side != side {
            let queue = middle(ui.strip().tools.iter().find(|t| t.0 == Hit::Queue).unwrap().1);
            click(&mut ui, queue);
            assert_eq!(ui.side, side);
        }
        for _ in 0..40 {
            step(&mut ui, 8);
            assert!(i32::abs_diff(first(&ui) as i32, was as i32) < 9);
            let (list, i) = (ui.places().list, first(&ui));
            assert!(i <= was && was < i + ui.grid(list).columns, "{size:?} {side}: {i}");
        }
        assert!(ui.scroll <= ui.most_scroll() && ui.target == ui.scroll);
    }
    assert_eq!((first(&ui), ui.scroll), (was, scroll));
    // On a screen with another scale as well; and rows.
    ui.set_scale(1.5);
    ui.set_scale(1.0);
    assert_eq!((first(&ui), ui.scroll), (was, scroll));
    ui.show(View::Songs);
    (ui.scroll, ui.target) = (280.0, 280.0);
    ui.set_scale(1.5);
    assert_eq!(ui.scroll, 420.0);
    ui.set_scale(1.0);
    ui.show(View::Albums);
    // At the very end there is less to go by, but it is never empty.
    ui.scroll = ui.most_scroll();
    ui.target = ui.scroll;
    step(&mut ui, 8);
    ui.size = (1900.0, 1000.0);
    ui.settle();
    assert!(ui.scroll <= ui.most_scroll() && !ui.seen(ui.places().list).is_empty());
}

#[test]
fn keys_and_the_way_back() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    ui.set_motion(true);
    // The menu is beside its card.
    for _ in 0..5 {
        ui.key(Key::Down, &mut vec![]);
    }
    ui.key(Key::Right, &mut vec![]);
    ui.key(Key::Menu, &mut vec![]);
    let (r, all) = (ui.card(ui.places().list, ui.selected.unwrap()), ui.menu_places(ui.menu.as_ref().unwrap()).0);
    assert!(all.x > r.x && all.x < r.right() && all.y < r.bottom() && all.bottom() > r.y, "{all:?} beside {r:?}");
    ui.close_menu();
    ui.key(Key::Home, &mut vec![]);
    for _ in 0..100 {
        ui.step(ui.motion.clock + MS * 8);
    }
    // Back before the cover has arrived: it doesn't fly again. What is lifted is what is under the mouse.
    let wishes = { let (mut pixels, mut text) = (vec![0u8; 1180 * 720 * 4], crate::text::Text::new()); ui.paint(&mut Canvas::new(&mut pixels, 1180, 720, &mut text).unwrap()); ui.missing() };
    wishes.into_iter().for_each(|w| ui.set_thumb(w.key, tile(160, Shape::Round, 0.0, rgb(42, 130, 246), WHITE, 0.0)));
    let p = card(&ui, 1);
    click(&mut ui, p);
    ui.step(ui.motion.clock + MS * 40);
    assert_eq!((ui.is_inside(), ui.flies.is_some(), ui.hover), (true, true, Hit::None));
    ui.key(Key::Escape, &mut vec![]);
    assert!(ui.flies.is_none() && ui.hover == Hit::Row(1));
}
