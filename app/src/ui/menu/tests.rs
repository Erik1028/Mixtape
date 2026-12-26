use super::*;
use crate::ipod::tests::sample;

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let song = |t: &str, a: &str, l: &str| Arc::new(Track::named(t, a, l));
    let mut all = vec![song("Exit", "Verges", "Drive"), song("Neon", "Verges", "Drive"), song("Rain", "Verges", "Late"), song("Alone", "Zárvíz", "")];
    all.extend((0..60).map(|i| song(&format!("s{i:02}"), "Mono", "Static")));
    ui.set_tracks(all);
    (ui.can_convert, ui.has_folder) = (true, true);
    ui
}

fn row(ui: &Ui, i: usize) -> (f32, f32) {
    let l = ui.places().list;
    (l.x + 100.0, l.y + ui.row_height() * (i as f32 + 0.5) - ui.scroll)
}

fn texts(ui: &Ui) -> Vec<String> {
    ui.menu.as_ref().map_or(vec![], |m| m.items.iter().map(|i| format!("{}{}", if i.on { "" } else { "-" }, i.text)).collect())
}

fn title(ui: &Ui, i: usize) -> &str {
    if let Rows::Songs(s) = &ui.rows { &s[i].title } else { panic!("no songs") }
}

/// Click on the item with this text.
fn choose(ui: &mut Ui, text: &str) -> Vec<Act> {
    let menu = ui.menu.as_ref().expect("a menu");
    let i = menu.items.iter().position(|i| i.text == text).unwrap_or_else(|| panic!("{text} in {:?}", texts(ui)));
    let r = ui.menu_places(menu).1[i];
    let mut acts = vec![];
    ui.mouse_down((r.x + 30.0, r.y + 10.0), false, &mut acts);
    assert!(ui.menu.is_none());
    acts
}

#[test]
fn for_a_song() {
    let mut ui = ui();
    let p = row(&ui, 2);
    assert_eq!((title(&ui, 0), title(&ui, 2)), ("s00", "s02"));
    ui.mouse_right(p);
    assert_eq!((texts(&ui), ui.selected), (["Play", "Play next", "Add to queue", "Go to album", "Go to artist", "Show in folder"].map(String::from).to_vec(), Some(2)));
    // As a double click: the list goes on after it.
    assert!(matches!(&choose(&mut ui, "Play")[..], [Act::Play(songs, 2)] if songs.len() == 64 && songs[2].title == "s02"));
    ui.mouse_right(p);
    assert!(matches!(&choose(&mut ui, "Play next")[..], [Act::Queue(songs, true)] if songs.len() == 1 && songs[0].title == "s02"));
    ui.mouse_right(p);
    assert!(matches!(&choose(&mut ui, "Add to queue")[..], [Act::Queue(songs, false)] if songs.len() == 1));
    ui.mouse_right(p);
    assert!(matches!(&choose(&mut ui, "Show in folder")[..], [Act::Reveal(path)] if path.ends_with("s02.flac")));

    // To the album, where there is no use in going there again; the way back is as always.
    ui.typed("s02");
    ui.mouse_right(row(&ui, 0));
    assert!(choose(&mut ui, "Go to album").is_empty());
    assert_eq!((ui.rows.len(), ui.selected, ui.query.as_str(), ui.is_inside()), (60, Some(2), "", true));
    ui.mouse_right(row(&ui, 2));
    assert!(!texts(&ui).contains(&"Go to album".into()));
    choose(&mut ui, "Go to artist");
    assert!(matches!(ui.view, View::Artist(_)) && ui.selected == Some(2));
    // One without an album.
    ui.show(View::Songs);
    let i = (0..64).find(|i| title(&ui, *i) == "Alone").unwrap();
    ui.key(Key::End, &mut vec![]);
    ui.scroll = ui.target;
    let p = row(&ui, i);
    ui.mouse_right(p);
    assert!(!texts(&ui).contains(&"Go to album".into()) && texts(&ui).contains(&"Go to artist".into()));
}

