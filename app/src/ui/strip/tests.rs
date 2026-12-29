use super::*;
use crate::ipod::tests::sample;

/// Nothing on the strip lies over something else, or outside; and the song has at least so much room.
pub(in crate::ui) fn lies_well(ui: &Ui, least: f32) {
    let (t, w) = (ui.strip(), ui.size.0);
    let logo = Some(t.logo).filter(|_| !ui.mini);
    let all: Vec<Rect> = logo.into_iter().chain(t.buttons.map(|b| b.1)).chain([t.deck]).chain(t.tools.iter().map(|b| b.1)).chain(t.stars).chain(t.volume).chain(t.window.iter().map(|b| b.1)).collect();
    for (i, a) in all.iter().enumerate() {
        assert!(a.w > 0.0 && a.x > 0.0 && a.right() <= w && a.y >= 0.0 && a.bottom() <= t.all.bottom(), "{w} {}: {a:?}", ui.scale);
        for b in &all[i + 1..] {
            let common = a.common(b);
            assert!(common.w <= 0.5 || common.h <= 0.5, "{w} {}: {a:?} {b:?}", ui.scale);
        }
    }
    assert!(t.deck.w >= least * ui.scale, "{w} {}: {:?}", ui.scale, t.deck);
}

fn ui() -> Ui {
    let mut ui = Ui::new(1.0, (1180.0, 720.0), (1, false));
    ui.set_tracks((0..9).map(|i| Arc::new(Track::named(&format!("s{i}"), "Mono", "Static"))).collect());
    ui.now.track = Some(ui.here.tracks[3].clone());
    ui
}

fn click(ui: &mut Ui, r: Rect) -> Vec<Act> {
    let (mut acts, p) = (vec![], (r.x + r.w / 2.0, r.y + r.h / 2.0));
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

#[test]
fn nothing_is_left_out() {
    use Hit::{Lyrics, Mute, Queue, Settings, Sound, Wand};
    let mut ui = ui();
    for style in [Style::Modern, Style::Classic, Style::Cyber] {
        ui.set_look(style, "Midnight", "Blue");
        for scale in [1.0, 1.25, 1.5, 2.0] {
            ui.set_scale(scale);
            for w in (860..2000).step_by(20) {
                ui.size = (w as f32 * scale, 720.0 * scale);
                lies_well(&ui, 230.0);
                let t = ui.strip();
                for hit in [Lyrics, Queue, Wand, Sound, Mute, Settings] {
                    let r = t.tool(hit);
                    assert_eq!(ui.strip_hit((r.x + r.w / 2.0, r.y + r.h / 2.0)), hit, "{w} {scale}");
                }
                assert!(t.volume.is_some());
                // In the middle sizes the song's own card needs what these would take.
                assert_eq!((t.stars.is_some(), t.tools.len()), if t.stars.is_some() { (true, 8) } else { (false, 6) }, "{w} {scale}");
            }
            for (w, there) in [(860.0, style != Style::Classic), (1400.0, true)] {
                ui.size.0 = w * scale;
                assert_eq!(ui.strip().stars.is_some(), there, "{w} {scale}");
            }
        }
    }
}

#[test]
fn the_song_that_plays_gets_stars_and_goes_to_a_playlist() {
    let mut ui = ui();
    for wide in [900.0, 1500.0] {
        ui.size.0 = wide;
        ui.now.track = Some(ui.here.tracks[3].clone());
        let r = ui.strip().stars.unwrap();
        let star = |n: f32| Rect::new(r.x + r.w / 5.0 * (n - 1.0), r.y, r.w / 5.0, r.h);
        let acts = click(&mut ui, star(4.0));
        assert!(matches!(&acts[..], [Act::Rate(t, 4)] if t.title == "s3"), "{wide}: {:?} {} {:?}", ui.hover, acts.len(), ui.now.track.as_ref().map(|t| (&t.title, t.stars)));
        assert_eq!(ui.hover, Hit::Stars(4));
        // The one that it has: none.
        let mut song = Track::clone(ui.now.track.as_ref().unwrap());
        song.stars = 4;
        ui.now.track = Some(Arc::new(song));
        assert!(matches!(&click(&mut ui, star(4.0))[..], [Act::Rate(_, 0)]));
        let to = ui.strip().tool(Hit::AddPlaying);
        assert!(click(&mut ui, to).is_empty());
        let menu = ui.menu.as_ref().unwrap();
        assert!(menu.songs.len() == 1 && menu.songs[0].title == "s3" && ui.menu_texts()[0] == "New playlist…", "{:?}", ui.menu_texts());
        ui.close_menu();
    }
    // Nothing plays: nothing to give stars to.
    ui.now.track = None;
    let t = ui.strip();
    assert!(t.stars.is_none() && t.tool(Hit::AddPlaying) == Rect::default() && t.tool(Hit::Flows).w > 0.0);
}

#[test]
fn on_an_ipod_they_are_written_there() {
    let mut ui = ui();
    ui.size.0 = 1500.0;
    let ipod = Arc::new(sample(Path::new("X:/"), 6));
    ui.set_ipods(vec![ipod.clone()]);
    ui.now.track = Some(ipod.songs[2].clone());
    let r = ui.strip().stars.unwrap();
    assert!(matches!(&click(&mut ui, Rect::new(r.x, r.y, r.w / 5.0, r.h))[..], [Act::Change(Some(root), Change::Edit(songs, Edit { stars: Some(_), .. }))] if root == Path::new("X:/") && songs.len() == 1));
    // One that takes nothing shows no stars; what is only a file there has neither.
    let mut locked = Ipod::clone(&ipod);
    locked.refuses = Some("no".into());
    ui.set_ipods(vec![Arc::new(locked)]);
    assert!(ui.strip().stars.is_none());
    ui.set_ipods(vec![ipod]);
    let mut file = Track::named("a", "b", "c");
    file.path = "X:/Music/a.flac".into();
    ui.now.track = Some(Arc::new(file));
    let t = ui.strip();
    assert!(t.stars.is_none() && t.tool(Hit::AddPlaying) == Rect::default());
}
