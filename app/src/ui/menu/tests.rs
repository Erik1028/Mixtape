use super::*;
use crate::ipod::tests::sample;

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let song = |t: &str, a: &str, l: &str| Arc::new(Track::named(t, a, l));
    let mut all = vec![song("Exit", "Verges", "Drive"), song("Neon", "Verges", "Drive"), song("Rain", "Verges", "Late"), song("Alone", "Zárvíz", "")];
    all.extend((0..60).map(|i| song(&format!("s{i:02}"), "Mono", "Static")));
    ui.set_tracks(all);
    (ui.can_convert, ui.folders) = (true, vec!["Z:/Zene".into()]);
    ui
}

fn row(ui: &Ui, i: usize) -> (f32, f32) {
    let l = ui.places().list;
    (l.x + 100.0, l.y + ui.row_height() * (i as f32 + 0.5) - ui.scroll)
}

fn texts(ui: &Ui) -> Vec<String> {
    ui.menu_texts()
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
    assert_eq!((texts(&ui), ui.selected), (["Play", "Play next", "Add to queue", "Add to playlist", "Go to album", "Go to artist", "Show in folder"].map(String::from).to_vec(), Some(2)));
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
    ui.flyout = Some(Flyout::Sound);
    let panel = ui.panel(Flyout::Sound);
    ui.mouse_right((panel.x + 5.0, panel.y + 5.0));
    assert!(ui.menu.is_none() && ui.flyout.is_some());
    ui.mouse_right(row(&ui, 15));
    assert!(ui.menu.is_some() && ui.flyout.is_none());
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
    assert_eq!(ui.hover, Hit::Menu(texts(&ui).len() as u16 - 1)); // around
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
    assert_eq!(texts(&ui), ["Open", "Play", "Shuffle", "Play next", "Add to queue", "Add to playlist"]);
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

    let deck = ui.strip().deck;
    ui.mouse_right((deck.x + 60.0, deck.y + 20.0));
    assert!(ui.menu.is_none(), "nothing plays");
    ui.now.track = Some(ui.here.tracks[10].clone());
    ui.mouse_right((deck.x + 60.0, deck.y + 20.0));
    assert_eq!(texts(&ui), ["Add to playlist", "Show in the list", "Go to album", "Go to artist", "Show in folder", "Lyrics"]);
    assert!(!ui.menu.as_ref().unwrap().items[0].line, "no line at the top");
    choose(&mut ui, "Go to album");
    assert_eq!((ui.rows.len(), title(&ui, ui.selected.unwrap())), (60, ui.here.tracks[10].title.as_str()));
}

