use super::*;
use crate::ipod::tests::sample;

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let song = |t: &str, a: &str, l: &str| Arc::new(Track::named(t, a, l));
    ui.set_tracks(vec![song("Exit", "Verges", "Drive"), song("Neon", "Verges", "Drive"), song("Rain", "Verges", "Late")]);
    let list = |pid, name: &str, songs: &[usize]| List { pid, name: name.into(), songs: songs.iter().map(|i| ui.here.tracks[*i].clone()).collect(), ..List::default() };
    ui.set_lists(vec![list(1, "Autóba", &[2, 0]), list(2, "Üres", &[])]);
    ui.set_ipods(vec![Arc::new(ipod())]);
    ui
}

fn ipod() -> Ipod {
    let mut ipod = sample(Path::new("X:/"), 5);
    for (i, t) in ipod.songs.iter_mut().enumerate() {
        let mut new = Track::clone(t);
        new.more = Some(Box::new(More { genre: "Rock".into(), year: 1999, track: i as u32 + 1, stars: 3 * (i == 0) as u8, album_artist: "Mind".into(), ..More::default() }));
        *t = Arc::new(new);
    }
    ipod
}

/// Paint it, so that the letters have their places.
fn paint(ui: &mut Ui) {
    let (w, h) = (ui.size.0 as u32, ui.size.1 as u32);
    let mut text = crate::text::Text::new();
    ui.paint(&mut Canvas::new(&mut vec![0; (w * h * 4) as usize], w, h, &mut text).unwrap());
}

fn press(ui: &mut Ui, keys: &[Key]) -> Vec<Act> {
    let mut acts = vec![];
    keys.iter().for_each(|k| ui.key(*k, &mut acts));
    acts
}

fn click(ui: &mut Ui, of: impl Fn(&Spots) -> Rect) -> Vec<Act> {
    let r = of(&ui.spots(ui.dialog.as_ref().expect("a dialog")));
    let (mut acts, p) = (vec![], (r.x + r.w / 2.0, r.y + r.h / 2.0));
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn line<'a>(ui: &'a Ui, name: &str) -> &'a Line {
    ui.dialog.as_ref().unwrap().lines.iter().find(|l| l.name == name).unwrap()
}

