use super::*;

fn ui(wide: f32, scale: f32) -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    let songs: Vec<_> = (0..60).map(|i| Arc::new(Track::named(&format!("s{i:02}"), "Mono", "Static"))).collect();
    ui.set_tracks(songs.clone());
    (ui.now.track, ui.now.seconds, ui.now.volume) = (Some(songs[0].clone()), 100.0, 0.5);
    ui.coming = songs[1..20].to_vec();
    ui.set_mini(true);
    ui.size = (wide * scale, STRIP * scale);
    ui.set_scale(scale);
    ui
}

fn click(ui: &mut Ui, r: Rect) -> Vec<Act> {
    let mut acts = vec![];
    let p = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    ui.size.1 = ui.mini_height(); // as the window does
    acts
}

#[test]
fn everything_has_its_place() {
    for (wide, scale) in [(WIDTHS.0, 1.0), (WIDE, 1.25), (780.0, 1.5), (WIDTHS.1, 1.0)] {
        let ui = ui(wide, scale);
        let t = ui.strip();
        let mut all: Vec<Rect> = t.buttons.iter().map(|b| b.1).chain([t.deck]).chain(t.tools.iter().map(|b| b.1)).chain(t.volume).chain(t.window.iter().map(|b| b.1)).collect();
        all.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert!(all.windows(2).all(|p| p[0].right() <= p[1].x) && all[0].x > 0.0 && all[all.len() - 1].right() <= ui.size.0, "{wide}");
        assert!(t.deck.w > 220.0 * scale && t.volume.is_some() == (wide >= 780.0), "{wide}: {}", t.deck.w);
    }
}

#[test]
fn what_opens_makes_it_higher() {
    let mut ui = ui(WIDE, 1.0);
    assert_eq!(ui.mini_height(), STRIP);
    for (hit, flyout) in [(Hit::Queue, Flyout::Queue), (Hit::Wand, Flyout::Wand), (Hit::Sound, Flyout::Sound)] {
        let r = ui.strip().tool(hit);
        assert!(click(&mut ui, r).is_empty() && ui.flyout == Some(flyout));
        let panel = ui.panel(flyout);
        assert!(panel.x > 0.0 && panel.right() < ui.size.0 && panel.y >= STRIP && panel.bottom() < ui.size.1);
        let (w, h) = ui.size;
        let (mut pixels, mut text) = (vec![0u8; (w * h * 4.0) as usize], crate::text::Text::new());
        ui.paint(&mut Canvas::new(&mut pixels, w as u32, h as u32, &mut text).unwrap());
    }
    let on = ui.equalizer().eq;
    assert!(matches!(click(&mut ui, on)[..], [Act::Sound]) && ui.sound.eq);
    // A click beside it closes it.
    assert!(click(&mut ui, Rect::new(20.0, 200.0, 2.0, 2.0)).is_empty() && ui.flyout.is_none() && ui.size.1 == STRIP);
}

#[test]
fn a_message_takes_the_place_of_the_title() {
    let mut ui = ui(WIDTHS.0, 1.0);
    let (w, h) = ui.size;
    let mut text = crate::text::Text::new();
    let mut look = |ui: &mut Ui| {
        let mut pixels = vec![0u8; (w * h * 4.0) as usize];
        ui.paint_strip(&mut Canvas::new(&mut pixels, w as u32, h as u32, &mut text).unwrap());
        pixels
    };
    let before = look(&mut ui);
    for message in ["Short", "The iPod was disconnected: 12 of 200 songs were copied, and the playlists “Haza” and “Party” aren't there yet"] {
        ui.say(message.into());
        let mut now = ui.motion.clock;
        let mut wait = |ui: &mut Ui, ms: u64| (0..ms / 10).for_each(|_| { now += Duration::from_millis(10); ui.step(now); });
        wait(&mut ui, 600);
        assert!(look(&mut ui) != before);
        wait(&mut ui, 7000);
        assert!(ui.message.is_none() && look(&mut ui) == before);
    }
}

#[test]
fn the_ways_back_and_the_keys() {
    let mut ui = ui(WIDE, 1.0);
    let t = ui.strip();
    assert!(matches!(click(&mut ui, t.art)[..], [Act::Mini]));
    assert!(matches!(click(&mut ui, t.window[0].1)[..], [Act::Mini]));
    let mut acts = vec![];
    ui.mouse_down((3.0, 3.0), true, &mut acts);
    assert!(matches!(acts[..], [Act::Mini]));
    // Dragged by where there is nothing.
    assert!(matches!(click(&mut ui, Rect::new(8.0, 3.0, 2.0, 2.0))[..], [Act::DragWindow]));
    let mut acts = vec![];
    ui.wheel(1.0, &mut acts);
    [Key::Left, Key::Right, Key::Space, Key::Up, Key::Down, Key::Enter, Key::Delete, Key::Escape].into_iter().for_each(|k| ui.key(k, &mut acts));
    assert!(matches!(acts[..], [Act::Volume(a), Act::Step(false), Act::Step(true), Act::Toggle, Act::Volume(b), Act::Volume(c), Act::Mini] if a > 0.5 && b > 0.5 && c < 0.5), "{acts:?}");
    // What is in the big window stays as it was.
    ui.typed("s1");
    ui.mouse_right((300.0, 40.0));
    ui.set_mini(false);
    assert!(ui.query.is_empty() && ui.menu.is_none() && ui.selected.is_none() && ui.rows.len() == 60);
}
