use super::*;
use crate::ipod::tests::sample;
use crate::text::Text;

const DAY: i64 = 86_400;

/// Twenty albums of five artists, two songs each. The later ones came later; some were heard and have stars.
fn songs() -> Vec<Arc<Track>> {
    let now = days::now();
    let song = |i: usize| {
        let mut t = Track::named(&format!("s{i:02}"), &format!("Artist {}", i / 8), &format!("Album {:02}", i / 2));
        t.added = 1000 + (i / 2) as i64;
        if i < 10 {
            (t.plays, t.last, t.stars) = (i as u32, if i > 0 { now - i as i64 * DAY } else { 0 }, i as u8 % 6);
        }
        Arc::new(t)
    };
    (0..40).map(song).collect()
}

fn ui(size: (f32, f32), scale: f32) -> Ui {
    let mut ui = Ui::new(scale, size, (1, false));
    ui.set_tracks(songs());
    ui.show(View::Home);
    ui
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn click(ui: &mut Ui, p: (f32, f32)) -> Vec<Act> {
    let mut acts = vec![];
    ui.mouse_moved(p, &mut acts);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn spots(ui: &Ui) -> Vec<(Spot, Rect)> {
    ui.laid_out(ui.places().list).0
}

/// Bring it into sight.
fn at(ui: &mut Ui, spot: Spot) -> (f32, f32) {
    let list = ui.places().list;
    let r = spots(ui).into_iter().find(|s| s.0 == spot).unwrap().1;
    ui.scroll = (ui.scroll + r.y - list.y - 40.0).clamp(0.0, ui.most_scroll());
    ui.target = ui.scroll;
    middle(spots(ui).into_iter().find(|s| s.0 == spot).unwrap().1)
}

/// The names of the shelves with their albums, and of the lists with their songs.
fn said(ui: &Ui) -> Vec<(String, Vec<String>)> {
    let Rows::Home(parts) = &ui.rows else { panic!("not at home") };
    let mut all = vec![];
    for part in parts {
        match part {
            Part::Shelf(shelf) => all.push((shelf.name.clone(), shelf.albums.iter().map(|g| g.name.clone()).collect())),
            Part::Lists(lists) => all.extend(lists.iter().map(|b| (b.name.clone(), b.songs.iter().zip(&b.said).map(|(t, s)| format!("{} {s}", t.title)).collect()))),
        }
    }
    all
}

#[test]
fn what_is_at_home() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    let all = said(&ui);
    let names = |all: &[(String, Vec<String>)]| all.iter().map(|a| a.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(&all), ["New on this computer", "Recently played", "Most played", "Rediscover"]);
    assert_eq!((all[0].1.len(), &all[0].1[0], &all[0].1[1]), (MANY, &"Album 19".to_string(), &"Album 18".to_string()));
    assert_eq!((all[1].1.len(), &all[1].1[0], all[2].1.len(), &all[2].1[0]), (BEST, &"s01 Yesterday".to_string(), BEST, &"s09 9".to_string()));
    // Neither what is new nor what was heard these days; and the same ones all day long.
    let new = ["Album 14", "Album 15", "Album 16", "Album 17", "Album 18", "Album 19", "Album 00", "Album 01", "Album 02", "Album 03", "Album 04"];
    assert!(all[3].1.len() == 9 && all[3].1.iter().all(|a| !new.contains(&a.as_str())), "{all:?}");
    ui.refill(true);
    assert_eq!(said(&ui), all);

    // With an iPod its albums come first, and the lists of both.
    let mut ipod = sample(Path::new("X:/"), 6);
    for (i, t) in ipod.songs.iter_mut().enumerate() {
        let t = Arc::make_mut(t);
        (t.plays, t.album, t.added) = (i as u32, format!("There {i}"), i as i64 + 1);
        *t = std::mem::take(t).ready();
    }
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    let all = said(&ui);
    assert_eq!(names(&all), ["New on ANNAIPOD", "Most played on ANNAIPOD", "Most played here", "New on this computer", "Rediscover"]);
    assert_eq!((&all[0].1[0], all[0].1.len(), &all[1].1[0]), (&"There 5".to_string(), 6, &"p5 5".to_string()));
    assert_eq!(ui.page_line(), "40 songs on this computer  ·  ANNAIPOD, 1.1 GB free");
    // It is pulled out while one of its albums is open that was chosen here: back to all songs, and no way to its page.
    let tile = at(&mut ui, Spot::Tile(0, 1));
    assert!(click(&mut ui, tile).is_empty());
    assert_eq!((ui.on, &ui.view), (Some(0), &View::Album("there 4\u{1}even".into())));
    ui.set_ipods(vec![]);
    assert_eq!((ui.on, &ui.view, ui.opened_on.is_none()), (None, &View::Songs, true));

    // "Play" begins with all of the songs that can be played.
    ui.show(View::Home);
    let mut acts = vec![];
    ui.key(Key::Space, &mut acts);
    assert!(matches!(&acts[..], [Act::Play(songs, 0)] if songs.len() == 40));

    // Little there, or nothing.
    ui.show(View::Home);
    ui.set_tracks(songs()[20..24].to_vec());
    assert_eq!(names(&said(&ui)), ["New on this computer"]);
    assert_eq!(ui.on, None);
    ui.set_tracks(vec![]);
    assert!(said(&ui).is_empty() && ui.is_bare());
}

#[test]
fn a_click_at_home() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    // An album opens, and the way back is to this place.
    let tile = at(&mut ui, Spot::Tile(2, 1));
    let before = ui.scroll;
    assert!(before > 100.0);
    let name = said(&ui)[3].1[1].clone();
    let mut acts = vec![];
    ui.mouse_down(tile, false, &mut acts);
    assert_eq!(ui.view, View::Home);
    ui.mouse_up(tile, &mut acts);
    assert!(matches!(&ui.view, View::Album(key) if key.starts_with(&name.to_lowercase())) && ui.is_inside() && ui.rows.len() == 2 && acts.is_empty());
    ui.key(Key::Escape, &mut acts);
    assert_eq!((&ui.view, ui.scroll), (&View::Home, before));
    // Pressed here and let go there is no click.
    ui.mouse_down(tile, false, &mut acts);
    ui.mouse_up((tile.0 + 300.0, tile.1), &mut acts);
    assert_eq!(ui.view, View::Home);
    // From another page the way back is another one.
    click(&mut ui, tile);
    ui.show(View::Artists);
    ui.key(Key::Down, &mut acts);
    ui.key(Key::Enter, &mut acts);
    ui.key(Key::Escape, &mut acts);
    assert_eq!(ui.view, View::Artists);
    ui.show(View::Home);

    // A song plays, and the others of its list after it; once for a double click.
    let song = at(&mut ui, Spot::Song(1, 1, 2));
    assert!(matches!(&click(&mut ui, song)[..], [Act::Play(songs, 2)] if songs.len() == BEST && songs[2].title == "s07"));
    ui.mouse_down(song, true, &mut acts);
    ui.mouse_up(song, &mut acts);
    assert!(acts.is_empty() && ui.view == View::Home);
    // The right button: for the song, or for all of the album.
    ui.mouse_right(song);
    assert_eq!(ui.menu.as_ref().unwrap().songs.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["s07"]);
    ui.menu = None;
    let tile = at(&mut ui, Spot::Tile(0, 0));
    ui.mouse_right(tile);
    assert_eq!(ui.menu.as_ref().unwrap().songs.len(), 2);
    ui.menu = None;
    // The names do nothing.
    let name = at(&mut ui, Spot::Name(0, 0));
    assert!(ui.hit(name) == Hit::None && click(&mut ui, name).is_empty());

    // The keys turn the page; what is written is looked for among all songs.
    ui.key(Key::End, &mut acts);
    assert_eq!(ui.target, ui.most_scroll());
    ui.key(Key::Up, &mut acts);
    ui.key(Key::PageUp, &mut acts);
    ui.key(Key::Home, &mut acts);
    assert_eq!(ui.target, 0.0);
    ui.typed("s1");
    assert_eq!((&ui.view, ui.rows.len()), (&View::Songs, 10));
    ui.show(View::Home);
    assert!(ui.query.is_empty() && !ui.is_bare() && acts.is_empty());
}

