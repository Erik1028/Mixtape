use super::*;

fn ui(size: (f32, f32), scale: f32) -> Ui {
    let mut ui = Ui::new(scale, size, (1, false));
    ui.set_tracks((0..60).map(|i| Arc::new(Track::named(&format!("s{i:02}"), "Mono", "Static"))).collect());
    (ui.folders, ui.data) = (vec!["Z:/Zene".into()], "Z:/Data".into());
    ui
}

fn click(ui: &mut Ui, r: Rect) -> Vec<Act> {
    let mut acts = vec![];
    let p = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    ui.mouse_down(p, false, &mut acts);
    ui.mouse_up(p, &mut acts);
    acts
}

fn spot(ui: &Ui, hit: Hit) -> Rect {
    let page = ui.prefs.unwrap();
    ui.pref_places(page, ui.sheet().body).into_iter().find_map(|(.., b)| b.filter(|b| b.0 == hit)).unwrap().1
}

fn gear(ui: &Ui) -> Rect {
    ui.strip().tool(Hit::Settings)
}

#[test]
fn what_can_be_set() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    let r = gear(&ui);
    assert!(click(&mut ui, r).is_empty() && ui.prefs == Some(0) && ui.is_asking());
    let r = spot(&ui, Hit::Folder);
    let folders = std::mem::take(&mut ui.folders);
    assert!(matches!(click(&mut ui, r)[..], [Act::Folder]));
    ui.folders = folders;
    assert!(click(&mut ui, r).is_empty() && ui.menu_texts()[0] == "Add a folder…" && ui.prefs == Some(0));
    ui.key(Key::Escape, &mut vec![]);
    assert!(ui.menu.is_none() && ui.prefs == Some(0));
    let r = spot(&ui, Hit::Rescan);
    assert!(matches!(click(&mut ui, r)[..], [Act::Rescan]));
    ui.scanning = Some((3, 9));
    assert!(click(&mut ui, r).is_empty());
    // The same row stays the first one.
    (ui.scroll, ui.target) = (10.0 * ROW, 10.0 * ROW);
    let r = spot(&ui, Hit::Covers);
    assert!(matches!(click(&mut ui, r)[..], [Act::Look]) && ui.tall && ui.scroll == 10.0 * TALL && ui.target == ui.scroll);
    assert!(matches!(click(&mut ui, r)[..], [Act::Look]) && !ui.tall && ui.scroll == 10.0 * ROW);
    // The left half is English, the right one Hungarian; it is the app that speaks it from then on.
    let r = spot(&ui, Hit::Language(0));
    let half = Rect::new(r.x, r.y, r.w / 2.0, r.h);
    assert!(matches!(click(&mut ui, half)[..], [Act::Language("en")]));
    assert!(matches!(click(&mut ui, Rect::new(r.x + half.w, r.y, half.w, r.h))[..], [Act::Language("hu")]) && ui.prefs == Some(0));
    let page = ui.sheet().pages;
    assert!(click(&mut ui, page[2]).is_empty() && ui.prefs == Some(IPOD));
    let r = spot(&ui, Hit::Converter);
    assert!(matches!(click(&mut ui, r)[..], [Act::Converter]));
    click(&mut ui, page[NET as usize]);
    let r = spot(&ui, Hit::WordsOn);
    assert!(matches!(click(&mut ui, r)[..], [Act::Online]) && !ui.online);
    let r = spot(&ui, Hit::FindCovers);
    assert!(matches!(click(&mut ui, r)[..], [Act::Internet]) && !ui.finds_covers);
    // Without a number Discord can't be told anything: so it is asked for. The settings are there again afterwards.
    let r = spot(&ui, Hit::OnDiscord);
    assert!(matches!(click(&mut ui, r)[..], [Act::Internet]) && ui.discord.on && ui.prefs.is_none() && ui.dialog.is_some());
    ui.key(Key::Escape, &mut vec![]);
    assert!(ui.prefs == Some(NET) && ui.dialog.is_none());
    let r = spot(&ui, Hit::DiscordId);
    assert!(click(&mut ui, r).is_empty());
    ui.typed(" id: 1234 5678\n");
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(acts[..], [Act::Internet]) && ui.discord.id == "12345678" && ui.prefs == Some(NET));
    // What a phone needs is there once it may come in; another link only if that is really wanted.
    click(&mut ui, page[PHONE as usize]);
    assert!(!ui.has_phone_page());
    let r = spot(&ui, Hit::OnPhone);
    assert!(matches!(click(&mut ui, r)[..], [Act::Phone]) && ui.has_phone_page());
    let low = spot(&ui, Hit::NewLink);
    ui.phone_at = Some([192, 168, 1, 20].into());
    let r = spot(&ui, Hit::NewLink);
    assert!(low.bottom() + CARD == r.bottom() + 68.0 && click(&mut ui, r).is_empty() && !ui.has_phone_page());
    ui.key(Key::Escape, &mut vec![]);
    assert!(ui.has_phone_page() && click(&mut ui, r).is_empty());
    let mut acts = vec![];
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(acts[..], [Act::NewLink]) && ui.prefs == Some(PHONE));
    click(&mut ui, page[ABOUT as usize]);
    let r = spot(&ui, Hit::Data);
    assert!(matches!(click(&mut ui, r)[..], [Act::Data]));
    // On it where there is nothing: it stays. Its cross, or beside it: it goes, and the row there isn't chosen.
    let all = ui.sheet().all;
    click(&mut ui, Rect::new(all.x + 20.0, all.bottom() - 20.0, 2.0, 2.0));
    assert!(ui.prefs == Some(ABOUT));
    let r = ui.sheet().close;
    click(&mut ui, r);
    assert!(ui.prefs.is_none());
    ui.open_prefs();
    click(&mut ui, Rect::new(all.right() + 10.0, all.y + 60.0, 2.0, 2.0));
    assert!(ui.prefs.is_none() && ui.selected.is_none());
}

