//! The menu of the right mouse button: for a song, an album, an artist, a playlist, the song that plays, and an iPod.

use super::chosen::Out;
use super::*;
use crate::smart;

const WIDTH: f32 = 236.0;
const ITEM: f32 = 30.0;
const GAP: f32 = 9.0;
const EDGE: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pick {
    Open,
    Play,
    Shuffle,
    PlayNext,
    Queue,
    Album,
    Artist,
    /// Of the playing song: the list that has it, and its words.
    InList,
    Lyrics,
    /// The menu becomes one of the playlists; there, one of them or a new one.
    AddTo,
    ToList(u64),
    NewList,
    /// Photos or videos: more of them, files or a whole folder; one large; and away with those that are selected.
    MoreFiles,
    MoreFolder,
    Large,
    DeletePhotos,
    /// One more music folder; or the how manyth is not to be one any more.
    AddFolder,
    LeaveOut(usize),
    /// Out of the playlist.
    Remove,
    Rename,
    Picture,
    Delete,
    Edit,
    /// Off the iPod.
    DeleteSongs,
    Copy,
    /// From the iPod to this computer.
    Fetch,
    Reveal,
    Eject,
    /// On the stage: look for the words again or for others, one of those, and whether the internet may be asked.
    WordsAgain,
    WordsOthers,
    Words(usize),
    WordsOn,
    /// A new smart playlist, the how manyth of the usual ones, the rules of one, and its songs chosen again.
    NewSmart,
    Usual(usize),
    Rules,
    Refresh,
    /// In its dialog: all rules or any, the order, and of the how manyth rule what it is about and how it compares.
    AllOrAny(bool),
    Sort(smart::Sort),
    Field(u8, smart::Field),
    Is(u8, smart::How),
    /// In the menus of the old look: the same as a click on something, or as a key; a page of the settings; and the end.
    Click(Hit),
    Press(Key),
    Page(u8),
    Exit,
}

struct Item {
    pick: Pick,
    text: String,
    on: bool,
    /// The first of a group: there is a line above it.
    line: bool,
    /// It is so now.
    now: bool,
}

/// What it was opened for. Rows may move while it is open.
enum About {
    Song(usize),
    /// The songs that are selected.
    Several,
    Group(String),
    Playing,
    Ipod(PathBuf),
    /// Where there is nothing.
    Nothing,
}

pub(super) struct Menu {
    at: (f32, f32),
    items: Vec<Item>,
    about: About,
    pub(super) songs: Vec<Arc<Track>>,
    /// Songs may be in a playlist several times: which of them these are.
    whiches: Vec<usize>,
    /// It ends at its place and stands above it.
    up: bool,
    pub(super) wide: f32,
    /// The first item that is seen, if there are more than fit.
    first: usize,
    /// The how manyth of the old look's menus it is.
    pub(super) top: Option<u8>,
}

impl Menu {
    fn new(at: (f32, f32), about: About, songs: Vec<Arc<Track>>) -> Menu {
        Menu { at, items: vec![], about, songs, whiches: vec![], up: false, wide: WIDTH, first: 0, top: None }
    }

    /// Under a button.
    pub(super) fn at(at: (f32, f32)) -> Menu {
        Menu::new(at, About::Nothing, vec![])
    }

    pub(super) fn add(&mut self, pick: Pick, text: impl Into<String>, on: bool) {
        self.items.push(Item { pick, text: text.into(), on, line: false, now: false });
    }

    /// One of several of which one is chosen.
    pub(super) fn choice(&mut self, pick: Pick, text: &str, now: bool) {
        self.items.push(Item { pick, text: text.into(), on: true, line: false, now });
    }

    /// What is added from here on is a group of its own.
    pub(super) fn group(&mut self, add: impl FnOnce(&mut Menu)) {
        let n = self.items.len();
        add(self);
        if let Some(first) = self.items.get_mut(n).filter(|_| n > 0) {
            first.line = true;
        }
    }
}

impl Ui {
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    /// There is an item of the menu at this place.
    pub fn is_item(&self, p: (f32, f32)) -> bool {
        matches!(self.hit(p), Hit::Menu(_))
    }

    /// True if there was one.
    pub fn close_menu(&mut self) -> bool {
        let was = self.menu.take().is_some();
        if was {
            self.hover = Hit::None;
        }
        was
    }

