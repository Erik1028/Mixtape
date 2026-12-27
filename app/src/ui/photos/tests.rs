use super::*;
use crate::album;
use crate::ipod::tests::sample;
use std::sync::atomic::AtomicBool;

fn film(root: &Path, title: &str) -> Arc<Track> {
    let mut t = Track::named(title, "", "");
    (t.path, t.film, t.seconds) = (root.join(format!("{title}.m4v")), true, 90.0);
    (t.id, t.more) = (title.len() as u32 + 90, Some(Box::default()));
    Arc::new(t)
}

/// An iPod with so many photos, really there, and two videos.
fn ui(name: &str, n: u32) -> (Ui, PathBuf) {
    let root = album::tests::ipod(&format!("ui-{name}"));
    for i in 0..n {
        image::RgbImage::from_pixel(40 + i, 30, image::Rgb([i as u8 * 9, 90, 200])).save(root.join(format!("p{i:02}.png"))).unwrap();
    }
    if n > 0 {
        assert_eq!(album::add(&root, std::slice::from_ref(&root), &AtomicBool::new(false), &|_| {}).copied, n as usize);
    }
    let mut ipod = sample(&root, 6);
    ipod.photos = Some(Arc::new(Album::read(&root, mixtape_core::device::Generation::Video).unwrap()));
    (ipod.shows_videos, ipod.videos) = (true, vec![film(&root, "Zebra"), film(&root, "Alma")]);
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.set_tracks(vec![Arc::new(Track::named("s", "Mono", "Static"))]);
    ui.set_ipods(vec![Arc::new(ipod), Arc::new(sample(Path::new("Y:/"), 6))]);
    ui.show_ipod(0);
    (ui, root)
}