#[test]
fn how_much_was_heard() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    ui.show(View::Heard);
    let Rows::Heard(heard) = &ui.rows else { panic!() };
    assert_eq!(heard.figures.iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), ["45", "1 h 15 min", "9 / 40", "31"]);
    let bars = |i: usize| heard.cards[i].bars.iter().map(|b| (b.name.as_str(), b.n)).collect::<Vec<_>>();
    assert_eq!(bars(0), [("Artist 0", 28), ("Artist 1", 17)]);
    assert_eq!((bars(1).len(), bars(1)[0], bars(2)[0]), (TOP, ("s09", 9), ("Album 04", 17)));
    assert_eq!((heard.cards[3].name.as_str(), bars(3).iter().map(|b| b.1).collect::<Vec<_>>()), ("Stars  ·  32 without", vec![1, 1, 2, 2, 2]));
    assert_eq!(ui.page_line(), "45 plays on this computer");
    // To the artist and back; the songs play.
    let artist = at(&mut ui, Spot::Bar(0, 1));
    assert!(click(&mut ui, artist).is_empty());
    assert_eq!(ui.view, View::Artist("artist 1".into()));
    ui.key(Key::Escape, &mut vec![]);
    assert_eq!(ui.view, View::Heard);
    let song = at(&mut ui, Spot::Bar(1, 3));
    assert!(matches!(&click(&mut ui, song)[..], [Act::Play(songs, 3)] if songs.len() == TOP));
    let stars = at(&mut ui, Spot::Bar(3, 0));
    assert!(ui.hit(stars) == Hit::None && click(&mut ui, stars).is_empty());
    // One more was heard: it is counted at once.
    let mut one = Track::clone(&ui.here.tracks[20]);
    one.plays = 1;
    let (path, one) = (one.path.clone(), Arc::new(one));
    ui.renew(&HashMap::from([(path.as_path(), &one)]));
    assert_eq!(ui.page_line(), "46 plays on this computer");

    // Nothing heard: it says so. An iPod has such a page only if it has counted something.
    ui.set_tracks(songs()[20..].to_vec());
    assert!(ui.is_bare() && spots(&ui).is_empty());
    let mut ipod = sample(Path::new("X:/"), 3);
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    ui.show_ipod(0);
    let tabs = ui.places().tabs.len();
    Arc::make_mut(&mut ipod.songs[2]).plays = 3;
    ui.set_ipods(vec![Arc::new(ipod.clone())]);
    assert_eq!(ui.places().tabs.len(), tabs + 1);
    ui.open_tab(tabs as u8 - 1);
    assert!(matches!(&ui.rows, Rows::Heard(heard) if heard.plays == 3) && ui.on == Some(0));
    // Only what has a file is played from there.
    let artist = at(&mut ui, Spot::Bar(0, 0));
    ui.mouse_right(artist);
    let mut acts = vec![];
    ui.key(Key::Down, &mut acts);
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(&acts[..], [Act::Play(songs, 0)] if songs.iter().map(|t| t.title.as_str()).eq(["p0", "p2"])));
    // It is read again while the artist is open: the way back stays.
    click(&mut ui, artist);
    assert_eq!((&ui.view, ui.rows.len()), (&View::Artist("even".into()), 3));
    Arc::make_mut(&mut ipod.songs[2]).plays = 4;
    ui.set_ipods(vec![Arc::new(ipod)]);
    ui.key(Key::Escape, &mut acts);
    assert_eq!((ui.on, &ui.view), (Some(0), &View::Heard));
    ui.set_ipods(vec![Arc::new(sample(Path::new("X:/"), 6))]);
    assert_eq!((ui.on, &ui.view), (Some(0), &View::Songs));
}

