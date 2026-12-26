use super::*;
use crate::lyrics::{Answer, parse};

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
    let albums = ui.places().nav[1];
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
    let songs = middle(ui.places().nav[0]);
    click(&mut ui, songs);
    ui.step(ui.motion.clock + MS);
    assert!(ui.leaving.is_none() && ui.motion.all.is_empty() && ui.warm(Hit::Nav(0)) == 1.0);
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
    assert!(matches!(click(&mut ui, button)[..], [Act::Words]) && ui.has_stage());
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