#[test]
fn while_it_is_open_nothing_else_is_pressed() {
    let mut ui = ui();
    let mut acts = vec![];
    ui.mouse_right(row(&ui, 1));
    let play = ui.places().play_all;
    // Beside it: it closes, that is all.
    ui.mouse_down((play.x + 5.0, play.y + 5.0), false, &mut acts);
    assert!(acts.is_empty() && ui.menu.is_none() && ui.hover == Hit::PlayAll);
    ui.mouse_right(row(&ui, 1));
    ui.typed("x");
    ui.wheel(-3.0, &mut acts);
    assert!(ui.query.is_empty() && ui.target == 0.0 && ui.menu.is_some());
    // On its edge and with the right button on it: it stays. On another row: it is for that one.
    let all = ui.menu_places(ui.menu.as_ref().unwrap()).0;
    ui.mouse_down((all.x + 2.0, all.y + 2.0), false, &mut acts);
    ui.mouse_right((all.x + 40.0, all.y + 20.0));
    assert!(ui.selected == Some(1) && ui.menu.is_some());
    let other = (0..20).map(|i| row(&ui, i)).find(|p| !all.has(*p) && p.1 > all.bottom()).unwrap();
    ui.mouse_right(other);
    assert!(ui.selected.is_some_and(|i| i > 1) && ui.menu.is_some());
    assert!(ui.close_menu() && !ui.close_menu());
    // Nothing under the mouse, nothing to choose from; and not over a question or the panel for the sound.
    ui.mouse_right((ui.places().rail.x + 3.0, ui.places().rescan.y - 20.0));
    assert!(ui.menu.is_none());
    ui.sounding = true;
    let panel = ui.panel().all;
    ui.mouse_right((panel.x + 5.0, panel.y + 5.0));
    assert!(ui.menu.is_none() && ui.sounding);
    ui.mouse_right(row(&ui, 15));
    assert!(ui.menu.is_some() != ui.sounding);
    ui.close_menu();
    ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 0))]);
    ui.ask();
    ui.mouse_right(row(&ui, 1));
    assert!(ui.question.is_some() && ui.menu.is_none());
    // The song may be somewhere else in the list when "Play" is chosen, or gone from it.
    ui.question = None;
    ui.mouse_right(row(&ui, 1));
    ui.set_tracks(ui.here.tracks.iter().filter(|t| t.title != "s00").cloned().collect());
    assert!(matches!(&choose(&mut ui, "Play")[..], [Act::Play(songs, 0)] if songs.len() == 63 && songs[0].title == "s01"));
    ui.mouse_right(row(&ui, 0));
    ui.set_tracks(vec![]);
    assert!(matches!(&choose(&mut ui, "Play")[..], [Act::Play(songs, 0)] if songs.len() == 1 && songs[0].title == "s01"));
    assert!(acts.is_empty());
}

#[test]
fn by_the_keys() {
    let mut ui = ui();
    let mut acts = vec![];
    ui.key(Key::Menu, &mut acts);
    assert!(ui.menu.is_none(), "nothing is selected");
    ui.key(Key::End, &mut acts);
    ui.key(Key::Menu, &mut acts);
    assert!(ui.selected == Some(63) && ui.hover == Hit::Menu(0) && ui.scroll == ui.most_scroll());
    ui.key(Key::Up, &mut acts);
    assert_eq!(ui.hover, Hit::Menu(texts(&ui).len() as u8 - 1)); // around
    (0..2).for_each(|_| ui.key(Key::Down, &mut acts));
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Queue(songs, true)] if songs.len() == 1) && ui.menu.is_none());
    ui.key(Key::Menu, &mut acts);
    ui.key(Key::Escape, &mut acts);
    assert!(ui.menu.is_none() && ui.selected == Some(63) && acts.len() == 1);
}

#[test]
fn for_albums_artists_and_the_song_that_plays() {
    let mut ui = ui();
    ui.show(View::Albums);
    ui.mouse_right(row(&ui, 0));
    assert_eq!(texts(&ui), ["Open", "Play", "Shuffle", "Play next", "Add to queue"]);
    assert!(matches!(&choose(&mut ui, "Play")[..], [Act::Play(songs, 0)] if songs.len() == 2 && songs[0].title == "Exit"));
    ui.mouse_right(row(&ui, 0));
    assert!(matches!(&choose(&mut ui, "Add to queue")[..], [Act::Queue(songs, false)] if songs.len() == 2));
    ui.show(View::Artists);
    let last = 1; // Mono, Verges, Zárvíz
    ui.mouse_right(row(&ui, last));
    assert!(matches!(&choose(&mut ui, "Shuffle")[..], [Act::PlayShuffled(songs)] if songs.len() == 3));
    ui.mouse_right(row(&ui, last));
    choose(&mut ui, "Open");
    assert!(ui.rows.len() == 3 && ui.is_inside());

    let deck = ui.places().deck;
    ui.mouse_right((deck.x + 60.0, deck.y + 20.0));
    assert!(ui.menu.is_none(), "nothing plays");
    ui.now.track = Some(ui.here.tracks[10].clone());
    ui.mouse_right((deck.x + 60.0, deck.y + 20.0));
    assert_eq!(texts(&ui), ["Go to album", "Go to artist", "Show in folder"]);
    assert!(!ui.menu.as_ref().unwrap().items[0].line, "no line at the top");
    choose(&mut ui, "Go to album");
    assert_eq!((ui.rows.len(), title(&ui, ui.selected.unwrap())), (60, ui.here.tracks[10].title.as_str()));
}