    /// The right button.
    pub fn mouse_right(&mut self, p: (f32, f32)) {
        self.let_go();
        if self.is_asking() || self.mini || self.held != Hit::None {
            return;
        }
        if self.menu.is_some() {
            if matches!(self.hit(p), Hit::Menu(_) | Hit::MenuEdge) {
                return;
            }
            self.menu = None;
        }
        if let Some(flyout) = self.flyout {
            if self.panel(flyout).has(p) {
                return;
            }
            self.flyout = None;
        }
        match self.hit(p) {
            Hit::Row(i) => {
                if !self.several.contains(&i) {
                    self.choose(Some(i));
                }
                self.open_menu(p, i);
            }
            Hit::Viewer => self.menu_of_photo(p, true),
            Hit::Spot(i) => self.menu_of_songs(p, self.songs_of_spot(i as usize)),
            Hit::Flow => self.menu_of_songs(p, self.songs_at_cover(p)),
            Hit::Ipod(i) => {
                let ipod = &self.ipods[i as usize].0;
                let mut menu = Menu::new(p, About::Ipod(ipod.root.clone()), vec![]);
                menu.add(Pick::Open, t("Open"), true);
                menu.add(Pick::Fetch, t("Copy all to this computer…"), ipod.songs.iter().chain(&ipod.files).any(|t| !t.gone));
                menu.group(|m| m.add(Pick::Eject, t("Eject"), true));
                self.menu = Some(menu);
            }
            _ => {
                let l = self.places();
                if let Some(track) = self.now.track.clone().filter(|_| self.strip().deck.has(p)) {
                    let mut menu = Menu::new(p, About::Playing, vec![track]);
                    self.add_lists(&mut menu);
                    self.add_places(&mut menu);
                    menu.group(|m| m.add(Pick::Lyrics, t("Lyrics"), true));
                    self.menu = Some(menu);
                } else if l.list.has(p) && self.is_no_music() && !self.has_screen() && !self.has_viewer() && !self.hides_page() {
                    self.menu_of_more(p);
                } else if l.list.has(p) && self.view == View::Playlists && !self.has_screen() && !self.has_viewer() && !self.hides_page() {
                    if self.on.is_some() {
                        self.menu_of_new(p);
                    } else {
                        let mut menu = Menu::at(p);
                        menu.add(Pick::NewList, t("New playlist…"), true);
                        self.menu = Some(menu);
                    }
                }
            }
        }
        self.hover = self.hit(p);
    }

    /// Of songs that are no row of a list.
    pub(super) fn menu_of_songs(&mut self, p: (f32, f32), songs: Vec<Arc<Track>>) {
        let mut menu = Menu::new(p, About::Nothing, songs);
        let (any, one) = (menu.songs.iter().any(|t| !t.gone), menu.songs.len() == 1);
        if menu.songs.is_empty() {
            return;
        }
        menu.add(Pick::Play, t("Play"), any);
        if !one {
            menu.add(Pick::Shuffle, t("Shuffle"), any);
        }
        menu.add(Pick::PlayNext, t("Play next"), any);
        menu.add(Pick::Queue, t("Add to queue"), any);
        menu.group(|m| self.add_lists(m));
        if one {
            self.add_places(&mut menu);
        } else {
            menu.group(|m| {
                self.add_info(m);
                self.add_copy(m);
            });
        }
        self.menu = Some(menu);
    }

    /// The button for the music folders: the first one is chosen, then it is asked what is to be done.
    pub(super) fn click_folder(&mut self, button: Rect, up: bool, acts: &mut Vec<Act>) {
        if self.folders.is_empty() {
            return acts.push(Act::Folder);
        }
        let gap = 6.0 * self.scale;
        let mut menu = Menu::new((button.x, if up { button.y - gap } else { button.bottom() + gap }), About::Nothing, vec![]);
        menu.up = up;
        menu.add(Pick::AddFolder, t("Add a folder…"), true);
        // Of those of the same name also the folder that they are in, as short as it says which.
        let above = |f: &Path| f.parent().map_or(String::new(), |p| p.display().to_string());
        let short = |f: &Path| f.parent().and_then(|p| Some((p.parent()?, p.file_name()?))).map_or(above(f), |(more, last)| if more.parent().is_some() { format!("…{}{}", std::path::MAIN_SEPARATOR, last.to_string_lossy()) } else { above(f) });
        menu.group(|m| {
            for (i, folder) in self.folders.iter().enumerate() {
                let name = Ui::folder_name(folder);
                let same: Vec<&PathBuf> = self.folders.iter().filter(|f| *f != folder && Ui::folder_name(f).eq_ignore_ascii_case(&name)).collect();
                let place = if same.iter().any(|f| short(f).eq_ignore_ascii_case(&short(folder))) { above(folder) } else { short(folder) };
                m.wide = if same.is_empty() { m.wide } else { 340.0 };
                m.add(Pick::LeaveOut(i), if same.is_empty() { say!("Leave out “{}”", name) } else { say!("Leave out “{}” in {}", name, place) }, true);
            }
        });
        self.menu = Some(menu);
    }

    pub(super) fn menu_of_stage(&mut self, at: (f32, f32)) {
        let mut menu = Menu::new(at, About::Nothing, vec![]);
        menu.add(Pick::WordsOthers, t("Choose other lyrics…"), self.online);
        menu.add(Pick::WordsAgain, t("Look again"), true);
        menu.group(|m| m.add(Pick::WordsOn, if self.online { t("Don't look on the internet") } else { t("Look on the internet too") }, true));
        self.menu = Some(menu);
    }