#[test]
fn songs_are_deleted_from_the_ipod_after_a_question() {
    let mut ui = ui();
    // Here there is nothing of the kind.
    ui.selected = Some(0);
    assert!(press(&mut ui, &[Key::Delete]).is_empty() && ui.dialog.is_none());
    // The first of the iPod is here as well: another recording of it isn't enough, nor one whose file has gone.
    let file = std::env::current_exe().unwrap();
    let here = |seconds: f64, path: &Path| {
        let mut t = Track::named("Exit", "Verges", "Drive");
        (t.seconds, t.path) = (seconds, path.into());
        Arc::new(t)
    };
    let mut other = ipod();
    let mut t = Track::clone(&other.songs[0]);
    (t.title, t.artist, t.album) = ("Exit".into(), "Verges".into(), "Drive".into());
    other.songs[0] = Arc::new(t);
    ui.set_ipods(vec![Arc::new(other)]);
    ui.show_ipod(0);
    let asked = |ui: &Ui| ui.dialog.as_ref().map(|d| (d.title.clone(), d.note.clone(), d.warns)).unwrap();
    let place = |ui: &Ui, title: &str| if let Rows::Songs(s) = &ui.rows { s.iter().position(|t| t.title == title) } else { None };
    let length = ui.ipods[0].0.songs[0].seconds;
    for (song, stays) in [(here(length + 60.0, &file), false), (here(length, Path::new("Y:/exit.flac")), false), (here(length + 1.0, &file), true)] {
        (ui.here, ui.dialog) = (Shelf::new(vec![song]), None);
        ui.selected = place(&ui, "Exit");
        press(&mut ui, &[Key::Delete]);
        let note = if stays { "From the iPod; it stays on this computer." } else { "It wasn't found on this computer: it will be gone for good." };
        assert_eq!(asked(&ui), ("Delete “Exit”?".into(), note.into(), !stays));
    }
    // One file here can't stand for two songs there, unless they are the very same; nor one that is on the iPod itself.
    let twice = |ui: &mut Ui, longer: f64| {
        let exit = if let Rows::Songs(s) = &ui.rows { s.iter().find(|t| t.title == "Exit").unwrap().clone() } else { panic!() };
        let mut other = Track::clone(&exit);
        other.seconds += longer;
        ui.ask_delete_songs(vec![exit, Arc::new(other)]);
        asked(ui)
    };
    assert_eq!(twice(&mut ui, 0.0).1, "From the iPod; they stay on this computer.");
    assert_eq!(twice(&mut ui, 1.0), ("Delete 2 songs?".into(), "One wasn't found on this computer: it will be gone for good.".into(), true));
    ui.here = Shelf::new(vec![here(length, &file), here(length, &std::fs::canonicalize(&file).unwrap())]);
    assert_eq!(twice(&mut ui, 1.0).1, "From the iPod; they stay on this computer.");
    ui.dialog = None;
    paint(&mut ui);
    assert!(press(&mut ui, &[Key::Escape]).is_empty() && ui.dialog.is_none());
    ui.selected = place(&ui, "p1");
    press(&mut ui, &[Key::Delete]);
    assert_eq!(asked(&ui), ("Delete “p1”?".into(), "It wasn't found on this computer: it will be gone for good.".into(), true));
    let acts = click(&mut ui, |s| s.go);
    assert!(matches!(&acts[..], [Act::Change(Some(root), Change::DeleteSongs(songs))] if root == Path::new("X:/") && songs.len() == 1 && songs[0].title == "p1"));
    // p1, p3 and p5, whose file is missing: it can go, but it is no loss.
    ui.open_tab(2);
    let odd = if let Rows::Groups(g) = &ui.rows { g.iter().position(|g| g.name == "Odd") } else { None };
    ui.selected = odd;
    press(&mut ui, &[Key::Delete]);
    assert_eq!(asked(&ui), ("Delete 3 songs?".into(), "2 weren't found on this computer: they'll be gone for good.".into(), true));
    let gone = if let Rows::Songs(s) = &{ ui.open_tab(0); &ui.rows } { s.iter().filter(|t| t.gone).cloned().collect::<Vec<_>>() } else { panic!() };
    ui.ask_delete_songs(gone);
    assert_eq!((asked(&ui).1.as_str(), asked(&ui).2), ("From the iPod; its file is missing there anyway.", false));
    ui.dialog = None;
    ui.open_tab(2);
    ui.selected = odd;
    press(&mut ui, &[Key::Delete]);
    // What can't be undone isn't done by Enter alone.
    assert!(press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_none());
    ui.selected = odd;
    press(&mut ui, &[Key::Delete]);
    assert!(matches!(&press(&mut ui, &[Key::Tab, Key::Right, Key::Left, Key::Enter])[..], [Act::Change(_, Change::DeleteSongs(songs))] if songs.len() == 3));
    // What comes after it is selected then; and of an album that is empty now one sees the others.
    let without = |ui: &Ui, gone: &[&str]| {
        let mut ipod = Ipod::clone(&ui.ipods[0].0);
        ipod.songs.retain(|t| !gone.contains(&t.title.as_str()));
        vec![Arc::new(ipod)]
    };
    ui.open_tab(0);
    ui.selected = place(&ui, "p2");
    ui.set_ipods(without(&ui, &["p2"]));
    assert!(ui.selected.is_some() && ui.selected == place(&ui, "p4"), "by artist: Even, Odd");
    ui.open_tab(2);
    ui.selected = odd;
    press(&mut ui, &[Key::Enter, Key::Home]);
    assert_eq!((ui.rows.len(), matches!(ui.view, View::Artist(_))), (3, true));
    ui.set_ipods(without(&ui, &["p1", "p3", "p5"]));
    assert_eq!((&ui.view, ui.selected), (&View::Artists, None));
    ui.selected = Some(0);
    // Not while songs are copied to it; and in a playlist the key is for the playlist.
    ui.copying = Some(Progress { to: Some("X".into()), root: "X:/".into(), done: 0, of: 1, title: String::new(), stopping: false });
    press(&mut ui, &[Key::Delete]);
    assert!(ui.dialog.is_none() && ui.message.as_ref().unwrap().0.contains("still being copied"));
    ui.copying = None;
    ui.open_tab(3);
    press(&mut ui, &[Key::Home, Key::Enter, Key::Home]);
    assert!(matches!(&press(&mut ui, &[Key::Delete])[..], [Act::Change(_, Change::Remove(..))]) && ui.dialog.is_none());
}