#[test]
fn the_strip_works_meanwhile() {
    let mut ui = ui((1180.0, 720.0), 1.0);
    let r = gear(&ui);
    click(&mut ui, r);
    let next = ui.strip().buttons[3].1;
    assert!(matches!(click(&mut ui, next)[..], [Act::Step(true)]) && ui.prefs.is_some());
    // What opens something else closes it, the same button too.
    click(&mut ui, r);
    assert!(ui.prefs.is_none());
    click(&mut ui, r);
    let wand = ui.strip().tool(Hit::Wand);
    click(&mut ui, wand);
    assert!(ui.prefs.is_none() && ui.flyout == Some(Flyout::Wand));
    click(&mut ui, r);
    assert!(ui.prefs.is_some() && ui.flyout.is_none());
    // Letters, the wheel and the right button don't reach the list.
    ui.typed("s01");
    ui.wheel(-3.0, &mut vec![]);
    ui.mouse_right((700.0, 600.0));
    assert!(ui.query.is_empty() && ui.target == 0.0 && ui.menu.is_none() && ui.rows.len() == 60);
    let mut acts = vec![];
    [Key::Down, Key::Down, Key::Tab, Key::Tab, Key::Tab, Key::Tab, Key::Tab, Key::Up].into_iter().for_each(|k| ui.key(k, &mut acts));
    assert!(ui.prefs == Some(0) && acts.is_empty() && ui.selected.is_none());
    ui.shift = true;
    ui.key(Key::Tab, &mut acts);
    assert!(ui.prefs == Some(ABOUT));
    ui.key(Key::Escape, &mut acts);
    assert!(ui.prefs.is_none());
}

#[test]
fn it_fits_into_every_window() {
    for (w, h, scale) in [(860.0, 480.0, 1.0), (1180.0, 720.0, 1.0), (1290.0, 720.0, 1.5), (2560.0, 1400.0, 1.5)] {
        let mut ui = ui((w, h), scale);
        let ipod = |i: u32| {
            let mut ipod = Ipod::default();
            (ipod.root, ipod.name, ipod.model) = (format!("{i}:/").into(), format!("iPod {i}"), "iPod mini".into());
            ipod
        };
        ui.set_ipods((0..3).map(|i| Arc::new(ipod(i))).collect());
        ui.open_prefs();
        let at = ui.sheet();
        assert!(at.all.x >= 0.0 && at.all.y >= 0.0 && at.all.right() <= w && at.all.bottom() <= h);
        assert!(at.pages[6].bottom() < at.all.bottom() && at.close.right() < at.all.right());
        (ui.phone.on, ui.phone_at) = (true, Some([192, 168, 1, 20].into()));
        for page in 0..7 {
            let all = ui.pref_places(page, at.body);
            assert_eq!(all.len(), ui.prefs_on(page).len(), "page {page} of {w}x{h}");
            assert!(all.iter().filter_map(|a| a.2).all(|(_, r)| r.x > at.body.x + 100.0 * scale && r.right() <= at.body.right()));
            let (mut pixels, mut text) = (vec![0u8; (w * h * 4.0) as usize], crate::text::Text::new());
            ui.prefs = Some(page);
            ui.paint(&mut Canvas::new(&mut pixels, w as u32, h as u32, &mut text).unwrap());
        }
    }
}