#[test]
fn links_on_the_playing_card() {
    let mut ui = ui();
    let paint = |ui: &mut Ui| {
        let (mut pixels, mut text) = (vec![0u8; 1180 * 720 * 4], crate::text::Text::new());
        ui.paint(&mut Canvas::new(&mut pixels, 1180, 720, &mut text).unwrap());
    };
    let click = |ui: &mut Ui, r: Rect| {
        let mut acts = vec![];
        let p = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        ui.mouse_moved(p, &mut acts);
        ui.mouse_down(p, false, &mut acts);
        ui.mouse_up(p, &mut acts);
        acts
    };
    paint(&mut ui);
    assert_eq!(ui.links, [Rect::default(); 3], "nothing plays");
    let neon = ui.here.tracks.iter().find(|t| t.title == "Neon").unwrap().clone();
    assert_eq!(ui.album_of(&neon).iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Exit"]);
    (ui.now.track, ui.now.seconds, ui.now.at) = (Some(neon.clone()), 100.0, 40.0);
    paint(&mut ui);
    let [artist, album, time] = ui.links;
    let deck = ui.strip().deck;
    assert!(artist.x == ui.strip().seek.x + 3.0 && artist.right() < album.x && album.right() < time.x && time.right() < deck.right() && time.bottom() < ui.strip().seek.bottom(), "{artist:?} {album:?} {time:?}");
    assert!(click(&mut ui, album).is_empty() && ui.view == View::Album(album_key(&neon)) && ui.selected == Some(1));
    assert!(click(&mut ui, artist).is_empty() && ui.view == View::Artist(fold("Verges")) && ui.rows.len() == 3);
    // What is left; and then again how long it is.
    assert!(matches!(click(&mut ui, time)[..], [Act::Look]) && ui.left);
    paint(&mut ui);
    let time = ui.links[2];
    assert!(matches!(click(&mut ui, time)[..], [Act::Look]) && !ui.left);
    // The settings are closed by it; a line under the song still works right below.
    ui.prefs = Some(0);
    click(&mut ui, album);
    assert!(ui.prefs.is_none() && matches!(ui.view, View::Album(_)));
    let seek = ui.strip().seek;
    assert_eq!(ui.hit((album.x + 5.0, seek.y + seek.h / 2.0)), Hit::Seek);
    // Its album has gone from the library.
    ui.set_tracks(vec![Arc::new(Track::named("a", "b", "c"))]);
    ui.show(View::Songs);
    click(&mut ui, album);
    assert!(ui.view == View::Songs && ui.message.as_ref().unwrap().0.contains("“Drive”"));
    // One without an album: the mouse is on nothing now.
    assert_eq!(ui.hover, Hit::ToAlbum);
    ui.now.track = Some(Arc::new(Track::named("a", "Somebody", "")));
    paint(&mut ui);
    ui.step(ui.motion.clock);
    assert_ne!(ui.hover, Hit::ToAlbum);
    assert!(ui.links[0].w > 0.0 && ui.links[1] == Rect::default());
}

#[test]
fn where_the_playing_song_is() {
    let mut ui = ui();
    ui.show(View::Songs);
    ui.now.track = Some(ui.here.tracks[2].clone());
    let deck = ui.strip().deck;
    let at = (deck.x + 60.0, deck.y + 10.0);
    let show = |ui: &mut Ui| {
        ui.mouse_right(at);
        choose(ui, "Show in the list");
        title(ui, ui.selected.unwrap()).to_string()
    };
    let name = ui.here.tracks[2].title.clone();
    assert_eq!(show(&mut ui), name);
    ui.show(View::Albums);
    assert_eq!((show(&mut ui), &ui.view), (name.clone(), &View::Songs));
    ui.typed("qqq");
    assert_eq!((show(&mut ui), ui.query.as_str()), (name, ""));
}

#[test]
fn the_music_folders() {
    let mut ui = ui();
    let click = |ui: &mut Ui| {
        let (r, mut acts) = (ui.places().folder, vec![]);
        ui.mouse_down((r.x + 5.0, r.y + 5.0), false, &mut acts);
        ui.mouse_up((r.x + 5.0, r.y + 5.0), &mut acts);
        acts
    };
    ui.folders = vec![];
    assert!(matches!(click(&mut ui)[..], [Act::Folder]) && ui.menu.is_none());
    let whole = if cfg!(windows) { "D:/" } else { "/" };
    ui.folders = vec!["Z:/Zene".into(), whole.into()];
    assert!(click(&mut ui).is_empty());
    assert_eq!(texts(&ui), ["Add a folder…", "Leave out “Zene”", &format!("Leave out “{whole}”")]);
    let all = ui.menu_places(ui.menu.as_ref().unwrap()).0;
    assert!(all.bottom() < ui.places().folder.y && all.y > 0.0);
    assert!(matches!(&choose(&mut ui, "Leave out “Zene”")[..], [Act::LeaveOut(f)] if f == Path::new("Z:/Zene")));
    click(&mut ui);
    assert!(matches!(choose(&mut ui, "Add a folder…")[..], [Act::Folder]));
    // Two of the same name.
    ui.folders = vec!["D:/Music".into(), "E:/music".into(), "E:/Régi".into()];
    click(&mut ui);
    let end = if cfg!(windows) { "/" } else { "" };
    assert_eq!(texts(&ui)[1..], [&format!("Leave out “Music” in D:{end}"), &format!("Leave out “music” in E:{end}"), "Leave out “Régi”"]);
    for (all, now) in [(["C:/Users/E/Documents/Music", "C:/Users/E/Downloads/Music"], if cfg!(windows) { ["…\\Documents", "…\\Downloads"] } else { ["…/Documents", "…/Downloads"] }), (["C:/a/x/Music", "D:/b/x/Music"], ["C:/a/x", "D:/b/x"])] {
        ui.folders = all.map(PathBuf::from).to_vec();
        ui.close_menu();
        click(&mut ui);
        assert_eq!(texts(&ui)[1..], now.map(|n| format!("Leave out “Music” in {n}")));
    }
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
    assert_eq!((q.all.order.songs.len(), q.all.order.songs[0].title.as_str(), q.one.is_none()), (1, "s01", true));
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Copy(root, order)] if root == Path::new("X:/") && order.songs.len() == 1));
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
    assert_eq!(ui.question.take().map(|q| (q.all.order.songs.len(), q.all.there)), Some((1, 1)));

    // On the iPod itself: nothing to copy there; one without its file can't be played.
    ui.mouse_right({ let r = ui.places().ipods[0]; (r.x + 30.0, r.y + 9.0) });
    assert_eq!(texts(&ui), ["Open", "Copy all to this computer…", "Eject"]);
    choose(&mut ui, "Open");
    assert_eq!(ui.on, Some(0));
    ui.mouse_right(row(&ui, at(&ui, "p0")));
    assert!(texts(&ui).iter().all(|t| !t.contains(&name)) && texts(&ui)[0] == "Play");
    choose(&mut ui, "Go to artist");
    assert_eq!(ui.on, Some(0));
    ui.show_ipod(0);
    ui.mouse_right(row(&ui, at(&ui, "p5")));
    assert!(texts(&ui).starts_with(&["-Play".into(), "-Play next".into(), "-Add to queue".into()]) && texts(&ui).ends_with(&["-Show in folder".into(), "Delete from the iPod…".into()]));
    ui.close_menu();
    // A playlist: as it was put together, with a song twice.
    ui.open_tab(3);
    ui.mouse_right(row(&ui, 0));
    assert!(matches!(&choose(&mut ui, "Play")[..], [Act::Play(songs, 0)] if songs.iter().map(|t| t.title.as_str()).eq(["p3", "p0", "p3"])));
    ui.mouse_right(row(&ui, 1));
    assert_eq!(texts(&ui)[1..], ["-Play", "-Shuffle", "-Play next", "-Add to queue", "-Add to playlist", "Rename…", "Choose cover…", "Delete…"], "an empty one");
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
            assert!(items.len() == 8 && menu.items.iter().filter(|i| i.line).count() == 3);
            ui.close_menu();
        }
    }
}