#[test]
fn a_new_list_and_its_name() {
    let mut ui = ui();
    ui.show(View::Playlists);
    assert_eq!((ui.rows.len(), ui.place()), (2, None));
    let r = ui.places().new_list.unwrap();
    ui.mouse_down((r.x + 9.0, r.y + 9.0), false, &mut vec![]);
    // Without a name there is nothing to be done; a click beside it leaves it open.
    assert!(press(&mut ui, &[Key::Enter, Key::Space, Key::Enter]).is_empty() && click(&mut ui, |s| s.go).is_empty());
    ui.mouse_down((ui.places().list.x + 5.0, ui.size.1 - 40.0), false, &mut vec![]);
    ui.typed("Nyár 2026");
    paint(&mut ui);
    assert!(ui.query.is_empty() && ui.is_writing() && ui.is_covered());
    assert!(matches!(&press(&mut ui, &[Key::Enter])[..], [Act::Change(None, Change::NewList(name, songs))] if name == "Nyár 2026" && songs.is_empty()));
    assert!(ui.dialog.is_none());

    // For an album its name is proposed; what is typed replaces it.
    ui.ask_new_list(None, ui.here.tracks[..2].to_vec());
    assert_eq!((line(&ui, "").field.text().as_str(), ui.dialog.as_ref().unwrap().note.as_str()), ("Drive", "2 songs go into it."));
    ui.typed("X");
    assert!(matches!(&click(&mut ui, |s| s.go)[..], [Act::Change(None, Change::NewList(name, songs))] if name == "X" && songs.len() == 2));

    ui.ask_name(None, (1, "Autóba".into()));
    assert!(press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_none(), "the same name");
    ui.ask_name(None, (1, "Autóba".into()));
    assert!(matches!(&press(&mut ui, &[Key::End, Key::Backspace, Key::Enter])[..], [Act::Change(None, Change::Rename((1, from), to))] if from == "Autóba" && to == "Autób"));
    ui.ask_name(None, (1, "Autóba".into()));
    assert!(press(&mut ui, &[Key::Escape]).is_empty() && ui.dialog.is_none() && ui.view == View::Playlists);

    // To be deleted: only the button or Enter does it.
    ui.ask_delete(None, (2, "Üres".into()));
    ui.typed("x");
    ui.mouse_down((ui.places().list.x + 5.0, ui.size.1 - 40.0), false, &mut vec![]);
    assert!(ui.dialog.is_none());
    ui.ask_delete(None, (2, "Üres".into()));
    assert!(click(&mut ui, |s| s.cancel).is_empty() && ui.dialog.is_none());
    ui.ask_delete(None, (2, "Üres".into()));
    assert!(matches!(&click(&mut ui, |s| s.go)[..], [Act::Change(None, Change::Delete((2, _)))]));
}

#[test]
fn what_an_ipod_says_of_a_song() {
    let mut ui = ui();
    ui.show_ipod(0);
    ui.selected = Some(0);
    press(&mut ui, &[Key::Edit]);
    let title = |ui: &Ui| line(ui, "Title").field.text();
    assert_eq!((title(&ui).as_str(), line(&ui, "Genre").field.text().as_str(), line(&ui, "Year").field.text().as_str(), line(&ui, "Disc").field.text().as_str()), ("p0", "Rock", "1999", ""));
    paint(&mut ui);
    // Nothing changed: nothing to do.
    assert!(press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_none());
    ui.ask_info(vec![ui.ipods[0].0.songs[0].clone()]);
    paint(&mut ui);
    ui.typed(" Új ");
    press(&mut ui, &[Key::Tab, Key::Tab, Key::Tab, Key::Tab]);
    press(&mut ui, &[Key::Delete]);
    let year = ui.spots(ui.dialog.as_ref().unwrap()).lines[6].1;
    ui.mouse_down((year.x + 5.0, year.y + 5.0), false, &mut vec![]);
    assert_eq!(line(&ui, "Year").field.selected(), "1999");
    ui.typed("y2004");
    // The third star; it was the third already, so that is none; then the second.
    for (n, now) in [(2, 0), (1, 2)] {
        click(&mut ui, |s| s.stars.unwrap()[n]);
        assert_eq!(ui.dialog.as_ref().unwrap().stars, Some([Some(now), Some(3)]));
    }
    paint(&mut ui);
    let acts = press(&mut ui, &[Key::Enter]);
    let [Act::Change(Some(root), Change::Edit(songs, edit))] = &acts[..] else { panic!("{acts:?}") };
    assert_eq!((root.as_path(), songs.len(), songs[0].title.as_str()), (Path::new("X:/"), 1, "p0"));
    assert_eq!(*edit, Edit { title: Some("Új".into()), genre: Some(String::new()), year: Some(2004), stars: Some(2), ..Edit::default() });

    // A song needs a title.
    ui.ask_info(vec![ui.ipods[0].0.songs[0].clone()]);
    assert!(press(&mut ui, &[Key::Delete, Key::Enter]).is_empty() && ui.dialog.is_some());
    // The stars by keys; with Shift+Tab one gets there at once.
    ui.typed("p0");
    ui.shift = true;
    press(&mut ui, &[Key::Tab]);
    ui.shift = false;
    press(&mut ui, &[Key::Right]);
    paint(&mut ui);
    ui.typed("7");
    assert_eq!(ui.dialog.as_ref().unwrap().stars.unwrap()[0], Some(4));
    ui.typed("5");
    assert!(matches!(&press(&mut ui, &[Key::Down, Key::Enter])[..], [Act::Change(_, Change::Edit(_, e))] if *e == Edit { stars: Some(5), ..Edit::default() }));
}