/// Nothing lies over anything else or beside the page, whatever the window's size, and all can be painted.
#[test]
fn pages_have_room() {
    for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1920.0, 1040.0, 1.0), (1290.0, 720.0, 1.5), (3840.0, 2100.0, 2.0)] {
        for (view, side) in [(View::Home, false), (View::Home, true), (View::Heard, false), (View::Heard, true)] {
            let mut ui = ui((w, h), scale);
            (ui.side, ui.motion.calm) = (side, true);
            ui.show(view);
            let list = ui.places().list;
            let (all, high) = ui.laid_out(list);
            let holds = |s: &Spot| matches!(s, Spot::Card(_));
            for (i, (spot, r)) in all.iter().enumerate() {
                assert!(r.x >= list.x && r.right() <= list.right() && r.w > 60.0 * scale && r.y >= list.y && r.bottom() <= list.y + high, "{w} {scale} {spot:?} {r:?} {list:?}");
                let over = all[..i].iter().find(|(s, o)| !holds(s) && !holds(spot) && o.x < r.right() && r.x < o.right() && o.y < r.bottom() && r.y < o.bottom());
                assert!(over.is_none(), "{w} {scale} {spot:?} over {over:?}");
            }
            let (mut text, mut bytes) = (Text::new(), vec![0; (w * h) as usize * 4]);
            for scroll in [0.0, 90.0, ui.most_scroll()] {
                (ui.scroll, ui.target) = (scroll, scroll);
                ui.paint(&mut Canvas::new(&mut bytes, w as u32, h as u32, &mut text).unwrap());
            }
            assert!(spots(&ui).last().unwrap().1.bottom() <= list.bottom());
        }
    }
}

#[test]
fn numbers() {
    assert_eq!([0, 999, 1000, 1_234_567].map(grouped), ["0", "999", "1,000", "1,234,567"]);
    assert_eq!([0.0, 3540.0, 3599.0, 86_340.0, 190_800.0].map(long), ["0 min", "59 min", "1 h 0 min", "23 h 59 min", "2 d 5 h"]);
}
