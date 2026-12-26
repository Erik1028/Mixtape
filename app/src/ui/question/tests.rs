use super::*;
use crate::ipod::tests::sample;

/// Five songs here, of which the iPod has the first three as well.
fn ui(change: impl FnOnce(&mut Ipod)) -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let song = |t: &str| Arc::new(Track::named(t, "Verges", "Drive"));
    let mut mp3 = Track::clone(&song("e"));
    mp3.path.set_extension("mp3");
    ui.set_tracks(vec![song("a"), song("b"), song("c"), song("d"), Arc::new(mp3)]);
    ui.can_convert = true;
    let mut ipod = sample(Path::new("X:/"), 6);
    for i in 0..3 {
        let mut t = Track::clone(&ipod.songs[i]);
        (t.title, t.artist, t.album) = (["a", "b", "c"][i].into(), "Verges".into(), "Drive".into());
        ipod.songs[i] = Arc::new(t);
    }
    ipod.playlists.clear();
    change(&mut ipod);
    ui.set_ipods(vec![Arc::new(ipod)]);
    ui
}

fn list(pid: u64, name: &str, songs: Vec<Arc<Track>>) -> List {
    List { pid, name: name.into(), songs, ..List::default() }
}

fn of(ui: &Ui, songs: &[usize]) -> Vec<Arc<Track>> {
    songs.iter().map(|i| ui.here.tracks[*i].clone()).collect()
}

fn lines(ui: &Ui) -> Vec<&str> {
    ui.question.as_ref().unwrap().lines.iter().map(|l| l.0.as_str()).collect()
}

fn order(ui: &mut Ui, one: bool) -> Option<Order> {
    let mut acts = vec![];
    ui.answer(one, &mut acts);
    acts.pop().map(|a| if let Act::Copy(root, order) = a { assert_eq!(root, Path::new("X:/")); order } else { panic!("{a:?}") })
}

