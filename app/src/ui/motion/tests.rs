use super::*;
use crate::ipod::Ipod;
use crate::lyrics::{Answer, parse};
use crate::care::Seen as Told;
use crate::notes::Note;

const MS: Duration = Duration::from_millis(1);

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.set_tracks((0..60).map(|i| Arc::new(Track::named(&format!("s{i:02}"), "Mono", ["Static", "Late"][i % 2]))).collect());
    ui.set_motion(true);
    let now = ui.motion.clock;
    ui.step(now);
    ui
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// Time passes, a little at a time. How much of the window had to be painted, and whether there is more to come.
fn wait(ui: &mut Ui, ms: u32) -> (Dirty, Option<Duration>) {
    let mut most = (Dirty::No, None);
    for _ in 0..ms.div_ceil(8) {
        let (dirty, again) = ui.step(ui.motion.clock + MS * 8);
        most = (if dirty > most.0 { dirty } else { most.0 }, again);
    }
    most
}

fn click(ui: &mut Ui, p: (f32, f32)) -> Vec<Act> {
    let mut acts = vec![];
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn paint(ui: &mut Ui) {
    let (mut pixels, mut text) = (vec![0u8; 1180 * 720 * 4], crate::text::Text::new());
    ui.paint(&mut Canvas::new(&mut pixels, 1180, 720, &mut text).unwrap());
}

#[test]
fn light_goes_only_over_buttons() {
    let mut ui = ui();
    ui.look = Look::of(Style::Cyber, "", "");
    paint(&mut ui);
    let l = ui.places();
    for (r, long) in [(l.nav[2], false), (l.play_all, true)] {
        ui.mouse_moved(middle(r), &mut vec![]);
        wait(&mut ui, 1);
        wait(&mut ui, 200);
        assert_eq!(ui.step(ui.motion.clock + MS).0 == Dirty::All, long, "{:?}", ui.hover);
    }
}

#[test]
fn a_button_lights_up_and_says_what_it_is_for() {
    let mut ui = ui();
    let gear = middle(ui.strip().tool(Hit::Settings));
    ui.mouse_moved(gear, &mut vec![]);
    assert_eq!(ui.warm(Hit::Settings), 1.0); // that is where it rests
    let (dirty, again) = ui.step(ui.motion.clock + MS);
    assert!(dirty == Dirty::Strip && again == Some(FRAME) && ui.warm(Hit::Settings) == 0.0);
    wait(&mut ui, 40);
    assert!((0.1..0.999).contains(&ui.warm(Hit::Settings)));
    let (_, again) = wait(&mut ui, 160);
    assert!(ui.warm(Hit::Settings) == 1.0 && again.is_some_and(|a| a > MS * 200) && !ui.is_covered());
    let (dirty, _) = wait(&mut ui, 500);
    assert!(dirty == Dirty::All && ui.is_tipped() && ui.is_covered());
    assert_eq!(wait(&mut ui, 200).1, None); // and nothing moves any more
    // A click takes it away until the mouse comes back.
    ui.mouse_down(gear, false, &mut vec![]);
    ui.mouse_up(gear, &mut vec![]);
    wait(&mut ui, 1000);
    assert!(!ui.is_tipped());
    ui.mouse_moved((600.0, 400.0), &mut vec![]);
    wait(&mut ui, 200);
    assert_eq!(ui.warm(Hit::Settings), 0.0);
    assert!(!ui.is_tipped());
}

#[test]
fn pages_come_and_go() {
    let mut ui = ui();
    let albums = ui.places().nav[2];
    click(&mut ui, middle(albums));
    ui.step(ui.motion.clock + MS);
    assert!(ui.leaving.as_ref().is_some_and(|p| matches!(p.rows, Rows::Songs(ref s) if s.len() == 60)));
    paint(&mut ui);
    // What was there is a picture now, and what is there is the new page.
    assert!(ui.leaving.as_ref().is_some_and(|p| p.picture.is_some()) && ui.rows.len() == 2 && ui.view == View::Albums);
    assert!(ui.motion.at(Thing::Rail, 0.0) < albums.y);
    wait(&mut ui, 400);
    assert!(ui.leaving.is_none() && ui.motion.all.is_empty());
    // The same page again doesn't move.
    click(&mut ui, middle(albums));
    ui.step(ui.motion.clock + MS);
    assert!(ui.leaving.is_none());
    // If Windows is told that nothing should move, all is there at once.
    ui.set_motion(false);
    let songs = middle(ui.places().nav[1]);
    click(&mut ui, songs);
    ui.step(ui.motion.clock + MS);
    assert!(ui.leaving.is_none() && ui.motion.all.is_empty() && ui.warm(Hit::Nav(1)) == 1.0);
}

#[test]
fn a_message_goes_by_itself() {
    let mut ui = ui();
    ui.say("Hello".into());
    let since = ui.message.as_ref().unwrap().1;
    wait(&mut ui, 60);
    assert!((0.05..0.999).contains(&ui.message_shows(since)));
    wait(&mut ui, 5000);
    assert_eq!(ui.message_shows(since), 1.0);
    wait(&mut ui, 1040);
    assert!(ui.message_shows(since) < 1.0);
    wait(&mut ui, 300);
    assert!(ui.message.is_none());
    assert_eq!(wait(&mut ui, 8), (Dirty::No, None));
}

#[test]
fn the_words_go_with_the_song() {
    let mut ui = ui();
    ui.now.track = Some(ui.here.tracks[0].clone());
    (ui.now.playing, ui.now.seconds) = (true, 100.0);
    let button = middle(ui.strip().tool(Hit::Lyrics));
    assert!(matches!(click(&mut ui, button)[..], [Act::Words(false)]) && ui.has_stage());
    wait(&mut ui, 400);
    let text: String = (0..20).map(|i| format!("[00:{:02}.00]Line {i}\n", i * 3)).collect();
    ui.set_words(Answer::Found(parse(&text, 100.0).unwrap()), 0.5);
    let sung = |ui: &Ui| ui.stage.as_ref().unwrap().sung();
    paint(&mut ui);
    ui.step(ui.motion.clock + MS);
    assert_eq!(sung(&ui), None); // half a second late
    ui.now.at = 0.6;
    let (dirty, _) = ui.step(ui.motion.clock + MS);
    assert!(dirty == Dirty::All && sung(&ui) == Some(0));
    // Then there is nothing to do until the next one.
    let (_, again) = wait(&mut ui, 800);
    assert!(again.is_some_and(|a| a > MS * 2500 && a < MS * 3000), "{again:?}");
    ui.now.at = 31.0;
    wait(&mut ui, 1500);
    assert_eq!(sung(&ui), Some(10));
    // It is in its place now; a click on the one below goes there.
    let line = |ui: &Ui, n: u16| (300..700).find(|y| ui.hit((800.0, *y as f32)) == Hit::Word(n)).map(|y| y as f32);
    let (at, below) = (line(&ui, 10).unwrap(), line(&ui, 11).unwrap());
    let card = ui.places().card;
    assert!((at - card.y - card.h * 0.42).abs() < 60.0 && below > at);
    assert!(matches!(click(&mut ui, (800.0, below + 5.0))[..], [Act::Seek(at)] if at == 33.5));
    // The wheel has it for a while.
    ui.mouse_moved((800.0, 400.0), &mut vec![]);
    ui.wheel(3.0, &mut vec![]);
    wait(&mut ui, 600);
    assert!(line(&ui, 10).is_none_or(|y| y > at + 100.0) && ui.scroll == 0.0);
    wait(&mut ui, 5000);
    assert_eq!(line(&ui, 10), Some(at));
    // Later by a fifth of a second.
    let later = middle(ui.stage_spot(Hit::Shift(2)));
    assert!(matches!(click(&mut ui, later)[..], [Act::WordsShift(s)] if s == 0.7));
    // The keys are the player's; and Escape closes it, softly.
    let mut acts = vec![];
    [Key::Down, Key::Right, Key::Space, Key::Enter, Key::Delete, Key::Escape].into_iter().for_each(|k| ui.key(k, &mut acts));
    assert!(matches!(acts[..], [Act::Volume(_), Act::Seek(36.0), Act::Toggle]) && !ui.has_stage() && ui.stage.is_some());
    wait(&mut ui, 300);
    assert!(ui.stage.is_none());
    // Whoever writes is looking for something in the list.
    click(&mut ui, button);
    assert!(ui.has_stage());
    ui.typed("s1");
    assert!(!ui.has_stage() && ui.rows.len() == 10);
    // Another song: what there was isn't for it.
    click(&mut ui, button);
    ui.set_words(Answer::Nothing, 0.0);
    assert!(ui.no_words());
    paint(&mut ui);
}

#[test]
fn the_queue_changes_while_somebody_looks_at_it() {
    let mut ui = ui();
    let songs = ui.here.tracks.clone();
    (ui.now.track, ui.side) = (Some(songs[0].clone()), true);
    ui.set_queue(songs[1..5].to_vec(), songs[5..35].to_vec(), &songs[40..42]);
    wait(&mut ui, 300);
    ui.scroll_queue(99.0);
    wait(&mut ui, 1000);
    assert!(ui.queue_scroll.0 > 500.0 && ui.queue_scroll.0 == ui.queue_scroll.1);
    // One of those that wait is held while the first one begins; and then while it begins itself.
    ui.drag = Some(crate::ui::queue::Drag { from: 2, start: 0.0, y: 0.0, moves: true });
    ui.set_queue(songs[2..5].to_vec(), songs[5..35].to_vec(), &[]);
    assert_eq!(ui.drag.as_ref().map(|d| d.from), Some(1));
    ui.set_queue(songs[4..5].to_vec(), songs[5..7].to_vec(), &[]);
    assert!(ui.drag.is_none());
    // It isn't empty because it has become short.
    wait(&mut ui, 10);
    assert_eq!(ui.queue_scroll, (0.0, 0.0));
}

#[test]
fn the_queue_at_the_side() {
    let mut ui = ui();
    let list = ui.places().card.w;
    let button = middle(ui.strip().tool(Hit::Queue));
    assert!(matches!(click(&mut ui, button)[..], [Act::Side]) && ui.side);
    assert!(ui.step(ui.motion.clock + MS * 8).0 == Dirty::All && ui.places().card.w > list - 60.0);
    wait(&mut ui, 300);
    let side = ui.places().side.unwrap();
    assert!(ui.places().card.w < list - 300.0 && side.right() < 1180.0);
    let songs = ui.here.tracks.clone();
    ui.now.track = Some(songs[0].clone());
    (ui.waiting, ui.coming, ui.heard) = (songs[1..5].to_vec(), songs[5..35].to_vec(), songs[40..42].to_vec());
    let place = |ui: &Ui, hit: Hit| (side.y as i32..side.bottom() as i32).map(|y| (side.x + 60.0, y as f32 + 12.0)).find(|p| ui.hit(*p) == hit).unwrap();
    // The first dragged behind the third.
    let (from, to) = (place(&ui, Hit::Waits(0)), place(&ui, Hit::Waits(2)));
    let mut acts = vec![];
    ui.mouse_moved(from, &mut acts);
    ui.mouse_down(from, false, &mut acts);
    ui.mouse_moved((to.0, to.1 + 30.0), &mut acts);
    paint(&mut ui);
    ui.mouse_up((to.0, to.1 + 30.0), &mut acts);
    assert!(matches!(acts[..], [Act::QueueMove(0, 2)]), "{acts:?}");
    // A click alone does nothing, a double click plays, and the cross takes it out.
    assert!(click(&mut ui, from).is_empty());
    let double = |ui: &mut Ui, p| {
        let mut acts = vec![];
        ui.mouse_down(p, true, &mut acts);
        ui.mouse_up(p, &mut acts);
        acts
    };
    assert!(matches!(double(&mut ui, from)[..], [Act::QueuePlay(0, true)]));
    let comes = place(&ui, Hit::Comes(1));
    assert!(matches!(double(&mut ui, comes)[..], [Act::QueuePlay(1, false)]));
    assert!(matches!(click(&mut ui, (side.right() - 20.0, from.1))[..], [Act::QueueDrop(0)]));
    // It scrolls by itself, not the list beside it.
    ui.mouse_moved((side.x + 60.0, side.y + 200.0), &mut acts);
    ui.wheel(-100.0, &mut acts);
    wait(&mut ui, 1500);
    assert!(ui.scroll == 0.0 && ui.queue_scroll.0 == ui.most_queue_scroll() && ui.queue_scroll.0 > 100.0);
    place(&ui, Hit::Comes(29));
    // What was heard.
    click(&mut ui, (side.x + 130.0, side.y + 20.0));
    let last = place(&ui, Hit::Heard(0));
    assert!(matches!(&double(&mut ui, last)[..], [Act::Play(s, 0)] if s[0].title == songs[40].title));
    // In a narrow window it opens under its button.
    ui.size.0 = 1000.0;
    assert!(ui.places().side.is_none() || ui.motion.moves(Thing::Side));
    let button = middle(ui.strip().tool(Hit::Queue));
    assert!(click(&mut ui, button).is_empty() && ui.flyout == Some(Flyout::Queue) && ui.side);
    ui.mouse_right((ui.panel(Flyout::Queue).x + 5.0, 200.0));
    assert!(ui.flyout.is_some() && ui.menu.is_none());
}

/// Whatever is clicked, dragged, written and turned, in whatever order: it goes on, and what is asked for makes sense.
fn whatever(style: Style, seed: u64) {
    // For a longer run: set MIXTAPE_STEPS.
    let steps = std::env::var("MIXTAPE_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(6000);
    let mut random = 0x9E37_79B9_7F4A_7C15_u64 ^ seed;
    let mut any = move |n: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 20) as usize % n.max(1)
    };
    let mut ui = ui();
    ui.set_look(style, "Midnight", "Blue");
    // Some of them were heard and have stars, so that the pages have something to say.
    let mut songs = ui.here.tracks.clone();
    for (i, t) in songs.iter_mut().enumerate().filter(|(i, _)| i % 3 > 0) {
        let t = Arc::make_mut(t);
        (t.plays, t.last, t.stars, t.added, t.album) = (i as u32, 1_700_000_000 + i as i64, i as u8 % 6, i as i64, format!("Album {}", i / 3));
    }
    ui.set_tracks(songs.clone());
    ui.folders = vec!["Z:/Zene".into()];
    ui.cards = true;
    let ipod = |name: &str, n: usize| {
        let mut ipod = Ipod::default();
        (ipod.root, ipod.name, ipod.songs) = (format!("{name}:/").into(), name.into(), songs[..n].to_vec());
        (ipod.facts.writable, ipod.facts.kept, ipod.space) = (true, [Some(5), Some(3)], Some((1 << 30, 3 << 30)));
        Arc::new(ipod)
    };
    ui.set_ipods(vec![ipod("Y", 30), ipod("X", 0)]);
    let list = |pid: u64, songs: &[Arc<Track>]| crate::ipod::List { pid, name: format!("List {pid}"), songs: songs.to_vec(), ..Default::default() };
    ui.set_lists(vec![list(1, &songs[..40]), list(2, &[songs[3].clone(), songs[3].clone()]), list(3, &[])]);
    let words = parse(&(0..30).map(|i| format!("[00:{:02}.00]Some words that are sung, and rather many of them {i}\n", i * 2)).collect::<String>(), 100.0).unwrap();
    let big = [(860.0, 480.0), (1180.0, 720.0), (1400.0, 900.0), (1000.0, 520.0)];
    let mut now = ui.motion.clock;
    let mut held = false;
    let (mut minis, mut stages, mut sheets, mut bars, mut carries, mut flows) = (0, 0, 0, 0, 0, 0);
    let mut last = vec![];
    let mut cares: Vec<(PathBuf, Care)> = vec![];
    let mut cared = 0;
    for step in 0..steps {
        let mut acts = vec![];
        let p = (any(ui.size.0 as usize + 20) as f32 - 10.0, if any(3) == 0 { 39.0 } else { any(ui.size.1 as usize + 20) as f32 - 10.0 });
        // Rather often on a button of the strip.
        let p = if any(4) == 0 {
            let t = ui.strip();
            let all: Vec<_> = t.tools.iter().chain(t.window.iter().filter(|w| w.0 == Hit::Mini)).chain(&t.buttons).collect();
            middle(all[any(26) % all.len()].1)
        } else {
            p
        };
        // The menus of the old look.
        let p = if style == Style::Classic && !ui.mini && any(12) == 0 { middle(ui.tops[any(5)]) } else { p };
        // And on those of an iPod's page, and in what is asked.
        let p = match &ui.dialog {
            Some(_) if any(2) == 0 => (ui.size.0 / 2.0 + any(600) as f32 - 300.0, ui.size.1 / 2.0 + any(400) as f32 - 200.0),
            None if ui.view == View::Device && !ui.mini && any(2) == 0 => {
                let spots = ui.laid_out(ui.places().list).0;
                spots.iter().find(|s| s.0 == pages::Spot::Do(any(6))).map_or(p, |s| middle(s.1))
            }
            _ => p,
        };
        let what = any(20);
        last.push((what, p));
        (ui.shift, ui.control) = (any(5) == 0, any(5) == 0);
        match what {
            0..=6 if !held => {
                ui.mouse_moved(p, &mut acts);
                ui.mouse_down(p, any(4) == 0, &mut acts);
                held = any(3) == 0;
                if !held {
                    ui.mouse_up(p, &mut acts);
                }
            }
            7 | 8 if held => {
                ui.mouse_up(p, &mut acts);
                held = false;
            }
            0..=3 | 9 | 10 => drop(ui.mouse_moved(p, &mut acts)),
            11 => ui.wheel([-9.0, -1.0, 1.0, 4.0][any(4)], &mut acts),
            12 | 13 => {
                let keys = [Key::Escape, Key::Escape, Key::Enter, Key::Up, Key::Down, Key::Tab, Key::Space, Key::Left, Key::Right, Key::PageDown, Key::End, Key::Home, Key::Backspace, Key::Delete, Key::Edit, Key::Menu, Key::Find, Key::All];
                ui.key(keys[any(keys.len())], &mut acts);
            }
            14 => ui.mouse_right(p),
            15 if any(3) == 0 => ui.typed(["s", "1", "ő", "qq"][any(4)]),
            16 => {
                ui.now.track = (any(9) > 0).then_some(songs[any(60)].clone());
                (ui.now.playing, ui.now.seconds, ui.now.at) = (any(3) > 0, 100.0, any(100) as f64);
                (ui.waiting, ui.coming, ui.heard) = (songs[..any(5)].to_vec(), songs[5..5 + any(30)].to_vec(), songs[40..40 + any(9)].to_vec());
            }
            // What was looked for is told sooner or later.
            17 | 19 if !cares.is_empty() => {
                let (root, care) = cares.remove(0);
                let note = |i: usize| Note { file: format!("{i}.txt"), name: format!("Note {i}"), text: "a few words\nand more\n".repeat(i), size: 9 };
                let told = match care {
                    _ if any(5) == 0 => Err("it didn't work".into()),
                    Care::Check => Ok(Told::Found(choices::tests::found())),
                    Care::Tidy => {
                        let tracks: Vec<_> = ["a", "A", "A", "b  c"].iter().map(|a| mixtape_core::read::Track { artist: Some(a.to_string()), ..Default::default() }).collect();
                        Ok(Told::Tidy(crate::tidy::plan(&tracks), tracks))
                    }
                    _ => Ok(Told::Notes((0..any(40)).map(note).collect())),
                };
                ui.told(&root, &care, told);
                cared += 1;
            }
            17 if any(4) == 0 => ui.set_words([Answer::Found(words.clone()), Answer::Nothing, Answer::NotAsked, Answer::Unheard][any(4)].clone(), 0.3),
            18 if any(6) == 0 && !ui.ipods.is_empty() && !ui.mini && !ui.is_asking() => {
                ui.show_ipod(0);
                ui.open_page(View::Device);
            }
            18 if any(4) == 0 => match any(5) {
                4 => ui.set_lists(vec![list(1, &songs[..any(50)]), list(2, &songs[any(50)..])]),
                0 => ui.set_ipods([vec![], vec![ipod("Y", 30)], vec![ipod("Y", 12), ipod("X", 3)]][any(3)].clone()),
                1 => ui.set_tracks(songs[..any(61)].to_vec()),
                2 => ui.copying = (any(2) == 0).then_some(Progress { to: None, root: "Y:/".into(), done: 1, of: 3, title: "s".into(), ..Progress::default() }),
                _ if !ui.mini => {
                    ui.size = big[any(4)];
                    ui.settle();
                }
                _ => {}
            },
            _ => {
                now += MS * [8, 8, 40, 300, 7000][any(5)];
                ui.step(now);
            }
        }
        for act in acts {
            match act {
                Act::Mini => {
                    held = false;
                    minis += 1;
                    let to = !ui.mini;
                    ui.set_mini(to);
                    ui.size = if to { ([640.0, 680.0, 980.0][any(3)], STRIP) } else { big[any(4)] };
                }
                Act::Change(None, Change::Order(_, songs, _) | Change::Remove(_, songs)) => assert!(!songs.is_empty()),
                Act::Play(songs, i) => assert!(i < songs.len(), "{last:?}"),
                Act::Volume(v) => ui.now.volume = Some(v).filter(|v| (0.0..=1.0).contains(v)).unwrap(),
                Act::Seek(at) => assert!((-0.001..=105.1).contains(&at), "{at}"),
                Act::Care(root, care) => cares.push((root, care)),
                Act::Change(_, Change::Cure(cure)) => assert!(cure.missing.len() + cure.copies.len() + cure.strays.len() > 0),
                Act::Change(_, Change::Tidy(fixes)) => assert!(!fixes.is_empty()),
                Act::Copy(root, _) | Act::Fetch(root, ..) | Act::Eject(root) => assert!(ui.ipods.iter().any(|i| i.0.root == root)),
                _ => {}
            }
        }
        if ui.mini {
            ui.size.1 = ui.mini_height();
        }
        flows += ui.has_flow() as usize;
        (stages, sheets) = (stages + ui.has_stage() as usize, sheets + ui.prefs.is_some() as usize);
        assert!(ui.selected.is_none_or(|i| i < ui.rows.len()) && ui.scroll >= 0.0 && ui.scroll <= ui.most_scroll().max(ui.scroll.min(1e6)));
        let (rows, at) = (&ui.several, ui.selected);
        assert!(rows.len() != 1 && rows.iter().all(|i| *i < ui.rows.len()) && (rows.is_empty() || at.is_some_and(|i| rows.contains(&i))), "{at:?} {rows:?} {:?}", &last[last.len().saturating_sub(6)..]);
        (bars, carries) = (bars + ui.has_bar() as usize, carries + ui.is_carrying() as usize);
        assert!(!(ui.mini && (ui.is_asking() || ui.menu.is_some())), "{:?}", &last[last.len().saturating_sub(6)..]);
        if step % 16 == 0 {
            let (w, h) = (ui.size.0 as u32, ui.size.1 as u32);
            let (mut pixels, mut text) = (vec![0u8; (w * h * 4) as usize], crate::text::Text::new());
            ui.paint(&mut Canvas::new(&mut pixels, w, h, &mut text).unwrap());
            if any(2) == 0 {
                ui.paint_art(&mut Canvas::new(&mut pixels, w, h, &mut text).unwrap());
            }
        }
    }
    assert!(cared > steps / 4000, "{cared}");
    assert!(minis > steps / 400 && stages > steps / 100 && sheets > steps / 100 && bars > steps / 200 && carries > steps / 900 && flows > steps / 100, "{minis} {stages} {sheets} {bars} {carries} {flows}");
}

#[test]
fn whatever_is_done() {
    whatever(Style::Modern, 0);
}

#[test]
fn whatever_is_done_in_the_old_look() {
    whatever(Style::Classic, 1 << 40);
}

#[test]
fn whatever_is_done_in_cyber() {
    whatever(Style::Cyber, 1 << 50);
}