#[test]
fn of_several_songs_only_what_is_touched() {
    let mut ui = ui();
    ui.show_ipod(0);
    ui.ask_info(ui.ipods[0].0.songs.clone());
    let d = ui.dialog.as_ref().unwrap();
    assert_eq!((d.lines.iter().map(|l| l.name).collect::<Vec<_>>(), d.stars), (vec!["Artist", "Album", "Album artist", "Genre", "Composer", "Year", "Disc"], Some([None, None])));
    assert!(line(&ui, "Artist").was.is_none() && line(&ui, "Album").was.as_deref() == Some("On the iPod"));
    paint(&mut ui);
    // Written, and taken back again: as if nothing had been.
    ui.typed("x");
    press(&mut ui, &[Key::Backspace, Key::Tab]);
    ui.typed("Közös");
    let acts = click(&mut ui, |s| s.go);
    assert!(matches!(&acts[..], [Act::Change(Some(_), Change::Edit(songs, e))] if songs.len() == 6 && *e == Edit { album: Some("Közös".into()), ..Edit::default() }), "{acts:?}");
}

#[test]
fn with_the_mouse_and_the_clipboard() {
    let mut ui = ui();
    ui.ask_name(None, (1, "Autóba, haza".into()));
    paint(&mut ui);
    let field = ui.spots(ui.dialog.as_ref().unwrap()).lines[0].1;
    let at = |ui: &Ui, i: usize| (ui.inner(field).x + line(ui, "").field.stops[i], field.y + 9.0);
    let stops = line(&ui, "").field.stops.clone();
    assert!(stops.len() == 13 && stops[0] == 0.0 && stops.windows(2).all(|p| p[0] < p[1]), "{stops:?}");
    // From the second letter to the fifth, and further than the field.
    let (a, b) = (at(&ui, 1), at(&ui, 5));
    ui.mouse_down(a, false, &mut vec![]);
    assert!(ui.mouse_moved(b, &mut vec![]));
    assert_eq!(line(&ui, "").field.selected(), "utób");
    ui.mouse_moved((5000.0, 0.0), &mut vec![]);
    ui.mouse_up((5000.0, 0.0), &mut vec![]);
    assert!(matches!(&press(&mut ui, &[Key::Copy])[..], [Act::Clip(t)] if t == "utóba, haza"));
    assert!(matches!(&press(&mut ui, &[Key::Cut])[..], [Act::Clip(t)] if t == "utóba, haza") && line(&ui, "").field.text() == "A");
    assert!(press(&mut ui, &[Key::Copy, Key::Cut]).is_empty());
    ui.typed("rad út\n");
    paint(&mut ui);
    let p = at(&ui, 1);
    ui.mouse_down(p, true, &mut vec![]);
    ui.mouse_up(p, &mut vec![]);
    assert_eq!(line(&ui, "").field.selected(), "Arad");
    // The strip works meanwhile, but opens nothing; the wheel doesn't move the list.
    let l = ui.places();
    let mut acts = vec![];
    let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    ui.now.track = Some(ui.here.tracks[0].clone());
    let strip = ui.strip();
    ui.mouse_down(middle(strip.buttons[2].1), false, &mut acts);
    for hit in [Hit::Sound, Hit::Wand, Hit::Queue, Hit::Lyrics, Hit::Settings] {
        ui.mouse_down(middle(strip.tool(hit)), false, &mut acts);
    }
    ui.mouse_down(middle(l.nav[1]), false, &mut acts);
    ui.mouse_right(middle(l.list));
    assert!(matches!(&acts[..], [Act::Toggle]) && ui.flyout.is_none() && ui.stage.is_none() && ui.view == View::Songs && ui.menu.is_none() && ui.dialog.is_some());
}

