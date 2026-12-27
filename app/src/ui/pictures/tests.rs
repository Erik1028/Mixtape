use super::*;

fn lists() -> Ui {
    let mut ui = Ui::new(1.0, (860.0, 480.0), (1, false));
    let song = Arc::new(Track::named("Rain", "Somebody", "Clouds"));
    ui.set_tracks(vec![song.clone()]);
    ui.set_lists(vec![List { pid: 1, name: "Nyár".into(), songs: vec![song], ..List::default() }, List { pid: 2, name: "Empty".into(), ..List::default() }]);
    ui.show(View::Playlists);
    ui
}

fn art(ui: &Ui, i: usize) -> Option<String> {
    let Rows::Groups(all) = &ui.rows else { panic!() };
    all[i].art.as_ref().map(|t| t.path.to_string_lossy().into_owned())
}

#[test]
fn a_playlist_gets_a_picture() {
    let mut ui = lists();
    assert!(art(&ui, 0).unwrap().ends_with("Rain.flac") && art(&ui, 1).is_none());
    let mut acts = vec![];
    // By the keys: the cassette.
    ui.ask_picture(None, (1, "Nyár".into()));
    [Key::Down, Key::End, Key::Right].into_iter().for_each(|k| ui.key(k, &mut acts));
    ui.key(Key::Enter, &mut acts);
    assert!(matches!(acts[..], [Act::Pictures]) && ui.dialog.is_none());
    assert_eq!((ui.list_pictures.get("here:1"), art(&ui, 0)), (Some(&100), Some(drawn::song(100, "Nyár").path.to_string_lossy().into_owned())));
    // The page of the list has it as well.
    ui.show(View::Playlist("1".into()));
    assert!(ui.pictured.is_some());
    // By the mouse: another one, and none again. The same one once more is nothing new.
    for (i, now) in [(5, Some(4)), (0, None), (0, None)] {
        acts.clear();
        let had = ui.list_pictures.get("here:1").copied();
        ui.ask_picture(None, (1, "Nyár".into()));
        let all = ui.picture_spots();
        assert!(all.all.x >= 0.0 && all.all.y >= 0.0 && ui.tile(all.all, MANY - 1).bottom() < all.go.y);
        let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        ui.click_dialog(middle(ui.tile(all.all, i)), false, &mut acts);
        assert!(acts.is_empty() && ui.dialog.is_some());
        ui.click_dialog(middle(all.go), false, &mut acts);
        assert_eq!((ui.list_pictures.get("here:1").copied(), acts.len(), ui.dialog.is_none()), (now, (had != now) as usize, true));
    }
    assert!(ui.pictured.is_none());
    // Left without a choice.
    ui.ask_picture(None, (2, "Empty".into()));
    [Key::Right, Key::Escape].into_iter().for_each(|k| ui.key(k, &mut acts));
    assert!(ui.list_pictures.is_empty() && ui.dialog.is_none());
    assert_eq!(picture_key(&Some("X:".into()), 0x2D0E11112222C0DA), "pl:2D0E11112222C0DA");
}