fn lists(ui: &mut Ui, n: usize) {
    let songs = ui.here.tracks[..2].to_vec();
    ui.set_lists((1..=n).map(|i| List { pid: i as u64, name: format!("L{i}"), songs: if i == 1 { vec![songs[0].clone(), songs[1].clone(), songs[0].clone()] } else { vec![] }, ..List::default() }).collect());
}

/// Through "Add to playlist" to this item there.
fn add(ui: &mut Ui, p: (f32, f32), text: &str) -> Vec<Act> {
    ui.mouse_right(p);
    let menu = ui.menu.as_ref().unwrap();
    let r = ui.menu_places(menu).1[menu.items.iter().position(|i| i.pick == Pick::AddTo).unwrap()];
    let mut acts = vec![];
    ui.mouse_down((r.x + 30.0, r.y + 10.0), false, &mut acts);
    assert!(acts.is_empty() && ui.menu.is_some());
    choose(ui, text)
}

#[test]
fn into_a_playlist() {
    let mut ui = ui();
    lists(&mut ui, 2);
    let p = row(&ui, 1);
    let acts = add(&mut ui, p, "L2");
    assert!(matches!(&acts[..], [Act::Change(None, Change::Add((2, name), songs))] if name == "L2" && songs.len() == 1 && songs[0].title == "s01"));
    assert!(add(&mut ui, p, "New playlist…").is_empty() && ui.is_writing());
    ui.typed("Új");
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::NewList(name, songs))] if name == "Új" && songs.len() == 1));
    // An album; and the song that plays.
    ui.show(View::Albums);
    let p = row(&ui, 0);
    assert!(matches!(&add(&mut ui, p, "L1")[..], [Act::Change(None, Change::Add(_, songs))] if songs.len() == 2));
    ui.now.track = Some(ui.here.tracks[3].clone());
    let deck = ui.strip().deck;
    assert!(matches!(&add(&mut ui, (deck.x + 60.0, deck.y + 20.0), "L1")[..], [Act::Change(None, Change::Add(_, songs))] if songs[0].title == "Alone"));

    // By the keys, with more playlists than fit: always the chosen one is seen.
    lists(&mut ui, 60);
    ui.show(View::Songs);
    ui.selected = Some(0);
    let mut acts = vec![];
    [Key::Menu, Key::Down, Key::Down, Key::Down, Key::Enter].iter().for_each(|k| ui.key(*k, &mut acts));
    assert_eq!((ui.hover, ui.menu.as_ref().unwrap().items.len()), (Hit::Menu(0), 61));
    let seen = |ui: &Ui| ui.menu_places(ui.menu.as_ref().unwrap()).1.iter().enumerate().filter(|(_, r)| r.w > 0.0).map(|(i, _)| i).collect::<Vec<_>>();
    let many = seen(&ui).len();
    assert!(many > 15 && many < 30);
    for by in [Key::Up, Key::Down, Key::Down, Key::Down] {
        ui.key(by, &mut acts);
        let Hit::Menu(i) = ui.hover else { panic!() };
        let all = ui.menu_places(ui.menu.as_ref().unwrap()).0;
        assert!(seen(&ui).contains(&(i as usize)) && all.y > 0.0 && all.bottom() < 720.0);
    }
    (0..40).for_each(|_| ui.key(Key::Down, &mut acts));
    assert_eq!((ui.hover, seen(&ui).last()), (Hit::Menu(42), Some(&42)));
    ui.wheel(-50.0, &mut acts);
    assert_eq!(seen(&ui).last(), Some(&60));
    ui.wheel(50.0, &mut acts);
    assert_eq!(seen(&ui)[0], 0);
    assert!(acts.is_empty() && ui.target == 0.0);
    (0..42).for_each(|_| ui.key(Key::Down, &mut acts));
    let Hit::Menu(i) = ui.hover else { panic!() };
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Add((pid, _), _))] if *pid == i as u64) && ui.menu.is_none());
}

