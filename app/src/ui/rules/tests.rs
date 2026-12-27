use super::*;
use crate::ipod::tests::sample;
use crate::smart::How;

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let mut ipod = sample(Path::new("X:/"), 5);
    ipod.songs.truncate(5);
    for (i, t) in ipod.songs.iter_mut().enumerate() {
        let mut new = Track::clone(t);
        (new.plays, new.stars, new.more) = (i as u32, i as u8, Some(Box::default()));
        *t = Arc::new(new);
    }
    ipod.playlists = vec![List { pid: 7, name: "Kedvencek".into(), songs: ipod.songs[3..].to_vec(), ..List::default() }, List { pid: 8, name: "Sima".into(), songs: ipod.songs[..2].to_vec(), ..List::default() }];
    ui.set_ipods(vec![Arc::new(ipod)]);
    ui.smarts = vec![Smart { pid: 7, name: "Régi név".into(), match_all: true, rules: vec![Rule { field: Field::Rating, is: How::AtLeast, value: "3".into() }], limit: 0, sort: Sort::HighestRated }];
    ui.show_ipod(0);
    ui.open_tab(3);
    ui
}

fn click(ui: &mut Ui, r: Rect) -> Vec<Act> {
    let (mut acts, p) = (vec![], (r.x + r.w / 2.0, r.y + r.h / 2.0));
    assert!(r.w > 0.0);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn spots(ui: &Ui) -> Spots {
    ui.rule_spots(ui.dialog.as_ref().expect("a dialog").rules.as_ref().expect("rules"))
}

fn more(ui: &Ui) -> RuleSpots {
    spots(ui).rules.unwrap()
}

/// The item of the open menu that says this.
fn choose(ui: &mut Ui, text: &str) -> Vec<Act> {
    let at = ui.menu_texts().iter().position(|t| t == text).unwrap_or_else(|| panic!("{text} in {:?}", ui.menu_texts()));
    let r = ui.menu_places(ui.menu.as_ref().unwrap()).1[at];
    click(ui, r)
}

fn now(ui: &Ui) -> Smart {
    let d = ui.dialog.as_ref().unwrap();
    d.rules.as_ref().unwrap().now(&d.lines)
}

fn paint(ui: &mut Ui) {
    let (w, h) = (ui.size.0 as u32, ui.size.1 as u32);
    let mut text = crate::text::Text::new();
    ui.paint(&mut Canvas::new(&mut vec![0; (w * h * 4) as usize], w, h, &mut text).unwrap());
}

#[test]
fn a_usual_one_is_there_in_either_language() {
    for (there, usual, is) in [("Recently added", "Nemrég hozzáadva", true), ("Nemrég hozzáadva", "Recently added", true), ("Nemrég", "Recently added", false), ("x", "x", true)] {
        assert_eq!(is_same(there, usual), is, "{there} {usual}");
    }
}

#[test]
fn a_new_one_is_made() {
    let mut ui = ui();
    let button = ui.places().new_list.unwrap();
    click(&mut ui, button);
    assert_eq!(ui.menu_texts(), ["New playlist…", "New smart playlist…", "Recently added", "Recently played", "Top rated", "Most played", "Never played"]);
    // One of the usual ones is made at once.
    let acts = choose(&mut ui, "Most played");
    let [Act::Change(Some(_), Change::Smart(smart))] = &acts[..] else { panic!("{}", acts.len()) };
    assert_eq!((smart.name.as_str(), smart.limit, smart.sort, ui.dialog.is_none()), ("Most played", 25, Sort::MostPlayed, true));

    click(&mut ui, button);
    choose(&mut ui, "New smart playlist…");
    paint(&mut ui);
    let count = |ui: &mut Ui| ui.dialog.as_mut().unwrap().count_songs();
    assert_eq!((count(&mut ui), now(&ui).rules.len()), (5, 1));
    // Without a name there is nothing to make.
    let go = |ui: &Ui| spots(ui).go;
    let r = go(&ui);
    assert!(click(&mut ui, r).is_empty() && ui.dialog.is_some());
    ui.typed("Sokat hallott");
    // What the rule is about, how it compares, and with what.
    let r = more(&ui).rows[0][0];
    click(&mut ui, r);
    assert_eq!(ui.menu_texts().len(), 13);
    choose(&mut ui, "Plays");
    assert_eq!(now(&ui).rules[0], Rule { field: Field::PlayCount, is: How::AtLeast, value: "1".into() });
    assert_eq!(count(&mut ui), 4);
    // The caret is in the value, all of it selected.
    ui.typed("3");
    let r = more(&ui).rows[0][1];
    click(&mut ui, r);
    choose(&mut ui, "more than");
    assert_eq!((now(&ui).rules[0].clone(), count(&mut ui)), (Rule { field: Field::PlayCount, is: How::More, value: "3".into() }, 1));
    // One more, with any of them; letters are no number.
    let r = more(&ui).add;
    click(&mut ui, r);
    let r = more(&ui).rows[1][0];
    click(&mut ui, r);
    choose(&mut ui, "Stars");
    ui.typed("x1");
    assert_eq!((now(&ui).rules[1].value.as_str(), count(&mut ui)), ("1", 1));
    let r = more(&ui).all_or_any;
    click(&mut ui, r);
    choose(&mut ui, "any of these rules");
    assert_eq!(count(&mut ui), 4);
    // A number that is missing: it can't be saved.
    let mut acts = vec![];
    ui.key(Key::Backspace, &mut acts);
    let r = go(&ui);
    assert!(click(&mut ui, r).is_empty() && ui.dialog.is_some());
    ui.typed("2");
    // The order, and how many.
    let r = more(&ui).sort;
    click(&mut ui, r);
    choose(&mut ui, "Least played first");
    ui.key(Key::Tab, &mut acts);
    ui.typed("50");
    paint(&mut ui);
    let r = go(&ui);
    let acts = click(&mut ui, r);
    let [Act::Change(Some(root), Change::Smart(smart))] = &acts[..] else { panic!("{}", acts.len()) };
    let rules = vec![Rule { field: Field::PlayCount, is: How::More, value: "3".into() }, Rule { field: Field::Rating, is: How::AtLeast, value: "2".into() }];
    assert_eq!((root.as_path(), smart), (Path::new("X:/"), &Smart { pid: smart.pid, name: "Sokat hallott".into(), match_all: false, rules, limit: 50, sort: Sort::LeastPlayed }));
    assert!(smart.pid != 0 && ui.dialog.is_none());
}

#[test]
fn one_that_is_there() {
    let mut ui = ui();
    paint(&mut ui);
    let l = ui.places();
    let row = |i: usize| (l.list.x + 60.0, l.list.y + (i as f32 + 0.5) * ui.row_height());
    let (smart, plain) = (row(0), row(1));
    ui.mouse_right(plain);
    assert!(!ui.menu_texts().iter().any(|t| t.contains("rules") || t == "Refresh now"));
    ui.mouse_right(smart);
    assert!(["Edit rules…", "Refresh now", "Rename…", "Delete…"].iter().all(|t| ui.menu_texts().iter().any(|m| m == t)));
    let acts = choose(&mut ui, "Refresh now");
    assert!(matches!(&acts[..], [Act::Change(_, Change::Refresh(s))] if s.pid == 7));

    // Nothing is offered that the rules would undo: only the plain one takes songs, and in the smart one they stay.
    let songs = ui.ipod().unwrap().songs[..1].to_vec();
    ui.menu_of_lists((400.0, 300.0), false, songs);
    assert_eq!(ui.menu_texts(), ["New playlist…", "Sima"]);
    ui.menu = None;
    let mut acts = vec![];
    ui.mouse_down(smart, true, &mut acts);
    ui.mouse_up(smart, &mut acts);
    assert!(ui.view == View::Playlist("7".into()) && ui.out().is_none() && ui.orderable().is_none());
    ui.selected = Some(0);
    ui.key(Key::Delete, &mut acts);
    assert!(acts.is_empty() && ui.dialog.is_none());

    // Its rules, by the button at the top: under the name that the iPod has for it now.
    paint(&mut ui);
    let r = ui.places().rules.unwrap();
    click(&mut ui, r);
    assert_eq!((now(&ui).name.as_str(), now(&ui).rules.len(), ui.dialog.as_ref().unwrap().title.as_str()), ("Kedvencek", 1, "Rules of a smart playlist"));
    // Many rules: those that don't fit are reached with the wheel and the keys, and the caret is always seen.
    for i in 0..19 {
        let r = more(&ui).add;
        click(&mut ui, r);
        assert_eq!((ui.dialog.as_ref().unwrap().focus, now(&ui).rules.len()), (i + 2, i + 2));
        assert!(more(&ui).rows[i + 1][0].w > 0.0);
    }
    let r = more(&ui).add;
    click(&mut ui, r);
    assert_eq!(now(&ui).rules.len(), 20);
    let seen = |ui: &Ui| more(ui).rows.iter().filter(|r| r[0].w > 0.0).count();
    let fit = seen(&ui);
    let all = spots(&ui).all;
    assert!((8..20).contains(&fit) && all.y > 0.0 && all.bottom() < 720.0);
    (0..30).for_each(|_| ui.wheel(1.0, &mut acts));
    assert!(more(&ui).rows[0][0].w > 0.0 && seen(&ui) == fit);
    ui.key(Key::Tab, &mut acts);
    ui.key(Key::Tab, &mut acts);
    assert_eq!((ui.dialog.as_ref().unwrap().focus, seen(&ui)), (0, fit));
    ui.key(Key::Tab, &mut acts);
    ui.key(Key::Tab, &mut acts);
    assert!(more(&ui).rows[1][0].w > 0.0);
    paint(&mut ui);
    // Away with them, the last one too.
    for n in (0..20).rev() {
        let r = more(&ui).rows.iter().rev().find(|r| r[2].w > 0.0).unwrap()[2];
        click(&mut ui, r);
        let focus = ui.dialog.as_ref().unwrap().focus;
        assert!(now(&ui).rules.len() == n && focus < n + 2);
        paint(&mut ui);
    }
    ui.size = (860.0, 480.0);
    paint(&mut ui);
    assert!(spots(&ui).all.y >= 0.0);
    // Closed without a change: nothing is written.
    ui.key(Key::Escape, &mut acts);
    ui.ask_rules(Some(7));
    ui.key(Key::Enter, &mut acts);
    assert!(ui.dialog.is_none() && !matches!(acts.last(), Some(Act::Change(_, Change::Smart(s))) if s.name == "Régi név"));
}

#[test]
fn an_ipod_that_is_only_read() {
    let mut ui = ui();
    let mut ipod = Ipod::clone(&ui.ipods[0].0);
    ipod.refuses = Some("Not this one".into());
    ui.set_ipods(vec![Arc::new(ipod)]);
    ui.ask_rules(Some(7));
    assert!(ui.dialog.is_none() && ui.message.is_some());
    ui.ask_rules(None);
    let mut acts = vec![];
    ui.usual_list(0, &mut acts);
    ui.refresh_list(7, &mut acts);
    assert!(ui.dialog.is_none() && acts.is_empty());
    // A list of this computer has no rules, whatever its number.
    assert!(ui.smart(&None, 7).is_none() && ui.smart(&Some("X:/".into()), 7).is_some());
}
