use super::*;
use crate::ipod::tests::sample;

fn sized(size: (f32, f32), scale: f32, ipods: usize) -> Ui {
    let mut ui = Ui::new(scale, size, (1, false));
    ui.look = Look::of(Style::Classic, "", "");
    ui.set_tracks((0..90).map(|i| Arc::new(Track::named(&format!("s{i:02}"), ["Mono", "Verges"][i % 2], ["Static", "Late", "Drive"][i % 3]))).collect());
    ui.set_ipods((0..ipods).map(|i| Arc::new(sample(Path::new(["X:/", "Y:/"][i]), 6))).collect());
    paint(&mut ui);
    ui
}

fn ui() -> Ui {
    sized((1180.0, 720.0), 1.0, 0)
}

fn paint(ui: &mut Ui) -> Vec<u8> {
    let (w, h) = (ui.size.0 as u32, ui.size.1 as u32);
    let (mut pixels, mut text) = (vec![0u8; (w * h * 4) as usize], crate::text::Text::new());
    ui.paint(&mut Canvas::new(&mut pixels, w, h, &mut text).unwrap());
    pixels
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn click(ui: &mut Ui, p: (f32, f32)) -> Vec<Act> {
    let mut acts = vec![];
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

/// Click on the item of the open menu that begins so.
fn choose(ui: &mut Ui, text: &str) -> Vec<Act> {
    let i = ui.menu_texts().iter().position(|i| i.split('\t').next() == Some(text)).unwrap_or_else(|| panic!("{text} in {:?}", ui.menu_texts()));
    let r = ui.menu_places(ui.menu.as_ref().unwrap()).1[i];
    click(ui, (r.x + 30.0, r.y + 8.0))
}

fn top(ui: &Ui) -> Option<u8> {
    ui.menu.as_ref().and_then(|m| m.top)
}

#[test]
fn all_has_its_place() {
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        for (w, h) in [(860.0, 480.0), (1199.0, 593.0), (1920.0, 1040.0)] {
            for ipods in 0..3 {
                let ui = sized(((w * scale).round(), (h * scale).round()), scale, ipods);
                let what = format!("{w} {h} {scale} {ipods}");
                let whole = Rect::new(0.0, 0.0, ui.size.0, ui.size.1);
                let is_in = |r: &Rect, all: &Rect| r.x >= all.x && r.y >= all.y && r.right() <= all.right() + 0.5 && r.bottom() <= all.bottom() + 0.5;
                let (l, status, strip) = (ui.places(), ui.status(), ui.old_strip());
                assert!(ui.above() == strip.bottom() && l.rail.y >= ui.above() && l.rail.bottom() <= status.y && l.card.bottom() <= status.y, "{what}: {:?} {status:?}", l.card);
                assert!(is_in(&status, &whole) && is_in(&strip, &whole) && l.list.w > 300.0 * scale && l.list.h > 120.0 * scale, "{what}: {:?}", l.list);
                // The rail from top to bottom.
                let t = ui.tree(l.rail);
                let rows: Vec<Rect> = t.nav.iter().chain(&t.ipods).copied().collect();
                assert!(rows.windows(2).all(|p| p[0].bottom() <= p[1].y) && rows.iter().all(|r| is_in(r, &t.all)) && t.ipods.len() == ipods, "{what}: {:?} {rows:?}", t.all);
                let down: Vec<Rect> = [t.search, t.all].into_iter().chain(t.cover).chain([t.rescan]).collect();
                assert!(down.windows(2).all(|p| p[0].bottom() < p[1].y) && down.iter().all(|r| is_in(r, &l.rail)) && t.rescan.right() < t.folder.x && t.folder.right() <= l.rail.right(), "{what}: {down:?}");
                assert!(t.cover.is_none_or(|c| c.w == c.h));
                // The title: its buttons don't touch the menus.
                let buttons = ui.title_buttons();
                assert!(buttons.windows(2).all(|p| p[0].1.right() <= p[1].1.x) && buttons.iter().all(|b| b.1.bottom() <= ui.tops[0].y), "{what}: {buttons:?}");
                assert!(ui.tops.windows(2).all(|p| p[0].right() <= p[1].x) && ui.tops.iter().all(|r| r.w > 0.0 && r.bottom() <= strip.y), "{what}: {:?}", ui.tops);
                // A scrollbar has room for its two arrows, and its handle keeps between them.
                let track = ui.track(l.list);
                let handle = ui.handle(l.list).expect("90 songs are more than fit");
                assert!(is_in(&handle, &Rect::new(l.list.right(), track.y, BAR * scale + 1.0, track.h)) && handle.h >= 8.0 * scale, "{what}: {handle:?} {track:?}");
            }
        }
    }
}

#[test]
fn the_menus_open_and_change() {
    let mut ui = ui();
    let (file, view) = (middle(ui.tops[0]), middle(ui.tops[2]));
    assert!(click(&mut ui, file).is_empty() && top(&ui) == Some(0));
    // Over another name that one opens, and beside them nothing changes.
    ui.mouse_moved(middle(ui.tops[2]), &mut vec![]);
    assert!(top(&ui) == Some(2) && ui.menu_texts().iter().any(|t| t == "Albums"));
    ui.mouse_moved((900.0, ui.tops[0].y + 5.0), &mut vec![]);
    assert_eq!(top(&ui), Some(2));
    paint(&mut ui);
    // A second click on its name closes it.
    click(&mut ui, view);
    assert!(ui.menu.is_none());
    // Keys: Alt with a letter, then left and right, all around.
    assert!(ui.open_by_letter("f") && top(&ui) == Some(0) && !ui.open_by_letter("q"));
    let mut acts = vec![];
    ui.key(Key::Left, &mut acts);
    assert_eq!(top(&ui), Some(4));
    ui.key(Key::Right, &mut acts);
    ui.key(Key::Right, &mut acts);
    assert_eq!(top(&ui), Some(1));
    ui.key(Key::Escape, &mut acts);
    assert!(ui.menu.is_none() && acts.is_empty());
    // None of it while something asks, and in the other looks there are none.
    ui.open_prefs();
    assert!(!ui.open_by_letter("f") && ui.top_at(middle(ui.tops[0])).is_none());
    ui.prefs = None;
    ui.look = Look::of(Style::Modern, "", "");
    assert!(!ui.open_by_letter("f") && ui.top_at(middle(ui.tops[0])).is_none() && !ui.is_grip((ui.size.0 - 4.0, ui.size.1 - 4.0)));
}

#[test]
fn what_the_menus_do() {
    let mut ui = ui();
    let open = |ui: &mut Ui, letter: &str, item: &str| {
        assert!(ui.open_by_letter(letter));
        choose(ui, item)
    };
    open(&mut ui, "v", "Albums");
    assert!(ui.view == View::Albums && ui.menu.is_none());
    open(&mut ui, "v", "Cover Flow");
    assert!(ui.has_flow());
    open(&mut ui, "v", "Cover Flow");
    assert!(!ui.has_flow());
    open(&mut ui, "v", "All songs");
    // What is marked is a row of the list, so F2 and Delete are for that.
    assert_eq!(ui.selected, None);
    open(&mut ui, "e", "Select all");
    assert_eq!(ui.several.len(), 90);
    open(&mut ui, "e", "Search");
    assert!(ui.typing);
    open(&mut ui, "h", "Keys");
    assert_eq!(ui.prefs, Some(prefs::HELP));
    let cross = ui.sheet().close;
    click(&mut ui, middle(cross));
    assert_eq!(ui.prefs, None);
    open(&mut ui, "h", "About Mixtape");
    assert_eq!(ui.prefs, Some(prefs::ABOUT));
    ui.prefs = None;
    assert!(matches!(open(&mut ui, "f", "Exit")[..], [Act::Close]));
    assert!(matches!(open(&mut ui, "p", "Shuffle")[..], [Act::Shuffle]));
}

#[test]
fn the_scrollbar_has_arrows() {
    let mut ui = ui();
    let list = ui.places().list;
    let (up, down) = ((list.right() + 8.0, list.y + 8.0), (list.right() + 8.0, list.bottom() - 8.0));
    assert_eq!((ui.hit(up), ui.hit(down)), (Hit::Scrollbar, Hit::Scrollbar));
    click(&mut ui, down);
    click(&mut ui, down);
    assert_eq!(ui.target, 2.0 * ui.row_height());
    click(&mut ui, up);
    assert_eq!(ui.target, ui.row_height());
    (0..3).for_each(|_| drop(click(&mut ui, up)));
    assert_eq!(ui.target, 0.0);
    // The handle goes with the mouse, down to the end.
    let handle = ui.handle(list).unwrap();
    let mut acts = vec![];
    ui.mouse_down(middle(handle), false, &mut acts);
    ui.mouse_moved((handle.x + 4.0, list.bottom() + 90.0), &mut acts);
    ui.mouse_up((handle.x + 4.0, list.bottom() + 90.0), &mut acts);
    assert_eq!(ui.scroll, ui.most_scroll());
    assert_eq!(ui.handle(list).unwrap().bottom(), ui.track(list).bottom());
}

#[test]
fn a_question_has_a_title_with_a_cross() {
    let mut ui = sized((1180.0, 720.0), 1.0, 1);
    ui.look_at(crate::care::Care::Notes, &mut vec![]);
    paint(&mut ui);
    ui.dialog = None;
    // The rename of a playlist can be left by it, too.
    ui.typed("s01");
    ui.key(Key::Escape, &mut vec![]);
    ui.open_by_letter("v");
    choose(&mut ui, "Playlists");
    let new = middle(ui.places().new_list.expect("the button for a new one"));
    click(&mut ui, new);
    if ui.menu.is_some() {
        ui.first_item();
        ui.key(Key::Enter, &mut vec![]);
    }
    assert!(ui.dialog.is_some());
    paint(&mut ui);
    let all = ui.spots(ui.dialog.as_ref().unwrap()).all;
    let cross = ui.close_box(all);
    assert!(cross.w > 0.0 && cross.right() < all.right() && cross.y > all.y);
    click(&mut ui, middle(cross));
    assert!(ui.dialog.is_none());
}

#[test]
fn words_as_they_were_written_then() {
    assert_eq!(["THIS IPOD", "IPODS", "NEW ON THIS COMPUTER", "Already so", "ÚJ A GÉPEDEN", "ÉRTÉKELÉS"].map(quiet), ["This iPod", "iPods", "New on this computer", "Already so", "Új a gépeden", "Értékelés"]);
    assert_eq!((letter("&File"), letter("E&xit"), letter("None")), (("File".into(), Some(0)), ("Exit".into(), Some(1)), ("None".into(), None)));
}

#[test]
fn letters_are_as_wide_as_they_are_drawn() {
    let mut text = crate::text::Text::new();
    for size in [11, 12, 13, 14, 16, 18, 20, 24, 27, 30, 40] {
        for weight in [Weight::Regular, Weight::Semibold] {
            let font = Font(size, weight, crate::text::Face::Pixel);
            for words in ["Árvíztűrő tükörfúrógép", "雨の音 II", "“New list” makes one…", "← → ↑ ↓", "Žluťoučký kůň", "plain", "Late nights… and „Kék” 🎵 mornings"] {
                let wide = text.width(font, words);
                let stops = text.stops(font, words);
                let mask = text.mask(font, words, 2000);
                let last = (0..mask.width).rev().find(|x| (0..mask.height).any(|y| mask.cover[y * mask.width + x] != [0; 3]));
                assert!(last.is_some_and(|x| x as i32 <= wide + 1 && x as i32 >= wide - size), "{size} {words}: {last:?} of {wide}");
                assert!(stops.len() == words.chars().count() + 1 && stops.is_sorted(), "{size} {words}: {stops:?}");
                assert!((stops[stops.len() - 1] - wide as f32).abs() <= 1.0, "{size} {words}: {stops:?} of {wide}");
            }
        }
    }
}

#[test]
fn captions_are_pressed_where_they_are_seen() {
    let mut ui = ui();
    let l = ui.places();
    let heads = ui.heads(&l);
    assert!(heads.len() >= 4 && heads[0].1.x == l.captions.x && heads.windows(2).all(|p| p[0].1.right() == p[1].1.x));
    for (i, r) in &heads {
        for x in [r.x + 1.0, r.right() - 1.0] {
            assert_eq!(ui.hit((x, r.y + 5.0)), Hit::Column(*i as u8), "{x} in {r:?}");
        }
    }
    let last = heads[heads.len() - 1].1;
    assert_eq!(ui.hit((last.right() + 3.0, last.y + 5.0)), Hit::None);
    click(&mut ui, (heads[1].1.x + 2.0, last.y + 5.0));
    assert_eq!(ui.sort.0, heads[1].0 as u8);
}

#[test]
fn only_what_can_be_done_is_offered() {
    let mut ui = sized((1180.0, 720.0), 1.0, 1);
    let offered = |ui: &mut Ui| {
        assert!(ui.open_by_letter("e"));
        let texts = ui.menu_texts();
        ui.menu = None;
        ["Edit…", "Delete…"].map(|t| texts.iter().any(|i| i.split('\t').next() == Some(t)))
    };
    // Songs of this computer are neither edited nor deleted here, and its albums aren't.
    assert_eq!(offered(&mut ui), [false, false]);
    ui.choose(Some(3));
    assert_eq!(offered(&mut ui), [false, false]);
    let mut acts = vec![];
    ui.click(Hit::Nav(2), (0.0, 0.0), false, &mut acts);
    ui.selected = Some(0);
    assert_eq!(offered(&mut ui), [false, false]);
    // Those of an iPod are.
    ui.click(Hit::Ipod(0), (0.0, 0.0), false, &mut acts);
    let songs = ui.places().tabs.len();
    for tab in 0..songs {
        ui.click(Hit::Tab(tab as u8), (0.0, 0.0), false, &mut acts);
        if matches!(ui.view, View::Songs | View::Albums | View::Artists) {
            assert_eq!(offered(&mut ui), [false, false], "nothing is selected on {:?}", ui.view);
            ui.selected = Some(0);
            assert_eq!(offered(&mut ui), [true, true], "{:?}", ui.view);
            ui.edit();
            assert!(ui.dialog.take().is_some(), "{:?}", ui.view);
        }
    }
}

#[test]
fn a_tip_comes_without_motion() {
    let mut ui = ui();
    ui.set_motion(true);
    assert!(ui.motion.calm);
    let gear = middle(ui.strip().tool(Hit::Settings));
    ui.mouse_moved(gear, &mut vec![]);
    let now = Instant::now();
    let (_, again) = ui.step(now);
    assert!(again.is_some() && !ui.is_tipped());
    let (dirty, _) = ui.step(now + again.unwrap());
    assert!(dirty == Dirty::All && ui.is_tipped());
    assert_eq!(ui.step(now + again.unwrap() * 2).0, Dirty::No);
}