#[test]
fn with_an_ipod() {
    let mut ui = ui();
    let mut ipod = sample(Path::new("X:/"), 4);
    let mut exit = Track::clone(&ui.here.tracks[0]);
    exit.path = "X:/F00/exit.m4a".into();
    ipod.songs.push(Arc::new(exit));
    let name = ipod.name.clone();
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    let at = |ui: &Ui, t: &str| (0..ui.rows.len()).find(|i| title(ui, *i) == t).unwrap();
    // One that isn't there yet: only this one is asked about.
    ui.mouse_right(row(&ui, 1));
    assert!(choose(&mut ui, &format!("Copy to “{name}”…")).is_empty());
    let q = ui.question.as_ref().unwrap();
    assert_eq!((q.all.songs.len(), q.all.songs[0].title.as_str(), q.one.is_none()), (1, "s01", true));
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Copy(root, songs)] if root == Path::new("X:/") && songs.len() == 1));
    // One that is; and an album of which one is.
    ui.typed("exit");
    ui.mouse_right(row(&ui, at(&ui, "Exit")));
    assert!(texts(&ui).contains(&format!("-On “{name}” already")));
    let menu = ui.menu.as_ref().unwrap();
    let r = ui.menu_places(menu).1[menu.items.iter().position(|i| !i.on).unwrap()];
    ui.mouse_down((r.x + 20.0, r.y + 9.0), false, &mut acts);
    assert!(ui.menu.is_some() && ui.question.is_none() && acts.len() == 1, "it can't be chosen");
    ui.close_menu();
    ui.show(View::Albums);
    ui.query.clear();
    ui.refill(false);
    ui.mouse_right(row(&ui, 0));
    choose(&mut ui, &format!("Copy to “{name}”…"));
    assert_eq!(ui.question.take().map(|q| (q.all.songs.len(), q.all.there)), Some((1, 1)));

    // On the iPod itself: nothing to copy there; one without its file can't be played.
    ui.mouse_right({ let r = ui.places().ipods[0]; (r.x + 30.0, r.y + 9.0) });
    assert_eq!(texts(&ui), ["Open", "Eject"]);
    choose(&mut ui, "Open");
    assert_eq!(ui.on, Some(0));
    ui.mouse_right(row(&ui, at(&ui, "p0")));
    assert!(texts(&ui).iter().all(|t| !t.contains(&name)) && texts(&ui)[0] == "Play");
    choose(&mut ui, "Go to artist");
    assert_eq!(ui.on, Some(0));
    ui.show_ipod(0);
    ui.mouse_right(row(&ui, at(&ui, "p5")));
    assert!(texts(&ui).starts_with(&["-Play".into(), "-Play next".into(), "-Add to queue".into()]) && texts(&ui).last().unwrap() == "-Show in folder");
    ui.close_menu();
    // A playlist: as it was put together, with a song twice.
    ui.open_tab(3);
    ui.mouse_right(row(&ui, 0));
    assert!(matches!(&choose(&mut ui, "Play")[..], [Act::Play(songs, 0)] if songs.iter().map(|t| t.title.as_str()).eq(["p3", "p0", "p3"])));
    ui.mouse_right(row(&ui, 1));
    assert!(texts(&ui)[1..].iter().all(|t| t.starts_with('-')), "an empty one: {:?}", texts(&ui));
    ui.close_menu();
    ui.mouse_right({ let r = ui.places().ipods[0]; (r.x + 30.0, r.y + 9.0) });
    assert!(matches!(&choose(&mut ui, "Eject")[..], [Act::Eject(root)] if root == Path::new("X:/")));
    // It goes away while the menu is open.
    ui.mouse_right({ let r = ui.places().ipods[0]; (r.x + 30.0, r.y + 9.0) });
    ui.set_ipods(vec![]);
    assert!(choose(&mut ui, "Open").is_empty() && ui.on.is_none());
}

#[test]
fn it_is_always_inside_the_window() {
    for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1290.0, 720.0, 1.5), (1720.0, 960.0, 2.0)] {
        let mut ui = ui();
        (ui.size, ui.scale) = ((w, h), scale);
        ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 0))]);
        let list = ui.places().list;
        for (x, y) in [(0.0, 0.0), (0.5, 0.5), (0.99, 0.99), (0.99, 0.01), (0.0, 0.99)] {
            let p = (list.x + x * list.w, list.y + y * list.h);
            ui.mouse_right(p);
            let menu = ui.menu.as_ref().unwrap();
            let (all, items) = ui.menu_places(menu);
            assert!(all.x > 0.0 && all.y > 0.0 && all.right() < w && all.bottom() < h, "{w} {h} {scale} {p:?}: {all:?}");
            assert!(items.windows(2).all(|p| p[0].bottom() <= p[1].y) && items[0].y > all.y && items.last().unwrap().bottom() < all.bottom());
            assert!(items.len() == 7 && menu.items.iter().filter(|i| i.line).count() == 2);
            ui.close_menu();
        }
    }
}
