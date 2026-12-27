use super::*;
use crate::reel::Frame;

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.set_tracks(vec![Arc::new(Track::named("s", "Mono", "Static"))]);
    let mut film = Track::named("Film", "", "");
    film.film = true;
    (ui.now.track, ui.now.seconds, ui.now.at, ui.now.playing, ui.now.volume) = (Some(Arc::new(film)), 100.0, 50.0, true, 0.5);
    ui.open_screen();
    ui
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

/// Left half red, right half blue.
fn frame(width: usize, height: usize) -> Shown {
    let row = (0..width).flat_map(|x| if x < width / 2 { [0, 0, 255, 0] } else { [255, 0, 0, 0] }).collect::<Vec<u8>>();
    Shown::Frame(Arc::new(Frame { width, height, shape: width as f32 / height as f32, pixels: row.repeat(height) }))
}

fn paint(ui: &mut Ui, part: bool) -> Vec<u8> {
    let (w, h) = ui.size;
    let (mut pixels, mut text) = (vec![0; (w * h * 4.0) as usize], crate::text::Text::new());
    let mut canvas = Canvas::new(&mut pixels, w as u32, h as u32, &mut text).unwrap();
    if part {
        ui.paint_picture(&mut canvas);
    } else {
        ui.paint(&mut canvas);
    }
    pixels
}

fn rests(ui: &mut Ui) {
    ui.screen.as_mut().unwrap().stirred = Instant::now() - RESTS;
}

#[test]
fn clicks_and_keys() {
    let mut ui = ui();
    let middle = (500.0, 400.0);
    assert!(matches!(click(&mut ui, middle, false)[..], [Act::Toggle]) && !ui.is_full());
    assert!(matches!(click(&mut ui, middle, true)[..], [Act::Toggle]) && ui.is_full());
    assert!(matches!(press(&mut ui, Key::Right)[..], [Act::Seek(at)] if at == 55.0));
    assert!(matches!(press(&mut ui, Key::Left)[..], [Act::Seek(at)] if at == 45.0));
    assert!(matches!(press(&mut ui, Key::Space)[..], [Act::Toggle]));
    assert!(matches!(press(&mut ui, Key::Up)[..], [Act::Volume(v)] if (v - 0.55).abs() < 0.001));
    ui.typed("x");
    assert!(ui.query.is_empty());
    // First out of the large one, then away.
    press(&mut ui, Key::Escape);
    assert!(!ui.is_full() && ui.has_screen());
    press(&mut ui, Key::Full);
    assert!(ui.is_full());
    let (_, close, full) = ui.screen_places();
    click(&mut ui, (full.x + 9.0, full.y + 9.0), false);
    assert!(!ui.is_full() && ui.has_screen());
    let (_, again, _) = ui.screen_places();
    assert_eq!(close, again);
    click(&mut ui, (close.x + 9.0, close.y + 9.0), false);
    assert!(!ui.has_screen());
    // Its cover on the strip brings it back; and with it open, the lyrics take its place.
    let art = ui.strip().art;
    assert!(matches!(click(&mut ui, (art.x + 9.0, art.y + 9.0), false)[..], [Act::Film]));
    ui.open_screen();
    let mut acts = vec![];
    ui.click(Hit::Lyrics, middle, false, &mut acts);
    assert!(!ui.has_screen() && ui.has_stage());
}

#[test]
fn its_buttons_go_when_nobody_moves() {
    let mut ui = ui();
    ui.show_picture(frame(64, 48));
    assert!(ui.has_controls() && !ui.controls_change());
    rests(&mut ui);
    assert!(!ui.has_controls() && ui.controls_change() && !ui.controls_change());
    // In the window the strip stays; over the whole screen it goes, too.
    assert!(ui.has_strip());
    ui.turn_full(true);
    rests(&mut ui);
    assert!(!ui.has_strip() && !ui.is_over_screen());
    ui.mouse_moved((300.0, 300.0), &mut vec![]);
    assert!(ui.has_strip() && ui.controls_change());
    // The mouse on the strip, or a pause: then they stay.
    ui.mouse_moved((300.0, 20.0), &mut vec![]);
    rests(&mut ui);
    assert!(ui.has_strip());
    ui.mouse_moved((300.0, 300.0), &mut vec![]);
    rests(&mut ui);
    ui.now.playing = false;
    assert!(ui.has_strip());
}

#[test]
fn the_picture_is_in_the_middle_of_black() {
    let mut ui = ui();
    ui.show_picture(frame(64, 48));
    ui.turn_full(true);
    rests(&mut ui);
    let pixel = |all: &[u8], x: usize, y: usize| <[u8; 4]>::try_from(&all[(y * 1180 + x) * 4..][..4]).unwrap();
    for part in [true, false] {
        let all = paint(&mut ui, part);
        // 960 wide, with 110 at each side.
        assert_eq!([pixel(&all, 50, 300), pixel(&all, 1175, 300)], [[0, 0, 0, 255]; 2]);
        assert_eq!([pixel(&all, 112, 0), pixel(&all, 500, 719), pixel(&all, 1068, 360)], [[0, 0, 255, 255], [0, 0, 255, 255], [255, 0, 0, 255]]);
    }
    // A flat one has black above and under it; and one that isn't there leaves all of it black.
    ui.show_picture(frame(640, 80));
    let all = paint(&mut ui, true);
    assert_eq!([pixel(&all, 5, 200), pixel(&all, 5, 360), pixel(&all, 5, 500)], [[0, 0, 0, 255], [0, 0, 255, 255], [0, 0, 0, 255]]);
    ui.show_picture(Shown::Nothing);
    assert!(paint(&mut ui, true).as_chunks().0.iter().all(|p| *p == [0, 0, 0, 255]));
    ui.show_picture(Shown::Broken);
    assert!(paint(&mut ui, false).as_chunks::<4>().0.iter().any(|p| p[0] > 200));
    // However small the window and the picture are.
    for size in [(860.0, 480.0), (1.0, 1.0), (300.0, 90.0)] {
        ui.size = size;
        for f in [frame(1, 1), frame(2, 700), frame(1920, 2)] {
            ui.show_picture(f);
            paint(&mut ui, true);
        }
    }
}

/// How long one takes over a whole screen.
#[test]
#[ignore = "it only measures"]
fn how_fast() {
    let mut ui = ui();
    ui.size = (1920.0, 1080.0);
    ui.turn_full(true);
    ui.show_picture(frame(640, 480));
    let (mut pixels, mut text) = (vec![0; 1920 * 1080 * 4], crate::text::Text::new());
    let start = Instant::now();
    for _ in 0..100 {
        ui.paint_picture(&mut Canvas::new(&mut pixels, 1920, 1080, &mut text).unwrap());
    }
    println!("{:?} for each", start.elapsed() / 100);
}
