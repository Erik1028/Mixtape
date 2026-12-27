use super::*;
use crate::ipod::tests::sample;

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    (ui.can_convert, ui.folders) = (true, vec!["Z:/Zene".into()]);
    ui.set_tracks((0..9).map(|i| Arc::new(Track::named(&format!("s{i}"), "Mono", "Static"))).collect());
    let mut other = sample(Path::new("Y:/"), 6);
    other.refuses = Some("This one is only read".into());
    ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6)), Arc::new(other)]);
    ui.show(View::Songs);
    ui
}

fn drop(ui: &mut Ui, paths: &[&Path]) -> Vec<Act> {
    let mut acts = vec![];
    ui.hold_files(true);
    ui.drop_files(paths.iter().map(|p| p.to_path_buf()).collect(), &mut acts);
    assert!(!ui.files_over);
    acts
}

fn said(ui: &Ui) -> &str {
    &ui.message.as_ref().unwrap().0
}

#[test]
fn into_the_library() {
    let mut ui = ui();
    let folder = std::env::temp_dir();
    let song = Path::new("C:/Új/one.mp3");
    assert!(matches!(&drop(&mut ui, &[&folder, song])[..], [Act::AddFolders(all)] if *all == [folder.clone()]));
    // A song alone: its folder, if that is wanted.
    assert!(drop(&mut ui, &[song, Path::new("C:/Új/two.flac"), Path::new("Z:/Zene/x/y.mp3"), Path::new("C:/other/a.jpg")]).is_empty());
    assert_eq!(ui.dialog.as_ref().unwrap().title, "Add the folder “Új”?");
    // Nothing else is taken meanwhile.
    ui.hold_files(true);
    assert!(!ui.files_over && drop(&mut ui, &[&folder]).is_empty() && said(&ui).contains("question"));
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::AddFolders(all)] if *all == [PathBuf::from("C:/Új")]) && ui.dialog.is_none());
    drop(&mut ui, &[song, Path::new("D:/a/two.flac")]);
    assert_eq!(ui.dialog.as_ref().unwrap().title, "Add 2 folders?");
    ui.key(Key::Escape, &mut acts);
    assert!(ui.dialog.is_none() && acts.len() == 1);
    drop(&mut ui, &[Path::new(if cfg!(windows) { "z:/ZENE/x/y.mp3" } else { "Z:/Zene/x/y.mp3" })]);
    assert_eq!(said(&ui), "The library has it already");
    drop(&mut ui, &[Path::new("C:/other/a.jpg")]);
    assert!(said(&ui).contains("no music") && ui.dialog.is_none());
    ui.set_mini(true);
    assert!(drop(&mut ui, &[&folder]).is_empty() && said(&ui).contains("big window"));
}

#[test]
fn onto_an_ipod() {
    let mut ui = ui();
    ui.show_ipod(0);
    let song = Path::new("C:/Új/one.mp3");
    assert!(matches!(&drop(&mut ui, &[song])[..], [Act::Read(root, all)] if root == Path::new("X:/") && all.len() == 1));
    let read = |n: usize| (0..n).map(|i| Arc::new(Track::named(&format!("n{i}"), "Other", "New"))).collect::<Vec<_>>();
    ui.ask_for_files("X:/".into(), vec![]);
    assert!(said(&ui).contains("no music"));
    // It may have been another page meanwhile: it is this iPod all the same.
    ui.show(View::Songs);
    ui.chosen = "Y:/".into();
    ui.prefs = Some(0);
    ui.ask_for_files("X:/".into(), read(3));
    assert!(ui.question.is_none());
    // As soon as the settings are closed.
    ui.key(Key::Escape, &mut vec![]);
    ui.step(ui.motion.clock);
    assert!(ui.question.as_ref().is_some_and(|q| q.ipod.root == Path::new("X:/") && q.all.order.songs.len() == 3 && q.one.is_none()));
    // And then the next ones, when nothing is being copied or written.
    ui.copying = Some(Progress { to: Some("x".into()), root: "X:/".into(), done: 0, of: 3, ..Progress::default() });
    ui.ask_for_files("X:/".into(), read(5));
    assert_eq!(ui.question.as_ref().unwrap().all.order.songs.len(), 3);
    ui.key(Key::Enter, &mut vec![]);
    ui.step(ui.motion.clock);
    assert!(ui.question.is_none() && said(&ui).contains("when the copying is done"));
    ui.copying = None;
    ui.changing = vec!["X:/".into()];
    ui.step(ui.motion.clock);
    assert!(ui.question.is_none());
    ui.changing.clear();
    ui.step(ui.motion.clock);
    assert_eq!(ui.question.as_ref().unwrap().all.order.songs.len(), 5);
    ui.key(Key::Escape, &mut vec![]);
    ui.ask_for_files("Q:/".into(), read(3));
    assert!(ui.question.is_none() && said(&ui).contains("any more"));
    // From an iPod; and to one that can only be read.
    ui.show_ipod(0);
    assert!(drop(&mut ui, &[Path::new(if cfg!(windows) { "x:/iPod_Control/Music/F00/1.mp3" } else { "X:/iPod_Control/Music/F00/1.mp3" })]).is_empty() && said(&ui).contains("already"));
    ui.show_ipod(1);
    assert!(drop(&mut ui, &[song]).is_empty() && said(&ui) == "This one is only read");
}