fn click(ui: &mut Ui, p: (f32, f32), double: bool) -> Vec<Act> {
    let mut acts = vec![];
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, double, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn press(ui: &mut Ui, key: Key) -> Vec<Act> {
    let mut acts = vec![];
    ui.key(key, &mut acts);
    acts
}

fn middle(ui: &Ui, i: usize) -> (f32, f32) {
    let r = ui.card(ui.places().list, i);
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn open(ui: &mut Ui, view: &View) {
    let i = ui.tabs().iter().position(|t| t == view).unwrap();
    let r = ui.places().tabs[i];
    click(ui, (r.x + 9.0, r.y + 9.0), false);
    assert_eq!(&ui.view, view);
}

/// Painted, with whatever pictures it asks for.
fn paint(ui: &mut Ui) {
    let (w, h) = ui.size;
    let (mut pixels, mut text) = (vec![0; (w * h * 4.0) as usize], crate::text::Text::new());
    for _ in 0..2 {
        ui.paint(&mut Canvas::new(&mut pixels, w as u32, h as u32, &mut text).unwrap());
        for wish in ui.missing() {
            let made = crate::cover::made(&wish);
            assert!(made.is_some() || matches!(wish.of, Shown::Song(_)));
            ui.set_thumb(wish.key, made);
        }
    }
}

#[test]
fn only_an_ipod_that_shows_them_has_tabs_for_them() {
    let (mut ui, root) = ui("tabs", 0);
    let has = |ui: &Ui| [View::Videos, View::Photos].map(|v| ui.tabs().contains(&v));
    assert_eq!(has(&ui), [true, true]);
    open(&mut ui, &View::Photos);
    paint(&mut ui);
    assert!(ui.is_bare() && ui.places().new_list.is_some());
    ui.show_ipod(1);
    assert_eq!((has(&ui), ui.view != View::Photos), ([false, false], true));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn some_are_chosen_and_go() {
    let (mut ui, root) = ui("choose", 9);
    open(&mut ui, &View::Photos);
    paint(&mut ui);
    assert!(ui.is_grid() && ui.photos().len() == 9);
    // One click chooses, it doesn't open.
    let at = middle(&ui, 2);
    assert!(click(&mut ui, at, false).is_empty() && ui.selected == Some(2) && !ui.has_viewer());
    ui.control = true;
    let at = middle(&ui, 4);
    click(&mut ui, at, false);
    ui.control = false;
    assert_eq!(ui.chosen_rows(), [2, 4]);
    paint(&mut ui);
    assert!(ui.has_bar());
    assert!(press(&mut ui, Key::Delete).is_empty());
    assert_eq!(ui.dialog.as_ref().unwrap().title, "Delete 2 photos?");
    let two = [ui.photos()[2], ui.photos()[4]];
    assert!(matches!(&press(&mut ui, Key::Enter)[..], [Act::Change(Some(r), Change::DeletePhotos(all))] if *r == root && all[..] == two));
    press(&mut ui, Key::All);
    assert_eq!(ui.chosen_rows().len(), 9);
    // By their day they can be found; not by anything else.
    ui.typed("99999");
    assert_eq!(ui.photos().len(), 0);
    paint(&mut ui);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_large_one() {
    let (mut ui, root) = ui("large", 7);
    open(&mut ui, &View::Photos);
    let at = middle(&ui, 1);
    click(&mut ui, at, false);
    click(&mut ui, at, true);
    assert!(ui.has_viewer() && ui.selected == Some(1));
    paint(&mut ui);
    press(&mut ui, Key::Right);
    assert_eq!(ui.selected, Some(2));
    ui.wheel(1.0, &mut vec![]);
    assert_eq!(ui.selected, Some(1));
    press(&mut ui, Key::End);
    press(&mut ui, Key::Right);
    assert_eq!(ui.selected, Some(6));
    press(&mut ui, Key::Home);
    press(&mut ui, Key::Left);
    assert_eq!(ui.selected, Some(0));
    let (_, [before, after], close) = ui.viewer_places();
    let into = |r: Rect| (r.x + 9.0, r.y + 9.0);
    // There is none before the first one.
    click(&mut ui, into(before), false);
    assert_eq!((ui.selected, ui.has_viewer()), (Some(0), true));
    click(&mut ui, into(after), false);
    assert_eq!(ui.selected, Some(1));
    paint(&mut ui);
    // The strip over it still works, what is under it doesn't.
    let list = middle(&ui, 5);
    click(&mut ui, list, false);
    assert_eq!((ui.selected, ui.has_viewer()), (Some(1), true));
    press(&mut ui, Key::Delete);
    assert_eq!(ui.dialog.as_ref().unwrap().title, "Delete this photo?");
    press(&mut ui, Key::Escape);
    assert!(ui.dialog.is_none() && ui.has_viewer());
    click(&mut ui, into(close), false);
    assert!(!ui.has_viewer() && ui.view == View::Photos);
    press(&mut ui, Key::Enter);
    assert!(ui.has_viewer());
    press(&mut ui, Key::Escape);
    assert!(!ui.has_viewer());
    // When the last one is gone while it is large, there is nothing to look at.
    ui.open_viewer(3);
    let gone = sample(Path::new("Y:/"), 6);
    ui.set_ipods(vec![Arc::new(gone)]);
    paint(&mut ui);
    assert!(!ui.has_viewer());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn more_of_them() {
    let (mut ui, root) = ui("more", 1);
    open(&mut ui, &View::Photos);
    let r = ui.places().new_list.unwrap();
    click(&mut ui, (r.x + 9.0, r.y + 9.0), false);
    assert_eq!(ui.menu_texts(), ["Add photos…", "Add a whole folder…"]);
    assert!(matches!(&press(&mut ui, Key::Down)[..], []));
    assert!(matches!(&press(&mut ui, Key::Enter)[..], [Act::ChooseMore(r, Kind::Photos, _)] if *r == root));
    let drop = |ui: &mut Ui, paths: &[&str]| {
        let mut acts = vec![];
        ui.hold_files(true);
        ui.drop_files(paths.iter().map(PathBuf::from).collect(), &mut acts);
        acts
    };
    // A photo that is there: it isn't looked for on its own page what to do with it.
    let own = root.join("p00.png");
    let here = std::env::temp_dir().join(format!("mixtape-more-{}.png", std::process::id()));
    std::fs::copy(&own, &here).unwrap();
    let here = here.to_string_lossy().into_owned();
    assert!(matches!(&drop(&mut ui, &[&here])[..], [Act::AddMore(r, Kind::Photos, all)] if *r == root && all.len() == 1));
    assert!(drop(&mut ui, &["C:/a.mp3"]).is_empty() && ui.message.as_ref().unwrap().0.contains("no pictures"));
    assert!(drop(&mut ui, &[&own.to_string_lossy()]).is_empty() && ui.message.as_ref().unwrap().0.contains("on an iPod"));
    open(&mut ui, &View::Songs);
    assert!(drop(&mut ui, &[&here]).is_empty());
    assert_eq!(ui.dialog.as_ref().unwrap().title, "Copy 1 photo to “ANNAIPOD”?");
    assert!(matches!(&press(&mut ui, Key::Enter)[..], [Act::AddMore(_, Kind::Photos, _)]));
    // One that shows none says so.
    ui.show_ipod(1);
    assert!(drop(&mut ui, &[&here]).is_empty() && ui.message.as_ref().unwrap().0.contains("no photos") && ui.dialog.is_none());
    let _ = (std::fs::remove_dir_all(root), std::fs::remove_file(here));
}

#[test]
fn videos_are_a_list_of_their_own() {
    let (mut ui, root) = ui("films", 0);
    open(&mut ui, &View::Videos);
    paint(&mut ui);
    let titles = |ui: &Ui| if let Rows::Songs(s) = &ui.rows { s.iter().map(|t| t.title.clone()).collect::<Vec<_>>() } else { vec![] };
    assert_eq!(titles(&ui), ["Alma", "Zebra"]);
    ui.choose(Some(1));
    // Only this one: the next video doesn't start by itself.
    assert!(matches!(&press(&mut ui, Key::Enter)[..], [Act::Play(all, 0)] if all.len() == 1 && all[0].title == "Zebra"));
    let l = ui.places();
    ui.mouse_right((l.list.x + 60.0, l.list.y + 9.0));
    assert_eq!(ui.menu_texts(), ["Play", "Edit info…", "Show in folder", "Delete from the iPod…"]);
    press(&mut ui, Key::Escape);
    press(&mut ui, Key::All);
    paint(&mut ui);
    press(&mut ui, Key::Delete);
    assert_eq!(ui.dialog.as_ref().unwrap().title, "Delete 2 videos?");
    assert!(matches!(&press(&mut ui, Key::Enter)[..], [Act::Change(Some(_), Change::DeleteSongs(all))] if all.len() == 2));
    // They are no songs anywhere else.
    open(&mut ui, &View::Songs);
    assert!(titles(&ui).iter().all(|t| t != "Alma"));
    let _ = std::fs::remove_dir_all(root);
}