#[test]
fn in_a_playlist_and_among_them() {
    let mut ui = ui();
    lists(&mut ui, 3);
    ui.show(View::Playlists);
    // Beside them all: only a new one.
    let empty = row(&ui, 9);
    ui.mouse_right(empty);
    assert_eq!(texts(&ui), ["New playlist…"]);
    choose(&mut ui, "New playlist…");
    ui.key(Key::Escape, &mut vec![]);
    ui.mouse_right(row(&ui, 1));
    choose(&mut ui, "Rename…");
    ui.typed("Másik");
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Rename((2, _), name))] if name == "Másik"));
    ui.mouse_right(row(&ui, 2));
    choose(&mut ui, "Delete…");
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[1..], [Act::Change(None, Change::Delete((3, _)))]));
    // It is gone now: the one that took its place is selected, here the one before it.
    lists(&mut ui, 2);
    assert_eq!((ui.selected, ui.rows.len()), (Some(1), 2));
    ui.key(Key::Delete, &mut acts);
    assert!(ui.is_writing() && acts.len() == 2);
    ui.key(Key::Escape, &mut acts);
    ui.key(Key::Edit, &mut acts);
    assert!(ui.is_writing());
    ui.key(Key::Escape, &mut acts);

    // Inside: the second time that the song is in it.
    acts.clear();
    ui.selected = Some(0);
    ui.key(Key::Enter, &mut acts);
    assert!(ui.is_inside() && ui.rows.len() == 3 && matches!(&ui.view, View::Playlist(k) if k == "1"));
    ui.mouse_right(row(&ui, 2));
    assert!(matches!(&choose(&mut ui, "Remove from this playlist")[..], [Act::Change(None, Change::Remove((1, _), songs))] if songs.len() == 1 && songs[0].0.title == title(&ui, 0) && songs[0].1 == 1));
    ui.selected = Some(1);
    ui.key(Key::Delete, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(None, Change::Remove((1, _), songs))] if songs.len() == 1 && songs[0].0.title == title(&ui, 1) && songs[0].1 == 0));
    // While searching "Delete" isn't for the list; and in no other list is there anything to take out.
    ui.typing = true;
    ui.key(Key::Delete, &mut acts);
    ui.typing = false;
    ui.show(View::Songs);
    ui.selected = Some(1);
    [Key::Delete, Key::Edit, Key::Tab, Key::All, Key::Copy].iter().for_each(|k| ui.key(*k, &mut acts));
    assert!(acts.len() == 1 && ui.dialog.is_none());
    // The list that is shown is deleted.
    ui.show(View::Playlists);
    ui.open(0, &mut acts);
    ui.set_lists(vec![]);
    assert!(ui.view == View::Playlists && ui.rows.len() == 0 && ui.selected.is_none());
}