    pub(super) fn menu_of_words(&mut self, at: (f32, f32), others: &[crate::lyrics::Other]) {
        let mut menu = Menu::new(at, About::Nothing, vec![]);
        for (i, o) in others.iter().enumerate() {
            let name = if o.album.is_empty() { &o.title } else { &o.album };
            menu.add(Pick::Words(i), format!("{}  ·  {name}{}", clock(o.seconds), if o.timed { "" } else { t(" (no times)") }), true);
        }
        self.menu = Some(menu);
    }

    /// The same by a key, for the selected row.
    pub(super) fn menu_by_key(&mut self) {
        let Some(i) = self.selected.filter(|i| *i < self.rows.len()) else { return };
        self.bring_up(i);
        self.scroll = self.target;
        let l = self.places();
        let r = self.spot(l.list, i);
        let at = if self.is_grid() { (r.x + 12.0 * self.scale, r.y + r.w) } else { (l.columns[0].x + 24.0 * self.scale, r.bottom()) };
        self.open_menu(at, i);
        self.walk(1);
    }

    fn open_menu(&mut self, at: (f32, f32), row: usize) {
        if self.view == View::Photos {
            return self.menu_of_photo(at, true);
        }
        if self.view == View::Videos {
            return self.menu_of_video(at, row);
        }
        let mut menu = match &self.rows {
            Rows::Songs(_) if self.several.contains(&row) => {
                let mut menu = Menu::new(at, About::Several, self.chosen_songs());
                menu.whiches = self.whiches(&self.chosen_rows());
                menu.add(Pick::Play, t("Play"), menu.songs.iter().any(|t| !t.gone));
                menu
            }
            Rows::Songs(songs) => {
                let Some(track) = songs.get(row) else { return };
                let mut menu = Menu::new(at, About::Song(row), vec![track.clone()]);
                menu.whiches = self.whiches(&[row]);
                menu.add(Pick::Play, t("Play"), !track.gone);
                menu
            }
            Rows::Groups(groups) => {
                let Some(group) = groups.get(row) else { return };
                let songs = self.songs_in(&self.inside(&group.key)).into_iter().filter(|t| !t.gone).collect();
                let mut menu = Menu::new(at, About::Group(group.key.clone()), songs);
                menu.add(Pick::Open, t("Open"), true);
                let any = !menu.songs.is_empty();
                menu.group(|m| {
                    m.add(Pick::Play, t("Play"), any);
                    m.add(Pick::Shuffle, t("Shuffle"), any);
                });
                menu
            }
            _ => return,
        };
        let any = menu.songs.iter().any(|t| !t.gone);
        menu.add(Pick::PlayNext, t("Play next"), any);
        menu.add(Pick::Queue, t("Add to queue"), any);
        menu.group(|m| {
            self.add_lists(m);
            if self.out() == Some(Out::Remove) {
                m.add(Pick::Remove, t("Remove from this playlist"), true);
            }
            if self.view == View::Playlists && let About::Group(key) = &m.about && let Some(list) = self.list(key).filter(|l| l.pid != 0) {
                if self.smart(&self.place(), list.pid).is_some() {
                    m.add(Pick::Rules, t("Edit rules…"), true);
                    m.add(Pick::Refresh, t("Refresh now"), true);
                }
                m.add(Pick::Rename, t("Rename…"), true);
                m.add(Pick::Picture, t("Choose cover…"), true);
                m.add(Pick::Delete, t("Delete…"), true);
            }
        });
        if matches!(menu.about, About::Song(_)) {
            self.add_places(&mut menu);
        } else {
            menu.group(|m| {
                self.add_info(m);
                self.add_copy(m);
            });
        }
        // Of a playlist "Delete" is the list alone, that is enough there.
        if self.view != View::Playlists && menu.songs.first().is_some_and(|t| t.more.is_some()) {
            menu.group(|m| m.add(Pick::DeleteSongs, t("Delete from the iPod…"), true));
        }
        if matches!(menu.about, About::Several) {
            let n = menu.songs.len();
            menu.items.iter_mut().filter(|i| i.on && i.pick != Pick::AddTo).for_each(|i| i.text += &format!("   ({n})"));
        }
        self.menu = Some(menu);
    }

    /// It goes into no list and no queue.
    fn menu_of_video(&mut self, at: (f32, f32), row: usize) {
        let videos = self.chosen_songs();
        let Rows::Songs(all) = &self.rows else { return };
        let Some(one) = all.get(row) else { return };
        let mut menu = Menu::new(at, if videos.len() > 1 { About::Several } else { About::Song(row) }, videos);
        if menu.songs.len() == 1 {
            menu.add(Pick::Play, t("Play"), !one.gone);
        }
        menu.group(|m| {
            self.add_info(m);
            if m.songs.len() == 1 {
                m.add(Pick::Reveal, t("Show in folder"), !one.gone);
            }
        });
        menu.group(|m| m.add(Pick::DeleteSongs, t("Delete from the iPod…"), true));
        self.menu = Some(menu);
    }

    /// Which playlist are these songs for? `up`: it stands above this place.
    pub(super) fn menu_of_lists(&mut self, at: (f32, f32), up: bool, songs: Vec<Arc<Track>>) {
        if self.may_change(&self.place_of(&songs)) {
            self.ask_list(Menu { up, ..Menu::new(at, About::Several, songs) });
        }
    }