#[test]
fn not_while_something_is_in_the_way() {
    let mut ui = ui();
    ui.show_ipod(0);
    let song = ui.ipods[0].0.songs[0].clone();
    let said = |ui: &mut Ui| ui.message.take().map(|m| m.0).unwrap_or_default();
    ui.copying = Some(Progress { to: Some("X".into()), root: "X:/".into(), done: 0, of: 2, title: String::new(), stopping: false });
    ui.ask_info(vec![song.clone()]);
    assert!(ui.dialog.is_none() && said(&mut ui).contains("still being copied"));
    ui.ask_new_list(None, vec![]); // this computer's don't mind
    assert!(ui.dialog.take().is_some());
    ui.copying = None;
    // It begins while the question is open: what was written stays.
    ui.ask_info(vec![song.clone()]);
    ui.typed("Új");
    ui.copying = Some(Progress { to: Some("X".into()), root: "X:/".into(), done: 0, of: 2, title: String::new(), stopping: false });
    assert!(press(&mut ui, &[Key::Enter]).is_empty() && line(&ui, "Title").field.text() == "Új" && said(&mut ui).contains("still being copied"));
    ui.copying = None;
    // Read again: the question stays. Gone: it goes too.
    ui.set_ipods(vec![Arc::new(ipod())]);
    assert!(ui.dialog.is_some());
    ui.set_ipods(vec![]);
    assert!(ui.dialog.is_none());
    let mut not = ipod();
    not.refuses = Some("Not this one".into());
    ui.set_ipods(vec![Arc::new(not)]);
    ui.ask_info(vec![song]);
    assert!(ui.dialog.is_none() && said(&mut ui) == "Not this one");
    // While a list is written: neither ejecting nor copying, but another change may wait its turn.
    ui.set_ipods(vec![Arc::new(ipod())]);
    ui.changing = vec!["X:/".into()];
    let mut acts = vec![];
    ui.eject("X:/".into(), &mut acts);
    assert!(acts.is_empty() && said(&mut ui).contains("still being written"));
    ui.show(View::Songs);
    ui.ask();
    assert!(ui.question.is_none() && said(&mut ui).contains("still being written"));
    ui.ask_name(Some("X:/".into()), (11, "Party".into()));
    assert!(ui.dialog.is_some());
}

#[test]
fn it_is_always_inside_the_window() {
    for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1290.0, 720.0, 1.5), (1720.0, 960.0, 2.0)] {
        let mut ui = ui();
        (ui.size, ui.scale) = ((w, h), scale);
        let songs = ui.ipods[0].0.songs.clone();
        for i in 0..5 {
            match i {
                0 => ui.ask_new_list(None, vec![]),
                1 => ui.ask_new_list(None, songs.clone()),
                2 => ui.ask_delete(None, (1, "Autóba".into())),
                3 => ui.ask_info(songs[..1].to_vec()),
                _ => ui.ask_info(songs.clone()),
            }
            paint(&mut ui);
            let d = ui.dialog.as_ref().unwrap();
            let s = ui.spots(d);
            assert!(s.all.x > 0.0 && s.all.y > 0.0 && s.all.right() < w && s.all.bottom() < h, "{w} {h} {i}: {:?}", s.all);
            let fields: Vec<Rect> = s.lines.iter().flat_map(|(a, b)| [*a, *b]).filter(|r| r.w > 0.0).chain(s.stars.iter().flatten().copied()).chain([s.cancel, s.go]).collect();
            assert!(fields.iter().all(|r| r.x >= s.all.x + 19.0 * scale && r.right() <= s.all.right() - 19.0 * scale && r.bottom() < s.all.bottom()), "{w} {h} {i}");
            let apart = |a: &Rect, b: &Rect| a.right() <= b.x + 0.5 || b.right() <= a.x + 0.5 || a.bottom() <= b.y + 0.5 || b.bottom() <= a.y + 0.5;
            assert!((0..fields.len()).all(|i| (0..i).all(|j| apart(&fields[i], &fields[j]))), "{w} {h} {i}: {fields:?}");
        }
    }
}