#[test]
fn an_ipods_own_playlists() {
    let mut ui = ui();
    lists(&mut ui, 2);
    let mut ipod = sample(Path::new("X:/"), 6);
    ipod.playlists.push(List { pid: 13, name: "Rules".into(), songs: ipod.songs[..1].to_vec(), fixed: true, lost: 0 });
    let mut loose = Track::named("loose", "A", "B");
    loose.path = "X:/Music/a.flac".into();
    ipod.files = vec![Arc::new(loose)];
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    ui.show_ipod(0);
    let p = row(&ui, 0);
    ui.mouse_right(p);
    let menu = ui.menu.as_ref().unwrap();
    let r = ui.menu_places(menu).1[menu.items.iter().position(|i| i.pick == Pick::AddTo).unwrap()];
    ui.mouse_down((r.x + 30.0, r.y + 10.0), false, &mut vec![]);
    assert_eq!(texts(&ui), ["New playlist…", "Party", "Empty"], "its own, and none that rules fill");
    assert!(matches!(&choose(&mut ui, "Party")[..], [Act::Change(Some(root), Change::Add((11, _), _))] if root == Path::new("X:/")));
    ui.mouse_right(p);
    choose(&mut ui, "Edit info…");
    assert!(ui.is_writing());
    ui.key(Key::Escape, &mut vec![]);
    // An album: all its songs, those without a file too.
    let mut some = ipod.clone();
    some.songs = sample(Path::new("X:/"), 2).songs;
    ui.set_ipods(vec![Arc::new(some)]);
    ui.open_tab(1);
    ui.mouse_right(row(&ui, 0));
    choose(&mut ui, "Edit info…");
    ui.key(Key::Tab, &mut vec![]);
    ui.typed("Más");
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Change(Some(_), Change::Edit(songs, _))] if songs.len() == 3 && songs[2].gone), "{acts:?}");
    // Rules fill it: it can be renamed or deleted, but nothing taken out.
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    ui.open_tab(3);
    ui.mouse_right(row(&ui, 2));
    assert!(texts(&ui).contains(&"Delete…".into()));
    ui.close_menu();
    ui.open(2, &mut acts);
    ui.mouse_right(row(&ui, 0));
    assert!(!texts(&ui).contains(&"Remove from this playlist".into()));
    ui.close_menu();
    ui.key(Key::Delete, &mut acts);
    assert_eq!(acts.len(), 1);
    // Songs of its folder are in no list.
    ui.open_tab(4);
    ui.mouse_right(row(&ui, 0));
    assert_eq!(texts(&ui), ["Play", "Play next", "Add to queue", "Copy to this computer…", "Show in folder"]);
    ui.close_menu();
    // One that isn't written to says why; and has no tab for playlists if it has none.
    ipod.refuses = Some("Not this one".into());
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    ui.open_tab(0);
    ui.mouse_right(p);
    let menu = ui.menu.as_ref().unwrap();
    let r = ui.menu_places(menu).1[menu.items.iter().position(|i| i.pick == Pick::AddTo).unwrap()];
    ui.mouse_down((r.x + 30.0, r.y + 10.0), false, &mut acts);
    assert!(ui.menu.is_none() && ui.message.as_ref().unwrap().0 == "Not this one" && acts.len() == 1);
    ipod.playlists.clear();
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    assert!(!ui.tabs().contains(&View::Playlists));
    ipod.refuses = None;
    ui.set_ipods(vec![Arc::new(ipod)]);
    assert!(ui.tabs().contains(&View::Playlists));
}