    fn add_lists(&self, menu: &mut Menu) {
        // Songs in an iPod's folder are in no list of iTunes', and so in no playlist.
        let listed = |t: &Arc<Track>| t.more.is_some() || self.home_of(t).is_none();
        if menu.songs.iter().all(listed) {
            menu.add(Pick::AddTo, t("Add to playlist"), !menu.songs.is_empty());
        }
    }

    fn add_info(&self, menu: &mut Menu) {
        if !menu.songs.is_empty() && menu.songs.iter().all(|t| t.more.is_some()) {
            menu.add(Pick::Edit, t("Edit info…"), true);
        }
    }

    /// Instead of the menu that was there: which playlist?
    fn ask_list(&mut self, mut menu: Menu) {
        let place = self.place_of(&menu.songs);
        let lists = place.as_ref().map_or(&self.lists, |p| &self.ipods.iter().find(|(i, _)| i.root == *p).expect("it is there").0.playlists);
        menu.items.clear();
        menu.add(Pick::NewList, t("New playlist…"), true);
        menu.group(|m| lists.iter().filter(|l| self.is_free(&place, l)).for_each(|l| m.add(Pick::ToList(l.pid), l.name.clone(), true)));
        self.menu = Some(menu);
    }

    /// Where these songs are.
    pub(super) fn place_of(&self, songs: &[Arc<Track>]) -> Place {
        songs.first().map_or(self.place(), |t| self.home_of(t).map(|i| self.ipods[i].0.root.clone()))
    }

    /// The selected songs out of their playlist, or off the iPod after a question; or the selected playlist.
    pub(super) fn delete(&mut self, acts: &mut Vec<Act>) {
        let Some(row) = self.selected else { return };
        match (&self.view, &self.rows) {
            (View::Playlist(key), Rows::Songs(songs)) if row < songs.len() => {
                let list = self.list(key).filter(|l| self.is_free(&self.place(), l)).map(|l| (l.pid, l.name.clone()));
                if let Some(list) = list {
                    let songs = self.chosen_songs().into_iter().zip(self.whiches(&self.chosen_rows())).collect();
                    self.take_out(list, songs, acts);
                }
            }
            (View::Playlists, Rows::Groups(groups)) => {
                if let Some(list) = groups.get(row).and_then(|g| self.list_name(&g.key)) {
                    self.ask_delete(self.place(), list);
                }
            }
            (_, Rows::Photos(_)) => self.delete_photos(),
            (_, Rows::Songs(_)) => self.ask_delete_songs(self.chosen_songs()),
            (_, Rows::Groups(groups)) => self.ask_delete_songs(groups.get(row).map_or(vec![], |g| self.songs_in(&self.inside(&g.key)))),
            _ => {}
        }
    }

    /// The selected songs of a playlist.
    fn take_out(&mut self, list: ListName, songs: Vec<(Arc<Track>, usize)>, acts: &mut Vec<Act>) {
        if self.may_change(&self.place()) {
            acts.push(Act::Change(self.place(), Change::Remove(list, songs)));
            // What comes to be at their place is selected then, not the same song elsewhere in the list.
            self.choose(self.chosen_rows().first().copied());
            self.taken = true;
        }
    }

    /// The name of the selected playlist, or what the iPod says of the selected song.
    pub(super) fn edit(&mut self) {
        let Some(row) = self.selected.filter(|i| *i < self.rows.len()) else { return };
        match &self.rows {
            Rows::Songs(_) => self.ask_info(self.chosen_songs()),
            Rows::Groups(groups) if self.view == View::Playlists => {
                if let Some(list) = groups.get(row).and_then(|g| self.list_name(&g.key)) {
                    self.ask_name(self.place(), list);
                }
            }
            Rows::Groups(_) => self.ask_info(self.selected_songs()),
            _ => {}
        }
    }

    /// Is there anything that [`Ui::edit`] could ask about?
    pub(super) fn can_edit(&self) -> bool {
        match (&self.view, &self.rows) {
            (View::Playlists, Rows::Groups(groups)) => self.selected.and_then(|i| groups.get(i)).is_some_and(|g| self.list_name(&g.key).is_some()),
            _ => self.selected_songs().iter().any(|t| t.more.is_some()),
        }
    }

    /// Is there anything that [`Ui::delete`] could take away?
    pub(super) fn can_delete(&self) -> bool {
        match &self.view {
            View::Photos => self.selected.is_some() && self.keeps_photos().is_none(),
            View::Playlist(key) => self.selected.is_some() && self.list(key).is_some_and(|l| self.is_free(&self.place(), l)),
            _ => self.can_edit(),
        }
    }

    /// The selected songs, or those of the selected album or artist.
    fn selected_songs(&self) -> Vec<Arc<Track>> {
        match (&self.rows, self.selected) {
            (Rows::Songs(songs), Some(row)) if row < songs.len() => self.chosen_songs(),
            (Rows::Groups(groups), Some(row)) if self.view != View::Playlists => groups.get(row).map_or(vec![], |g| self.songs_in(&self.inside(&g.key))),
            _ => vec![],
        }
    }