/// "+d" is copied, "a" is there.
fn pieces(list: &Wanted) -> String {
    let name = |p: &Piece| match p {
        Piece::New(path) => format!("+{}", path.file_stem().unwrap().to_string_lossy()),
        Piece::There(t) => t.title.clone(),
    };
    list.songs.iter().map(name).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_playlist_goes_with_its_songs() {
    let mut ui = ui(|_| {});
    ui.set_lists(vec![list(1, "Haza", of(&ui, &[3, 0, 4, 3])), list(2, "Üres", vec![])]);
    let key = ui.lists[0].key();
    ui.show(View::Playlist(key.clone()));
    ui.ask();
    assert_eq!(lines(&ui)[0].split(',').next(), Some("2 songs"));
    assert!(lines(&ui)[0].ends_with("1 more is on it already") && lines(&ui)[1].starts_with("1 of them converted") && lines(&ui)[2] == "As a playlist, too: “Haza”");
    let got = order(&mut ui, false).unwrap();
    assert_eq!((got.songs.len(), got.lists.len(), pieces(&got.lists[0]).as_str(), got.lists[0].known), (2, 1, "+d a +e", None));

    // Only one song of it, or what a search has left: that isn't the playlist.
    ui.selected = Some(0);
    ui.ask();
    assert_eq!(lines(&ui).last(), Some(&"Selected: “d”"));
    let a = ui.asked(ui.question.as_ref().unwrap());
    assert!(a.all.h == 220.0 && a.one.is_some_and(|r| r.y > a.all.y + 50.0 + 4.0 * 24.0 && r.bottom() < a.all.bottom()));
    let got = order(&mut ui, true).unwrap();
    assert_eq!((got.songs.len(), got.lists.len()), (1, 0));
    ui.typed("d");
    ui.ask();
    assert_eq!(order(&mut ui, false).unwrap().lists, []);

    // All of them, or one; the empty one is nothing to copy.
    ui.query.clear();
    ui.show(View::Playlists);
    ui.selected = Some(0);
    ui.ask();
    assert_eq!(lines(&ui).last(), Some(&"Selected: “Haza”"));
    assert_eq!((order(&mut ui, true).unwrap().lists.len(), ui.question.is_none()), (1, true));
    ui.selected = Some(1);
    ui.ask();
    assert!(ui.question.as_ref().unwrap().one.is_none());
    assert_eq!(order(&mut ui, false).unwrap().lists.len(), 1);
    // Without ffmpeg those that need it are left out, of the list as well.
    ui.can_convert = false;
    ui.ask();
    assert_eq!(pieces(&order(&mut ui, false).unwrap().lists[0]), "a +e");
}

#[test]
fn a_playlist_that_is_there_already() {
    // There it has b, a, and p4, which this computer doesn't have; c was taken out here.
    let mut ui = ui(|i| i.playlists = vec![List { fixed: true, ..list(7, "Haza", vec![]) }, list(8, "Haza", [1, 2, 4, 0].map(|n| i.songs[n].clone()).to_vec())]);
    ui.set_lists(vec![list(1, "Haza", of(&ui, &[0, 1])), list(2, "Haza", of(&ui, &[2]))]);
    ui.show(View::Playlists);
    ui.selected = Some(0);
    ui.ask();
    assert_eq!(lines(&ui)[..2], ["All the songs are on it already", "2 playlists go too; 1 there becomes as here, but keeps 1 more"]);
    let got = order(&mut ui, false).unwrap();
    assert_eq!(got.lists.iter().map(|l| (pieces(l), l.known)).collect::<Vec<_>>(), [("a b p4".to_string(), Some(8)), ("c".to_string(), None)]);
    // The second of that name isn't the one that is there, even if it goes alone.
    let ipod = ui.ipods[0].0.clone();
    let second = ui.offer(&ipod, None, of(&ui, &[2]), Some(&ui.lists[1].key())).order.lists;
    assert_eq!((second.len(), second[0].known), (1, None));
    // But if only that one is there, it is the first that is new.
    let mut other = Ipod::clone(&ipod);
    other.playlists[1].songs = vec![ipod.songs[2].clone()];
    let known = |i: usize| ui.offer(&other, None, of(&ui, &[0, 1, 2]), Some(&ui.lists[i].key())).order.lists.first().map(|l| l.known);
    assert_eq!((known(0), known(1)), (Some(None), None), "the second is there as it is");
    // What stays may be in it several times.
    other.playlists[1].songs = [4, 1, 4].map(|n| ipod.songs[n].clone()).to_vec();
    let twice = ui.offer(&other, None, of(&ui, &[0, 1]), Some(&ui.lists[0].key())).order.lists.remove(0);
    assert_eq!((pieces(&twice).as_str(), twice.stay), ("a b p4 p4", 2));
    // Alone it is said what stays in it.
    ui.show(View::Playlist(ui.lists[0].key()));
    ui.ask();
    assert_eq!(lines(&ui), ["All the songs are on it already", "The playlist there becomes as here, but keeps 1 more: “Haza”"]);
    // Songs of the playlist that can't be found here now weren't taken out of it.
    ui.lists[0].lost = 1;
    ui.ask();
    assert_eq!(pieces(&order(&mut ui, false).unwrap().lists[0]), "a b c p4");
    ui.lists[0].lost = 0;
    ui.show(View::Playlists);
    ui.selected = Some(0);
    // Nothing is to be copied, so no room is needed. And it stays while only that changes.
    ui.ask();
    let mut there = Ipod::clone(&ui.ipods[0].0);
    there.space = Some((5, 1 << 30));
    ui.set_ipods(vec![Arc::new(there.clone())]);
    assert!(ui.question.as_ref().is_some_and(|q| q.ipod.space == Some((5, 1 << 30))));
    assert_eq!((order(&mut ui, true).unwrap().songs.len(), ui.question.is_none()), (0, true));

    ui.ask();
    there.playlists.pop();
    ui.set_ipods(vec![Arc::new(there.clone())]);
    assert!(ui.question.is_none(), "it says other things now");

    // One whose file is missing there isn't there: it is copied, and the playlist gets the new one.
    let mut dead = there.clone();
    let mut a = Track::clone(&dead.songs[0]);
    a.gone = true;
    dead.songs[0] = Arc::new(a);
    let offer = ui.offer(&dead, None, of(&ui, &[0, 1]), Some(&ui.lists[0].key()));
    assert_eq!((offer.order.songs.len(), offer.there, pieces(&offer.order.lists[0]).as_str()), (1, 1, "+a b"));

    // The same already: there is nothing to do, and the menu says so.
    there.space = Some((0, 1 << 30));
    there.playlists = vec![list(8, "Haza", [0, 1, 4].map(|n| there.songs[n].clone()).to_vec())];
    ui.set_ipods(vec![Arc::new(there)]);
    ui.set_lists(vec![list(1, "Haza", of(&ui, &[0, 1])), list(2, "Más", of(&ui, &[1]))]);
    let ipod = ui.ipods[0].0.clone();
    let (first, second) = (ui.lists[0].key(), ui.lists[1].key());
    let offer = |key: &str| ui.offer(&ipod, None, of(&ui, &[1]), Some(key));
    assert!(!offer(&first).is_any() && offer(&second).is_good());
    ui.show(View::Playlist(first));
    ui.ask();
    assert_eq!(lines(&ui), ["All of these are on it already"]);
    assert!(order(&mut ui, false).is_none() && ui.question.is_some());
}

#[test]
fn songs_without_a_file_and_playlists_of_one_name() {
    let file = std::env::current_exe().unwrap();
    // "a" is twice on the iPod: the first one's file is missing. "p5" has none either, but it is here.
    let mut ui = ui(|ipod| {
        let mut a = Track::clone(&ipod.songs[0]);
        (a.seconds, a.path) = (a.seconds + 1.0, "X:/iPod_Control/Music/F00/9.mp3".into());
        ipod.songs.push(Arc::new(a));
        [0, 5].into_iter().for_each(|i| Arc::make_mut(&mut ipod.songs[i]).gone = true);
        let of = |all: &[usize]| all.iter().map(|i| ipod.songs[*i].clone()).collect::<Vec<_>>();
        ipod.playlists = vec![list(7, "Mix", of(&[6, 1])), list(8, "Mix", of(&[5, 3])), list(9, "Mix", of(&[4]))];
    });
    let ipod = ui.ipods[0].0.clone();
    let here = |i: usize, path: PathBuf| {
        let mut t = Track::clone(&ipod.songs[i]);
        (t.path, t.more, t.gone) = (path, None, false);
        Arc::new(t)
    };
    // One file written in two ways, as two.
    let ours = [here(6, file.clone()), here(5, std::fs::canonicalize(&file).unwrap())];
    ui.set_tracks(ours.to_vec());
    let folder = std::env::temp_dir();
    let all = |ui: &Ui| ui.offer_with(&ipod, Some(&folder), ipod.songs.clone(), &ipod.playlists.iter().collect::<Vec<_>>());
    let lists = |o: &Offer| o.order.lists.iter().map(|l| (l.known, pieces(l))).collect::<Vec<_>>();
    // Three that are new to this computer, and nothing of one goes into another.
    let offer = all(&ui);
    assert_eq!((offer.there, offer.cannot, offer.order.songs.len()), (2, 1, 4));
    assert_eq!(lists(&offer), [(None, "a +1".into()), (None, "p5 +3".into()), (None, "+4".into())]);
    // Two of them are here now: each gets what it lacks itself.
    ui.set_lists(vec![list(1, "Mix", vec![ours[1].clone()]), list(2, "Mix", vec![ours[0].clone()])]);
    assert_eq!(lists(&all(&ui)), [(Some(2), "+1".into()), (Some(1), "+3".into()), (None, "+4".into())]);
    // One playlist alone: its songs that have no file on the iPod weren't offered, but this one is here.
    let one = ui.offer(&ipod, Some(&folder), vec![ipod.songs[3].clone()], Some(&ipod.playlists[1].key()));
    assert_eq!((one.there, one.cannot, lists(&one)), (0, 0, vec![(Some(1), "+3".into())]));
    ui.set_lists(vec![]);
    let one = ui.offer(&ipod, Some(&folder), vec![ipod.songs[3].clone()], Some(&ipod.playlists[1].key()));
    assert_eq!(lists(&one), [(None, "p5 +3".into())]);
}

/// The same way back.
fn back(ui: &mut Ui, one: bool) -> Option<(PathBuf, Order)> {
    let mut acts = vec![];
    ui.answer(one, &mut acts);
    acts.pop().map(|a| if let Act::Fetch(root, folder, order) = a { assert_eq!(root, Path::new("X:/")); (folder, order) } else { panic!("{a:?}") })
}

#[test]
fn songs_of_the_ipod_come_here() {
    let music = std::env::temp_dir();
    let file = std::env::current_exe().unwrap();
    let mut ui = ui(|ipod| {
        Arc::make_mut(&mut ipod.songs[5]).gone = true;
        ipod.playlists = vec![list(7, "Party", vec![ipod.songs[3].clone(), ipod.songs[0].clone(), ipod.songs[3].clone(), ipod.songs[5].clone()]), list(8, "Haza", vec![ipod.songs[1].clone(), ipod.songs[4].clone()]), list(9, "Üres", vec![])];
    });
    // Two are here: "a", whose file is there, and "b", whose file isn't.
    let mut here = of(&ui, &[0, 1, 2]);
    Arc::make_mut(&mut here[0]).path = file.clone();
    ui.set_tracks(here.clone());
    ui.set_lists(vec![list(3, "Haza", vec![here[1].clone()])]);

    // Here there is no such button; there, without a folder, it says so.
    assert!(ui.places().to_here.is_none());
    ui.show_ipod(0);
    let r = ui.places().to_here.unwrap();
    let press = |ui: &mut Ui| {
        ui.mouse_down((r.x + 5.0, r.y + 5.0), false, &mut vec![]);
        ui.question.is_some()
    };
    assert!(!press(&mut ui) && ui.message.as_ref().unwrap().0.starts_with("Choose your music folder"));
    ui.folders = vec!["X:/Zene".into()];
    assert!(!press(&mut ui) && ui.message.as_ref().unwrap().0.starts_with("The music folder is on an iPod"));
    ui.folders = vec![music.join("no such folder")];
    assert!(!press(&mut ui) && ui.message.as_ref().unwrap().0.starts_with("The music folder isn't there"));
    ui.folders = vec![music.clone(), "Y:/".into()];
    ui.changing = vec!["X:/".into()];
    assert!(!press(&mut ui));
    ui.changing.clear();
    ui.scanning = Some((3, 9));
    assert!(!press(&mut ui) && ui.message.as_ref().unwrap().0.contains("still being read"));
    ui.scanning = None;

    // One is here, one has no file there, of two there is something alike.
    assert!(press(&mut ui));
    let first = format!("By artist and album, into {}", music.display());
    assert_eq!(lines(&ui), ["4 songs, about 1 MB  ·  1 more is here already", &first, "1 can't be: its file is missing on the iPod", "2 have one like them here, but not quite the same"]);
    let (folder, got) = back(&mut ui, false).unwrap();
    assert_eq!((folder, got.songs.len(), got.lists.len()), (music.clone(), 4, 0));
    // It takes no notice of an iPod that can't be written to; and the other way there is nothing to be asked.
    ui.selected = Some(0);
    let mut ipod = Ipod::clone(&ui.ipods[0].0);
    ipod.refuses = Some("Not this one".into());
    ui.set_ipods(vec![Arc::new(ipod)]);
    assert!(press(&mut ui));

    // Its playlists: a new one, in its order, each song once; and one that is here only gets what it lacks.
    ui.question = None;
    ui.open_tab(3);
    assert!(press(&mut ui));
    assert_eq!(lines(&ui).last(), Some(&"2 playlists come too; 1 here gets what it is lacking"));
    let (_, got) = back(&mut ui, false).unwrap();
    assert_eq!(got.lists.iter().map(|l| (l.name.as_str(), l.known, pieces(l))).collect::<Vec<_>>(), [("Party", None, "+3 a".into()), ("Haza", Some(3), "+4".into())]);
    ui.selected = Some(1); // Haza
    assert!(press(&mut ui));
    assert_eq!(ui.question.as_ref().unwrap().one.as_ref().unwrap().0.order.lists.len(), 1);
    let (_, got) = back(&mut ui, true).unwrap();
    assert_eq!((got.songs.len(), got.lists.len()), (2, 1));

    // By the menu: a song that is here, one that isn't, and all there is.
    ui.open_tab(0);
    let item = |ui: &mut Ui, title: &str| {
        let Rows::Songs(songs) = &ui.rows else { panic!() };
        ui.selected = songs.iter().position(|t| t.title == title);
        ui.menu_by_key();
        ui.menu_texts().into_iter().find(|t| t.contains("computer"))
    };
    assert_eq!([item(&mut ui, "a"), item(&mut ui, "b"), item(&mut ui, "p5")], [Some("-On this computer already".into()), Some("Copy to this computer…".into()), Some("-Copy to this computer…".into())]);
    ui.close_menu();
    ui.fetch_all(Path::new("X:/"));
    assert_eq!(back(&mut ui, false).map(|(_, got)| (got.songs.len(), got.lists.len())), Some((4, 2)));
    // Before songs are deleted that are only there.
    let mut ipod = Ipod::clone(&ui.ipods[0].0);
    ipod.refuses = None;
    ui.set_ipods(vec![Arc::new(ipod)]);
    let i = if let Rows::Songs(songs) = &ui.rows { songs.iter().position(|t| t.title == "b").unwrap() } else { panic!() };
    ui.selected = Some(i);
    ui.key(Key::Delete, &mut vec![]);
    let r = ui.dialog_other().unwrap();
    ui.mouse_down((r.x + 5.0, r.y + 5.0), false, &mut vec![]);
    assert_eq!((ui.dialog.is_none(), lines(&ui)[0].starts_with("“b”, about")), (true, true));
    ui.question = None;

    // While it goes on, nothing else begins, and the iPod stays.
    ui.copying = Some(Progress { to: None, root: "X:/".into(), done: 0, of: 2, title: String::new(), stopping: false });
    assert!(!press(&mut ui));
    let mut acts = vec![];
    ui.eject("X:/".into(), &mut acts);
    assert!(acts.is_empty() && ui.message.as_ref().unwrap().0 == "Songs are still being copied from it" && !ui.may_change(&Some("X:/".into())));
}
