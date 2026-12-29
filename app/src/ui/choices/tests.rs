use super::*;
use crate::doctor::{Named, Stray};
use crate::ipod::tests::sample;
use crate::ui::device::Does;
use crate::ui::pages::Spot;

fn device(root: &str) -> Ipod {
    let mut ipod = sample(Path::new(root), 5);
    (ipod.facts.writable, ipod.facts.kept, ipod.facts.used) = (true, [Some(1_700_000_000), Some(1_600_000_000)], [1 << 30, 1 << 28, 0]);
    ipod
}

fn ui_of(ipod: Ipod) -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.set_ipods(vec![Arc::new(ipod)]);
    ui.show_ipod(0);
    ui.open_page(View::Device);
    ui
}

fn ui() -> Ui {
    ui_of(device("X:/"))
}

fn root() -> PathBuf {
    "X:/".into()
}

fn click(ui: &mut Ui, r: Rect) -> Vec<Act> {
    let (mut acts, p) = (vec![], (r.x + r.w / 2.0, r.y + r.h / 2.0));
    assert!(r.w > 0.0);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn press(ui: &mut Ui, keys: &[Key]) -> Vec<Act> {
    let mut acts = vec![];
    keys.iter().for_each(|k| ui.key(*k, &mut acts));
    acts
}

/// The button on the page for that.
fn does(ui: &mut Ui, what: Does) -> Vec<Act> {
    let i = (0..12).find(|i| ui.does(*i) == Some(what)).unwrap_or_else(|| panic!("{what:?} is off"));
    let find = |ui: &Ui| ui.laid_out(ui.places().list).0.into_iter().find(|s| s.0 == Spot::Do(i)).unwrap().1;
    ui.target = (find(ui).y - ui.places().list.y).max(0.0);
    ui.settle();
    let r = find(ui);
    click(ui, r)
}

fn at(ui: &Ui) -> Spots {
    let d = ui.dialog.as_ref().expect("a dialog");
    ui.choice_spots(d, d.choices.as_ref().expect("choices"))
}

fn all(ui: &Ui) -> &Choices {
    ui.dialog.as_ref().unwrap().choices.as_ref().unwrap()
}

/// Its row, and the button in it.
fn row(ui: &Ui, i: usize) -> (Rect, Rect) {
    let r = at(ui).choices.unwrap().rows.iter().find(|r| r.0 == i).expect("it is seen").1;
    (Rect::new(r.x, r.y, 40.0, r.h), ui.more_button(all(ui), i, r).unwrap_or_default())
}

fn title(ui: &Ui) -> &str {
    ui.dialog.as_ref().map_or("", |d| &d.title)
}

fn said(ui: &Ui) -> &str {
    ui.message.as_ref().map_or("", |m| &m.0)
}

fn paint(ui: &mut Ui) {
    let (w, h) = (ui.size.0 as u32, ui.size.1 as u32);
    let mut text = crate::text::Text::new();
    ui.paint(&mut Canvas::new(&mut vec![0; (w * h * 4) as usize], w, h, &mut text).unwrap());
}

fn named(names: &[&str]) -> Vec<Named> {
    let one = |n: &&str| {
        let mut one = Named::default();
        one.name = n.to_string();
        one
    };
    names.iter().map(one).collect()
}

pub fn found() -> Found {
    let stray = |n: &str| Stray { location: format!(":iPod_Control:Music:F03:{n}"), size: 5_000_000, name: String::new() };
    Found {
        songs: 40,
        missing: named(&["a", "b"]),
        copies: vec![(named(&["c"]).remove(0), named(&["c", "c"]))],
        strays: ["1.mp3", "2.mp3"].map(stray).to_vec(),
        short: named(&["d"]),
        untagged: named(&["e"]),
        gaps: (0..60).map(|i| (format!("Album {i}"), "3–4".into())).collect(),
    }
}

fn check(ui: &mut Ui, found: Found) {
    let acts = does(ui, Does::Check);
    assert!(matches!(&acts[..], [Act::Care(r, Care::Check)] if *r == root()) && ui.is_looking() && all_buttons(ui) == (true, false, false));
    ui.told(&root(), &Care::Check, Ok(Seen::Found(found)));
}

fn all_buttons(ui: &Ui) -> (bool, bool, bool) {
    let b = ui.dialog.as_ref().unwrap().buttons();
    (b.0.is_some(), b.1.is_some(), b.2.is_some())
}

#[test]
fn the_doctor() {
    let mut ui = ui();
    check(&mut ui, found());
    assert_eq!(all(&ui).rows.iter().map(|r| r.on).collect::<Vec<_>>(), [Some(true), Some(false), Some(false), None, None, None]);
    assert_eq!(all(&ui).rows[1].note, "2 more copies of 1 song. The best file stays, in every playlist and with all plays.");
    // What it is about, and back.
    let (_, button) = row(&ui, 2);
    assert!(click(&mut ui, button).is_empty());
    assert_eq!((all(&ui).open, &all(&ui).rows[2].more[0]), (Some(2), &("F03\\1.mp3".to_string(), "5 MB".to_string())));
    paint(&mut ui);
    let back = at(&ui).cancel;
    click(&mut ui, back);
    assert!(all(&ui).open.is_none() && title(&ui) == "Library Doctor");
    // A click beside it doesn't throw away what took long to find.
    click(&mut ui, Rect::new(300.0, 700.0, 4.0, 4.0));
    assert!(ui.dialog.is_some());
    let (r, _) = row(&ui, 1);
    click(&mut ui, r);
    press(&mut ui, &[Key::Down, Key::Space]);
    assert_eq!(all(&ui).chosen().collect::<Vec<_>>(), [1]);
    let go = at(&ui).go;
    let acts = click(&mut ui, go);
    let [Act::Change(Some(r), Change::Cure(cure))] = &acts[..] else { panic!() };
    assert!(*r == root() && cure.missing.is_empty() && cure.copies.len() == 1 && cure.strays.is_empty() && ui.dialog.is_none());

    // The gaps are many: the wheel and the keys go through them.
    check(&mut ui, found());
    press(&mut ui, &[Key::End, Key::Right]);
    let seen = at(&ui).choices.unwrap().rows.len();
    press(&mut ui, &[Key::PageDown, Key::Down]);
    assert!(all(&ui).open == Some(5) && all(&ui).first > 10 && seen > 10);
    let list = at(&ui).choices.unwrap().list;
    ui.mouse_moved((list.x + 9.0, list.y + 9.0), &mut vec![]);
    ui.wheel(-99.0, &mut vec![]);
    assert_eq!(all(&ui).first, 60 - seen);
    ui.wheel(99.0, &mut vec![]);
    assert_eq!(all(&ui).first, 0);
    press(&mut ui, &[Key::Enter]);
    assert!(all(&ui).open.is_none());
    press(&mut ui, &[Key::Escape]);
    assert!(ui.dialog.is_none());

    // Most of the songs are missing: something else is wrong, so that isn't chosen from the start.
    check(&mut ui, Found { songs: 3, missing: named(&["a", "b"]), ..Found::default() });
    assert!(all(&ui).rows[0].on == Some(false) && press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_some());
    press(&mut ui, &[Key::Escape]);
    check(&mut ui, Found { songs: 3, ..Found::default() });
    paint(&mut ui);
    assert!(all_buttons(&ui) == (true, false, false) && press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_none());
}

#[test]
fn an_ipod_that_is_only_read() {
    let mut ipod = device("X:/");
    (ipod.refuses, ipod.system, ipod.facts.writable) = (Some("It runs Encore OS".into()), Some("Encore OS 1".into()), false);
    let mut ui = ui_of(ipod);
    assert!((0..12).filter_map(|i| ui.does(i)).all(|d| !matches!(d, Does::Tidy | Does::GoBack)));
    check(&mut ui, found());
    assert!(all(&ui).rows.iter().all(|r| r.on.is_none()) && all_buttons(&ui) == (true, false, false) && !ui.dialog.as_ref().unwrap().is_any_chosen());
    assert!(all(&ui).rows[2].note.contains("but Encore OS 1 plays them all the same"));
    press(&mut ui, &[Key::Escape]);
    // Notes are no songs.
    assert!(matches!(&does(&mut ui, Does::Notes)[..], [Act::Care(_, Care::Notes)]));
    // Its list is damaged: there is nothing to look through, but a way back.
    let mut ipod = device("X:/");
    (ipod.refuses, ipod.trouble) = (Some("damaged".into()), Some("damaged".into()));
    let mut ui = ui_of(ipod);
    assert!((0..12).filter_map(|i| ui.does(i)).eq([Does::Notes, Does::GoBack, Does::Show, Does::Report]));
    does(&mut ui, Does::GoBack);
    assert!(matches!(&press(&mut ui, &[Key::Enter])[..], [Act::Change(Some(_), Change::Restore { first: false, age: 1_700_000_000 })]));
}

#[test]
fn tidying_and_going_back() {
    let mut ui = ui();
    let track = |artist: &str, title: &str| mixtape_core::read::Track { artist: Some(artist.into()), title: Some(title.into()), ..Default::default() };
    let tracks = vec![track("Ákos", "a"), track("Ákos", "b"), track("akos ", "c"), track("ákos", "d")];
    let fixes = tidy::plan(&tracks);
    assert!(matches!(&does(&mut ui, Does::Tidy)[..], [Act::Care(_, Care::Tidy)]));
    ui.told(&root(), &Care::Tidy, Ok(Seen::Tidy(fixes.clone(), tracks.clone())));
    paint(&mut ui);
    assert!(ui.dialog.as_ref().unwrap().button.starts_with("Tidy ") && all(&ui).rows.len() == fixes.len() && !fixes.is_empty());
    let (r, _) = row(&ui, 0);
    click(&mut ui, r);
    let left: Vec<Fix> = fixes[1..].to_vec();
    let n = tidy::many(&tracks, &left);
    assert_eq!(ui.dialog.as_ref().unwrap().button, if n == 0 { "Tidy".to_string() } else { format!("Tidy {}", count(n, "song")) });
    click(&mut ui, r);
    assert!(matches!(&press(&mut ui, &[Key::Enter])[..], [Act::Change(Some(_), Change::Tidy(all))] if *all == fixes));
    does(&mut ui, Does::Tidy);
    ui.told(&root(), &Care::Tidy, Ok(Seen::Tidy(vec![], tracks)));
    assert_eq!(all_buttons(&ui), (true, false, false));
    press(&mut ui, &[Key::Escape]);

    does(&mut ui, Does::GoBack);
    assert_eq!(all(&ui).rows.iter().map(|r| r.on).collect::<Vec<_>>(), [Some(true), Some(false)]);
    press(&mut ui, &[Key::Down, Key::Down, Key::Space]);
    assert!(matches!(&press(&mut ui, &[Key::Enter])[..], [Act::Change(Some(_), Change::Restore { first: true, age: 1_600_000_000 })]));
    // While its list is being written, the last copy becomes another one: it can't be asked, nor answered.
    does(&mut ui, Does::GoBack);
    ui.changing = vec![root()];
    assert!(press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_some() && said(&ui).contains("being written"));
    press(&mut ui, &[Key::Escape]);
    assert!(does(&mut ui, Does::GoBack).is_empty() && ui.dialog.is_none());
    ui.changing = vec![];
    // Nothing of that while songs are copied to it.
    ui.copying = Some(Progress { to: Some("X".into()), root: root(), done: 1, of: 2, ..Progress::default() });
    assert!(does(&mut ui, Does::GoBack).is_empty() && does(&mut ui, Does::Check).is_empty() && ui.dialog.is_none() && said(&ui).contains("being copied"));
    ui.copying = None;
    // There was only one change so far.
    let mut one = device("X:/");
    one.facts.kept = [Some(5), Some(5)];
    let mut ui = ui_of(one);
    does(&mut ui, Does::GoBack);
    assert_eq!(all(&ui).rows.len(), 1);
}

fn note(name: &str, text: &str) -> Note {
    Note { file: format!("{name}.txt"), name: name.into(), text: text.into(), size: text.len() as u64 }
}

#[test]
fn notes_are_read_and_written() {
    let mut ui = ui();
    let notes = vec![note("Egy", "első\nmásodik"), note("Hosszú", &"szó ".repeat(2000))];
    does(&mut ui, Does::Notes);
    // Another iPod's, or an answer to another question.
    ui.told(Path::new("Y:/"), &Care::Notes, Ok(Seen::Notes(notes.clone())));
    ui.told(&root(), &Care::Check, Ok(Seen::Notes(notes.clone())));
    assert!(ui.is_looking());
    ui.told(&root(), &Care::Notes, Ok(Seen::Notes(notes.clone())));
    assert!(!ui.is_looking() && all(&ui).rows[1].right == "too long" && all(&ui).rows[0].note == "első");
    // One is opened, and written on.
    press(&mut ui, &[Key::Down, Key::Enter]);
    paint(&mut ui);
    press(&mut ui, &[Key::Down, Key::End, Key::Enter]);
    ui.typed("harmadik\r\nnegyedik");
    paint(&mut ui);
    // To leave it takes two steps now.
    press(&mut ui, &[Key::Escape]);
    assert!(title(&ui) == "Note" && ui.dialog.as_ref().unwrap().warns);
    let text = "első\nmásodik\nharmadik\nnegyedik";
    ui.control = true;
    let acts = press(&mut ui, &[Key::Enter]);
    ui.control = false;
    let [Act::Care(_, care @ Care::Note(Some(was), name, now))] = &acts[..] else { panic!("{}", title(&ui)) };
    assert_eq!((was, name.as_str(), now.as_str()), (&notes[0], "Egy", text));
    // It didn't work: what was written is still there.
    ui.told(&root(), care, Err("full".into()));
    assert_eq!((said(&ui), title(&ui), ui.dialog.as_ref().unwrap().pad.as_ref().unwrap().field.text().as_str()), ("full", "Note", text));
    // Nor is it lost when the iPod goes; but it can't be written then.
    ui.set_ipods(vec![]);
    let go = |ui: &mut Ui| {
        ui.control = true;
        let acts = press(ui, &[Key::Enter]);
        ui.control = false;
        acts
    };
    assert!(go(&mut ui).is_empty() && title(&ui) == "Note" && said(&ui).contains("isn't there"));
    ui.set_ipods(vec![Arc::new(device("X:/"))]);
    let acts = go(&mut ui);
    let [Act::Care(_, care)] = &acts[..] else { panic!() };
    ui.told(&root(), care, Ok(Seen::Notes(notes.clone())));
    assert_eq!(title(&ui), "Notes on the iPod");

    // A new one: it needs a name. The mouse goes from one field to the other.
    let new_button = at(&ui).other.unwrap();
    click(&mut ui, new_button);
    assert!(title(&ui) == "New note" && go(&mut ui).is_empty() && ui.dialog.is_some());
    ui.typed("Név");
    press(&mut ui, &[Key::Tab]);
    ui.typed("a b\tc");
    paint(&mut ui);
    assert!(matches!(&go(&mut ui)[..], [Act::Care(_, Care::Note(None, name, text))] if name == "Név" && text == "a b c"));
    // A click beside it is nothing. Nobody waits for it any more, but it failed: here it is again.
    let new = Care::Note(None, "Név".into(), "a b c".into());
    let beside = Rect::new(300.0, 700.0, 4.0, 4.0);
    click(&mut ui, beside);
    assert!(ui.is_looking());
    press(&mut ui, &[Key::Escape]);
    assert!(ui.dialog.is_none());
    ui.message = None;
    ui.told(&root(), &new, Err("full".into()));
    assert!(title(&ui) == "New note" && said(&ui) == "full" && ui.dialog.as_ref().unwrap().pad.as_ref().unwrap().field.text() == "a b c");
    // The iPod goes while it is being written: the text stays.
    assert_eq!(go(&mut ui).len(), 1);
    ui.set_ipods(vec![]);
    ui.told(&root(), &new, Err("gone".into()));
    assert!(title(&ui) == "New note" && said(&ui) == "gone");
    // Another iPod has its letter now: it isn't for that one.
    let mut other = device("X:/");
    other.facts.whose = "another".into();
    ui.set_ipods(vec![Arc::new(other)]);
    assert!(go(&mut ui).is_empty() && title(&ui) == "New note" && said(&ui).contains("another iPod"));
    ui.set_ipods(vec![Arc::new(device("X:/"))]);
    // One that was written, though nobody waited for it, doesn't come back.
    go(&mut ui);
    press(&mut ui, &[Key::Escape]);
    ui.told(&root(), &new, Ok(Seen::Notes(notes.clone())));
    assert!(ui.dialog.is_none() && ui.aside.is_empty() && ui.unwritten.is_empty());

    // Two are written, and something else is asked meanwhile: the one that failed comes when that is over.
    let write = |ui: &mut Ui, name: &str| {
        ui.dialog = Some(Dialog { whose: Some(String::new()), ..Dialog::of_note(Some(root()), None, notes.clone()) });
        ui.typed(name);
        assert_eq!(go(ui).len(), 1);
        press(ui, &[Key::Escape]);
        Care::Note(None, name.into(), "".into())
    };
    let (one, two) = (write(&mut ui, "One"), write(&mut ui, "Two"));
    ui.dialog = Some(Dialog::of_notes(Some(root()), notes.clone()));
    ui.told(&root(), &one, Err("full".into()));
    ui.told(&root(), &two, Ok(Seen::Notes(notes.clone())));
    assert!(title(&ui) == "Notes on the iPod" && ui.aside.is_empty() && !ui.bring_back());
    ui.set_scale(1.0);
    press(&mut ui, &[Key::Escape]);
    assert!(ui.dialog.is_none() && ui.bring_back() && title(&ui) == "New note" && ui.dialog.as_ref().unwrap().lines[0].field.text() == "One");
    // The window stays open once for what isn't saved, and again if more was written.
    assert!(ui.keeps_open() && ui.dialog.as_ref().unwrap().warns && !ui.keeps_open());
    ui.typed("!");
    assert!(ui.keeps_open() && !ui.keeps_open());
    let failed = ui.dialog.take().unwrap();
    assert!(!ui.keeps_open());
    ui.unwritten.push(Box::new(Dialog { warns: false, ..failed }));
    assert!(ui.keeps_open() && title(&ui) == "New note" && !ui.keeps_open());
    ui.dialog = Some(Dialog::of_note(Some(root()), Some(notes[0].clone()), notes.clone()));
    assert!(!ui.keeps_open());
    // One that is begun while the iPod is away is for the iPod that was there.
    ui.dialog = Some(Dialog { whose: Some(String::new()), ..Dialog::of_notes(Some(root()), notes.clone()) });
    paint(&mut ui);
    click(&mut ui, new_button);
    ui.typed("Név");
    ui.set_ipods(vec![]);
    assert!(go(&mut ui).is_empty() && said(&ui).contains("isn't there"));
    ui.set_ipods(vec![Arc::new(device("X:/"))]);
    assert_eq!(go(&mut ui).len(), 1);
    ui.dialog = None;

    // One goes, but not by a key too many.
    ui.show_ipod(0);
    ui.open_page(View::Device);
    does(&mut ui, Does::Notes);
    ui.told(&root(), &Care::Notes, Ok(Seen::Notes(notes.clone())));
    let (_, cross) = row(&ui, 1);
    click(&mut ui, cross);
    assert!(title(&ui).contains("“Hosszú”") && press(&mut ui, &[Key::Enter]).is_empty() && title(&ui) == "Notes on the iPod");
    press(&mut ui, &[Key::End, Key::Delete, Key::Tab]);
    assert!(matches!(&press(&mut ui, &[Key::Enter])[..], [Act::Care(_, Care::NoteOut(n))] if *n == notes[1]));
    ui.told(&root(), &Care::NoteOut(notes[1].clone()), Ok(Seen::Notes(vec![])));
    paint(&mut ui);
    assert!(all(&ui).rows.is_empty() && press(&mut ui, &[Key::Enter]).is_empty() && ui.dialog.is_none());
}

/// The other half of a double click isn't meant for what the first one has brought up: the window goes by this.
#[test]
fn a_click_that_changes_what_is_asked() {
    let mut ui = ui();
    // Does it change what is asked?
    let changes = |ui: &mut Ui, r: Rect| {
        let was = ui.answering();
        click(ui, r);
        was != ui.answering()
    };
    let was = ui.answering();
    does(&mut ui, Does::Check);
    assert!(was != ui.answering());
    ui.told(&root(), &Care::Check, Ok(Seen::Found(found())));
    let ((r, show), go) = (row(&ui, 0), at(&ui).go);
    assert!(!changes(&mut ui, r) && !changes(&mut ui, r) && changes(&mut ui, show));
    let back = at(&ui).cancel;
    // It lies over the button that puts things right.
    assert!(back.x < go.right() && go.x < back.right() && changes(&mut ui, back));
    ui.dialog = Some(Dialog::of_note(Some(root()), None, vec![]));
    ui.typed("a");
    let cancel = ui.spots(ui.dialog.as_ref().unwrap()).cancel;
    assert!(changes(&mut ui, cancel) && ui.dialog.as_ref().unwrap().warns);
    // What is written then is to be warned of again.
    ui.typed("b");
    assert!(!ui.dialog.as_ref().unwrap().warns);
    press(&mut ui, &[Key::Escape]);
    assert!(ui.dialog.as_ref().unwrap().warns && changes(&mut ui, cancel) && title(&ui) == "Notes on the iPod");
}

#[test]
fn a_note_in_a_window_of_another_scale() {
    let mut ui = ui();
    let long = "Egy hosszú mondat, amely több sorba fér csak ki, mert a jegyzet ablaka nem olyan széles. ".repeat(3);
    let last = |ui: &Ui| ui.dialog.as_ref().unwrap().lines[0].field.stops.last().copied().unwrap();
    ui.dialog = Some(Dialog::of_note(Some(root()), Some(note("Egy", &long)), vec![]));
    paint(&mut ui);
    let was = last(&ui);
    ui.size = (1770.0, 1080.0);
    ui.set_scale(1.5);
    paint(&mut ui);
    assert!(last(&ui) > was * 1.3);
    // A tab is as wide as it is drawn.
    let mut text = crate::text::Text::new();
    let font = ui.font(14.0, Weight::Regular);
    assert_eq!(text.stops(font, "a\tb"), text.stops(font, "a b"));
}

#[test]
fn a_note_and_the_mouse() {
    let mut ui = ui();
    ui.dialog = Some(Dialog::of_note(Some(root()), Some(note("Egy", "egy kettő\nhárom")), vec![]));
    paint(&mut ui);
    let pad = ui.dialog_pad().unwrap();
    let mut acts = vec![];
    // Over both lines, and out again behind the last letter.
    ui.mouse_down((pad.x + 1.0, pad.y + 10.0), false, &mut acts);
    ui.mouse_moved((pad.right() - 5.0, pad.y + 32.0), &mut acts);
    ui.mouse_up((pad.right() - 5.0, pad.y + 32.0), &mut acts);
    ui.key(Key::Cut, &mut acts);
    assert!(matches!(&acts[..], [Act::Clip(text)] if text == "egy kettő\r\nhárom"));
    let text = |ui: &Ui| ui.dialog.as_ref().unwrap().pad.as_ref().unwrap().field.text();
    assert_eq!(text(&ui), "");
    ui.typed(&"sor\n".repeat(90));
    paint(&mut ui);
    // The end is seen; the wheel goes back to the beginning, and a click there is in the first line.
    ui.wheel(99.0, &mut acts);
    ui.mouse_down((pad.x + 1.0, pad.y + 10.0), false, &mut acts);
    ui.mouse_up((pad.x + 1.0, pad.y + 10.0), &mut acts);
    ui.typed("X");
    assert!(text(&ui).starts_with("Xsor\nsor"));
    // A word that was clicked twice stays selected, though the mouse isn't quite still.
    ui.dialog = Some(Dialog::of_note(Some(root()), Some(note("Egy", "kettő három")), vec![]));
    paint(&mut ui);
    let p = (pad.x + 25.0, pad.y + 15.0);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    ui.mouse_down(p, true, &mut acts);
    ui.mouse_moved((p.0 + 1.0, p.1), &mut acts);
    ui.mouse_up((p.0 + 1.0, p.1), &mut acts);
    assert_eq!(ui.dialog.as_ref().unwrap().pad.as_ref().unwrap().field.selected(), "kettő");
}

#[test]
fn everything_has_its_place_in_any_window() {
    for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1936.0, 1048.0, 1.0), (1290.0, 720.0, 1.5), (1720.0, 960.0, 2.0)] {
        let mut ui = ui();
        ui.set_scale(scale);
        ui.size = (w, h);
        ui.refill(true);
        let place = Some(root());
        // The page itself: no card lies over another, and what belongs to one is in it.
        let (spots, _) = ui.laid_out(ui.places().list);
        let cards: Vec<Rect> = spots.iter().filter(|s| matches!(s.0, Spot::Card(_))).map(|s| s.1).collect();
        let apart = |a: &Rect, b: &Rect| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
        assert!(cards.len() == 3 && (0..3).all(|i| (0..i).all(|k| apart(&cards[i], &cards[k]))), "{w} {cards:?}");
        let inside = |out: &Rect, r: &Rect| r.x >= out.x && r.right() <= out.right() + 0.5 && r.y >= out.y && r.bottom() <= out.bottom() + 0.5;
        assert!(spots.iter().all(|(s, r)| match s { Spot::Fact(_) => inside(&cards[1], r), Spot::Row(_) | Spot::Do(_) => inside(&cards[2], r), _ => r.w > 200.0 * scale }), "{w}");
        paint(&mut ui);
        let whole = Rect::new(0.0, 0.0, w, h);
        let tracks: Vec<_> = (0..99).flat_map(|i| [format!("Név {i}"), format!("név {i}")]).map(|a| mixtape_core::read::Track { artist: Some(a), ..Default::default() }).collect();
        let notes: Vec<_> = (0..30).map(|i| note(&format!("N{i}"), "x")).collect();
        let mut dialogs = vec![Dialog::of_found(place.clone(), found(), &device("X:/")), Dialog::of_tidy(place.clone(), tidy::plan(&tracks), tracks), Dialog::of_notes(place.clone(), notes)];
        ui.ask_back();
        dialogs.extend(ui.dialog.take());
        for d in dialogs {
            ui.dialog = Some(d);
            for _ in 0..2 {
                let at = at(&ui);
                let (list, rows) = (at.choices.as_ref().unwrap().list, &at.choices.as_ref().unwrap().rows);
                assert!(inside(&whole, &at.all) && inside(&at.all, &list) && rows.iter().all(|r| inside(&list, &r.1)) && rows.windows(2).all(|p| p[0].1.bottom() <= p[1].1.y), "{w} {h} {scale} {}", title(&ui));
                assert!([at.cancel, at.go, at.other.unwrap_or_default()].iter().filter(|r| r.w > 0.0).all(|r| r.y >= list.bottom() && inside(&at.all, r)) && at.other.is_none_or(|o| o.right() < at.go.x) && (at.go.w == 0.0 || at.cancel.right() <= at.go.x));
                assert!(rows.iter().all(|(i, r)| ui.more_button(all(&ui), *i, *r).is_none_or(|b| all(&ui).open.is_some() || inside(r, &b))));
                paint(&mut ui);
                press(&mut ui, &[Key::Down, Key::End, Key::Up, Key::Right]);
            }
        }
        ui.dialog = Some(Dialog::of_note(place, None, vec![]));
        let pad = ui.dialog_pad().unwrap();
        assert!(inside(&whole, &pad) && pad.h >= 80.0 * scale);
        paint(&mut ui);
    }
}