    fn list_name(&self, key: &str) -> Option<ListName> {
        self.list(key).filter(|l| l.pid != 0).map(|l| (l.pid, l.name.clone()))
    }

    fn change(&mut self, place: Place, change: Change, acts: &mut Vec<Act>) {
        if self.may_change(&place) {
            acts.push(Act::Change(place, change));
        }
    }

    /// Where one song can be found, and the iPod it can go to.
    fn add_places(&self, menu: &mut Menu) {
        let track = menu.songs[0].clone();
        let shelf = self.home_of(&track).map_or(&self.here, |i| &self.ipods[i].1);
        let there = |view: View, same: &dyn Fn(&Track) -> bool| (self.view != view || self.home_of(&track) != self.on) && shelf.tracks.iter().any(|t| same(t));
        menu.group(|m| {
            if matches!(m.about, About::Playing) && shelf.tracks.iter().any(|t| t.path == track.path) {
                m.add(Pick::InList, t("Show in the list"), true);
            }
            let (album, artist) = (album_key(&track), fold(&track.album_artist));
            if !track.album.is_empty() && there(View::Album(album.clone()), &|t| album_key(t) == album) {
                m.add(Pick::Album, t("Go to album"), true);
            }
            if !artist.is_empty() && there(View::Artist(artist.clone()), &|t| fold(&t.album_artist) == artist) {
                m.add(Pick::Artist, t("Go to artist"), true);
            }
        });
        menu.group(|m| {
            self.add_info(m);
            self.add_copy(m);
            m.add(Pick::Reveal, t("Show in folder"), !track.gone);
        });
    }

    fn add_copy(&self, menu: &mut Menu) {
        if let Some(i) = menu.songs.first().and_then(|t| self.home_of(t)) {
            let folder = self.folders.first().map_or(Path::new(""), PathBuf::as_path);
            let offer = self.offer(&self.ipods[i].0, Some(folder), menu.songs.clone(), self.list_of(&menu.about));
            if offer.there > 0 && !offer.is_any() {
                menu.add(Pick::Fetch, t("On this computer already"), false);
            } else {
                menu.add(Pick::Fetch, t("Copy to this computer…"), menu.songs.iter().any(|t| !t.gone));
            }
            return;
        }
        let Some(ipod) = self.takes_songs().filter(|_| self.place_of(&menu.songs).is_none()) else { return };
        let nothing_new = || {
            let offer = self.offer(ipod, None, menu.songs.clone(), self.list_of(&menu.about));
            !offer.is_any() && offer.cannot == 0
        };
        if !menu.songs.is_empty() && nothing_new() {
            menu.add(Pick::Copy, say!("On “{}” already", ipod.name), false);
        } else {
            menu.add(Pick::Copy, say!("Copy to “{}”…", ipod.name), !menu.songs.is_empty());
        }
    }

    /// The playlist it is about, if this is a list of playlists.
    fn list_of<'a>(&self, about: &'a About) -> Option<&'a str> {
        if let About::Group(key) = about && self.view == View::Playlists { Some(key) } else { None }
    }

    /// The iPod that a song is on.
    pub(super) fn home_of(&self, track: &Track) -> Option<usize> {
        self.ipods.iter().position(|(i, _)| track.path.starts_with(&i.root))
    }

    /// How high an item is, a line between two, and the edge.
    fn menu_sizes(&self) -> (f32, f32, f32) {
        let (item, gap, edge) = if self.look.is_classic() { (20.0, 8.0, 3.0) } else { (ITEM, GAP, EDGE) };
        ((item * self.scale).round(), (gap * self.scale).round(), (edge * self.scale).round())
    }

    /// The first item that can be chosen is under the hand of who came by a key.
    pub(super) fn first_item(&mut self) {
        self.hover = Hit::None;
        self.walk(1);
    }

    /// All of it, and each item, the line above it not included. If there are more than fit, those that aren't seen
    /// have no size.
    pub(super) fn menu_places(&self, menu: &Menu) -> (Rect, Vec<Rect>) {
        let s = |v: f32| (v * self.scale).round();
        let gaps = menu.items.iter().filter(|i| i.line).count();
        let (room, near) = (self.size, s(8.0));
        let (item, gap, edge) = self.menu_sizes();
        let (w, h) = (s(menu.wide), item * menu.items.len() as f32 + gap * gaps as f32 + 2.0 * edge);
        let h = h.min(room.1 - 2.0 * near);
        let x = menu.at.0.min(room.0 - w - near).max(if menu.top.is_some() { 0.0 } else { near });
        // Above the mouse if there is no room under it.
        let y = if menu.at.1 + h + near <= room.1 && !menu.up { menu.at.1 } else { menu.at.1 - h }.min(room.1 - h - near).max(near);
        let all = Rect::new(x.round(), y.round(), w, h);
        let mut top = all.y + edge;
        let items = menu.items.iter().enumerate().map(|(i, one)| {
            if i < menu.first {
                return Rect::default();
            }
            top += item + if one.line && i > menu.first { gap } else { 0.0 };
            let r = Rect::new(all.x + edge, top - item, w - 2.0 * edge, item);
            if r.bottom() <= all.bottom() - edge + 0.5 { r } else { Rect::default() }
        });
        let items = items.collect();
        (all, items)
    }

    /// Up is positive.
    pub(super) fn scroll_menu(&mut self, steps: f32) {
        let Some(mut menu) = self.menu.take() else { return };
        for _ in 0..(steps.abs() * 2.0).ceil() as usize {
            let last = self.menu_places(&menu).1.last().is_some_and(|r| r.w > 0.0);
            menu.first = if steps > 0.0 { menu.first.saturating_sub(1) } else { menu.first + !last as usize };
        }
        self.menu = Some(menu);
        self.hover = self.hit(self.mouse);
    }

    #[cfg(test)]
    pub(super) fn menu_texts(&self) -> Vec<String> {
        self.menu.iter().flat_map(|m| &m.items).map(|i| format!("{}{}", if i.on { "" } else { "-" }, i.text)).collect()
    }

    /// None if the mouse is beside it.
    pub(super) fn menu_hit(&self, menu: &Menu, p: (f32, f32)) -> Option<Hit> {
        let (all, items) = self.menu_places(menu);
        let item = items.iter().zip(&menu.items).position(|(r, i)| i.on && r.has(p));
        all.has(p).then(|| item.map_or(Hit::MenuEdge, |i| Hit::Menu(i as u16)))
    }

    /// A click while it is open: on an item, or beside it, which only closes it.
    pub(super) fn click_menu(&mut self, p: (f32, f32), acts: &mut Vec<Act>) {
        match self.hit(p) {
            Hit::Menu(i) => self.pick(i as usize, acts),
            Hit::MenuEdge => {}
            _ => self.menu = None,
        }
        self.hover = self.hit(p);
    }

    pub(super) fn menu_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        match key {
            Key::Up => self.walk(-1),
            Key::Down => self.walk(1),
            Key::Enter | Key::Space => {
                if let Hit::Menu(i) = self.hover {
                    self.pick(i as usize, acts);
                    self.hover = Hit::None;
                    self.walk(1); // if it is another one now
                }
            }
            Key::Left if self.menu.as_ref().is_some_and(|m| m.top.is_some()) => self.turn_top(-1),
            Key::Right => self.turn_top(1),
            Key::Escape | Key::Backspace | Key::Left | Key::Menu => drop(self.close_menu()),
            _ => {}
        }
    }

    /// To the next item that can be chosen, and around.
    fn walk(&mut self, by: isize) {
        let Some(menu) = &self.menu else { return };
        let n = menu.items.len() as isize;
        let from = if let Hit::Menu(i) = self.hover { i as isize } else if by > 0 { -1 } else { n };
        let next = (1..=n).map(|d| (from + by * d).rem_euclid(n)).find(|i| menu.items[*i as usize].on);
        self.hover = next.map_or(Hit::None, |i| Hit::Menu(i as u16));
        let (Some(i), Some(mut menu)) = (next, self.menu.take()) else { return };
        let i = i as usize;
        menu.first = menu.first.min(i);
        while self.menu_places(&menu).1[i].w == 0.0 && menu.first < i {
            menu.first += 1;
        }
        self.menu = Some(menu);
    }

    fn pick(&mut self, i: usize, acts: &mut Vec<Act>) {
        let Some(menu) = self.menu.take() else { return };
        let Some(item) = menu.items.get(i).filter(|i| i.on) else { return };
        if item.pick == Pick::AddTo {
            if self.may_change(&self.place_of(&menu.songs)) {
                self.ask_list(menu);
            }
            return;
        }
        if let Pick::ToList(pid) = item.pick {
            let change = Change::Add((pid, item.text.clone()), menu.songs.clone());
            return self.change(self.place_of(&menu.songs), change, acts);
        }
        let mut songs = menu.songs;
        if matches!(menu.about, About::Several | About::Nothing) && matches!(item.pick, Pick::Play | Pick::Shuffle | Pick::PlayNext | Pick::Queue) {
            songs.retain(|t| !t.gone);
        }
        match (item.pick, menu.about) {
            (Pick::Click(hit), _) => self.click(hit, self.mouse, false, acts),
            (Pick::Press(key), _) => self.key(key, acts),
            (Pick::Page(page), _) => {
                self.open_prefs();
                self.prefs = Some(page);
            }
            (Pick::Exit, _) => acts.push(Act::Close),
            (Pick::WordsAgain, _) => {
                self.no_words();
                acts.push(Act::Words(true));
            }
            (Pick::WordsOthers, _) => acts.push(Act::WordsOthers),
            (Pick::Words(i), _) => self.other_words(i, acts),
            (Pick::WordsOn, _) => {
                self.online = !self.online;
                acts.push(Act::Online);
            }
            (Pick::MoreFiles, _) => self.choose_more(false, acts),
            (Pick::MoreFolder, _) => self.choose_more(true, acts),
            (Pick::Large, _) => self.open_viewer(self.selected.unwrap_or(0)),
            (Pick::DeletePhotos, _) => self.delete_photos(),
            (Pick::NewSmart, _) => self.ask_rules(None),
            (Pick::Usual(i), _) => self.usual_list(i, acts),
            (Pick::Rules, About::Group(key)) if let Some((pid, _)) = self.list_name(&key) => self.ask_rules(Some(pid)),
            (Pick::Refresh, About::Group(key)) if let Some((pid, _)) = self.list_name(&key) => self.refresh_list(pid, acts),
            (Pick::AllOrAny(_) | Pick::Sort(_) | Pick::Field(..) | Pick::Is(..), _) => self.picked_rule(item.pick),
            (Pick::NewList, _) => self.ask_new_list(self.place_of(&songs), songs),
            (Pick::Remove, _) => {
                if let View::Playlist(key) = &self.view && let Some(list) = self.list_name(key) {
                    self.take_out(list, songs.into_iter().zip(menu.whiches).collect(), acts);
                }
            }
            (Pick::Rename, About::Group(key)) if let Some(list) = self.list_name(&key) => self.ask_name(self.place(), list),
            (Pick::Picture, About::Group(key)) if let Some(list) = self.list_name(&key) => self.ask_picture(self.place(), list),
            (Pick::Delete, About::Group(key)) if let Some(list) = self.list_name(&key) => self.ask_delete(self.place(), list),
            // Those without a file as well.
            (Pick::Edit, About::Group(key)) => self.ask_info(self.songs_in(&self.inside(&key))),
            (Pick::Edit, _) => self.ask_info(songs),
            (Pick::Open, About::Ipod(root)) => {
                if let Some(i) = self.ipods.iter().position(|(i, _)| i.root == root) {
                    self.show_ipod(i);
                }
            }
            (Pick::Eject, About::Ipod(root)) => self.eject(root, acts),
            (Pick::Open, About::Group(key)) => {
                if let Rows::Groups(groups) = &self.rows && let Some(i) = groups.iter().position(|g| g.key == key) {
                    self.open(i, acts);
                }
            }
            // The list goes on after it, as with a double click.
            (Pick::Play, About::Song(row)) => {
                let Rows::Songs(rows) = &self.rows else { return };
                let same = |t: &Arc<Track>| t.path == songs[0].path;
                match Some(row).filter(|i| rows.get(*i).is_some_and(same)).or(rows.iter().position(same)) {
                    Some(i) => self.play(i, acts),
                    None => acts.push(Act::Play(songs, 0)),
                }
            }
            (Pick::Play, _) => acts.push(Act::Play(songs, 0)),
            (Pick::Shuffle, _) => acts.push(Act::PlayShuffled(songs)),
            (Pick::PlayNext, _) => acts.push(Act::Queue(songs, true)),
            (Pick::Queue, _) => acts.push(Act::Queue(songs, false)),
            (Pick::AddFolder, _) => acts.push(Act::Folder),
            (Pick::LeaveOut(i), _) => acts.extend(self.folders.get(i).cloned().map(Act::LeaveOut)),
            (Pick::InList, _) => {
                // The list that is shown may have it.
                let at = if let Rows::Songs(rows) = &self.rows { rows.iter().position(|t| t.path == songs[0].path) } else { None };
                match at.filter(|_| !self.hides_page()) {
                    Some(i) => {
                        self.choose(Some(i));
                        self.bring_up(i);
                    }
                    None => self.go_to(&songs[0], View::Songs),
                }
            }
            (Pick::Lyrics, _) if !self.has_stage() => self.open_stage(acts),
            (Pick::Lyrics, _) => {}
            (Pick::Album, _) => self.go_to(&songs[0], View::Album(album_key(&songs[0]))),
            (Pick::Artist, _) => self.go_to(&songs[0], View::Artist(fold(&songs[0].album_artist))),
            (Pick::Fetch, About::Ipod(root)) => self.fetch_all(&root),
            (Pick::Fetch, about) => self.fetch(songs, self.list_of(&about).map(String::from).as_deref()),
            (Pick::Copy, about) => self.ask_for(songs, self.list_of(&about).map(String::from).as_deref()),
            // Those without a file as well.
            (Pick::DeleteSongs, About::Group(key)) => self.ask_delete_songs(self.songs_in(&self.inside(&key))),
            (Pick::DeleteSongs, _) => self.ask_delete_songs(songs),
            (Pick::Reveal, _) => acts.push(Act::Reveal(songs[0].path.clone())),
            (Pick::Open | Pick::Eject | Pick::Rename | Pick::Picture | Pick::Delete | Pick::AddTo | Pick::ToList(_) | Pick::Rules | Pick::Refresh, _) => {}
        }
    }

    /// To the artist or the album of the playing song.
    pub(super) fn go_to_playing(&mut self, album: bool) {
        let Some(track) = self.now.track.clone() else { return };
        let view = if album { View::Album(album_key(&track)) } else { View::Artist(fold(&track.album_artist)) };
        let shelf = self.home_of(&track).map_or(&self.here, |i| &self.ipods[i].1);
        if shelf.tracks.iter().any(|t| if album { album_key(t) == album_key(&track) } else { fold(&t.album_artist) == fold(&track.album_artist) }) {
            self.go_to(&track, view);
        } else {
            self.say(say!("“{}” isn't in the library any more", if album { &track.album } else { &track.artist }));
        }
    }

    fn go_to(&mut self, track: &Track, view: View) {
        self.on = self.home_of(track);
        self.query.clear();
        self.typing = false;
        self.turn(view);
        if let Rows::Songs(songs) = &self.rows && let Some(i) = songs.iter().position(|t| t.path == track.path) {
            self.choose(Some(i));
            self.bring_up(i);
            self.scroll = self.target;
        }
    }

    pub(super) fn paint_menu(&self, c: &mut Canvas) {
        let Some(menu) = &self.menu else { return };
        let (s, (all, items)) = (self.scale, self.menu_places(menu));
        let k = self.motion.at(Thing::Menu, 1.0);
        c.veiled(all.inset(-13.0 * s, -13.0 * s), k, -6.0 * (1.0 - k) * s, |c| self.paint_items(c, menu, all, &items));
    }

    fn paint_old_item(&self, c: &mut Canvas, item: &Item, r: Rect, lit: bool) {
        let (s, font) = (self.scale, self.font(13.0, Weight::Regular));
        if lit {
            c.fill(r, self.look.accent);
        }
        let color = if lit { self.look.on_accent } else { self.look.text };
        let (text, key) = item.text.split_once('\t').unwrap_or((&item.text, ""));
        let inner = Rect::new(r.x + 20.0 * s, r.y, r.w - 32.0 * s, r.h);
        let wide = if key.is_empty() { 0.0 } else { self.label(c, font, key, inner, color, Align::Right, !item.on) + 8.0 * s };
        self.label(c, font, text, Rect::new(inner.x, inner.y, inner.w - wide, inner.h), color, Align::Left, !item.on);
        if item.now {
            c.sign(Icon::Tick, Rect::new(r.x + 3.0 * s, r.y, 14.0 * s, r.h), 11.0 * s, color);
        }
        if item.pick == Pick::AddTo {
            c.sign(Icon::More, Rect::new(r.right() - 16.0 * s, r.y, 14.0 * s, r.h), 9.0 * s, color);
        }
    }

    fn paint_items(&self, c: &mut Canvas, menu: &Menu, all: Rect, items: &[Rect]) {
        let s = self.scale;
        self.paint_shadow(c, all, 9.0);
        self.floating(c, all, 9.0, self.look.menu, self.look.edge);
        if items.iter().any(|r| r.w == 0.0) {
            // Where in all of them this is.
            let (n, seen) = (items.len() as f32, items.iter().filter(|r| r.w > 0.0).count() as f32);
            let line = all.inset(0.0, 9.0 * s);
            c.round(Rect::new(all.right() - 5.0 * s, line.y + line.h * menu.first as f32 / n, 3.0 * s, line.h * seen / n), 1.5 * s, self.look.thumb);
        }
        for (i, (item, r)) in menu.items.iter().zip(items.iter().copied()).enumerate().filter(|(_, (_, r))| r.w > 0.0) {
            if item.line && i > menu.first && self.look.is_classic() {
                self.rule(c, r.x + s, r.y - 5.0 * s, r.w - 2.0 * s);
            } else if item.line && i > menu.first {
                c.fill(Rect::new(r.x + 6.0 * s, (r.y - GAP * s / 2.0).round(), r.w - 12.0 * s, s.round().max(1.0)), self.look.edge);
            }
            let lit = self.hover == Hit::Menu(i as u16);
            if self.look.is_classic() {
                self.paint_old_item(c, item, r, lit);
                continue;
            }
            if lit {
                if self.look.is_cyber() {
                    c.fill(r, self.look.hover);
                    c.fill(Rect::new(r.x, r.y, (2.0 * s).round(), r.h), self.look.accent);
                } else {
                    c.round(r, 6.0 * s, self.look.accent.alpha(0.34));
                }
            }
            let color = if !item.on { self.look.faint.alpha(0.7) } else { self.look.text };
            c.text(self.font(14.0, Weight::Regular), &item.text, Rect::new(r.x + 12.0 * s, r.y, r.w - 24.0 * s, r.h), color, Align::Left);
            if item.now {
                let r = Rect::new(r.right() - 16.0 * s, r.y + (r.h - 6.0 * s) / 2.0, 6.0 * s, 6.0 * s);
                c.round(r, r.h / 2.0, self.look.bright);
            }
            if item.pick == Pick::AddTo {
                c.icon(Icon::More, Rect::new(r.right() - 26.0 * s, r.y, 20.0 * s, r.h), 11.0 * s, if item.on { self.look.subtle } else { color });
            }
        }
    }
}

#[cfg(test)]
mod tests;