#[test]
fn an_ipod_is_asked_what_it_is() {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let mut ipod = device("X:/");
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    ui.show_ipod(0);
    ui.open_page(View::Device);
    assert!((0..12).filter_map(|i| ui.does(i)).all(|d| d != Does::Ask));
    // One that isn't known well enough: the button is at the line that says why it isn't written to.
    (ipod.refuses, ipod.facts.may_know) = (Some("It isn't known".into()), true);
    ui.set_ipods(vec![Arc::new(ipod)]);
    assert_eq!(ui.does(0), Some(Does::Ask));
    let is_waiting = |ui: &Ui| matches!(&ui.dialog, Some(d) if matches!(d.what, What::Looking(Care::Ask, ..)));
    for told in [Ok(Seen::Known), Err("no".into())] {
        assert!(does(&mut ui, Does::Ask).is_empty() && matches!(&ui.dialog, Some(d) if matches!(d.what, What::Ask)));
        // Though nothing may be written to it.
        assert!(matches!(&press(&mut ui, &[Key::Enter])[..], [Act::Care(r, Care::Ask)] if *r == root()) && is_waiting(&ui));
        ui.told(&root(), &Care::Ask, told);
        assert!(ui.dialog.is_none());
    }
    does(&mut ui, Does::Ask);
    assert!(press(&mut ui, &[Key::Escape]).is_empty() && ui.dialog.is_none());
}
