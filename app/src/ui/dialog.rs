//! What is asked in the middle of the window: a playlist's name, whether to delete one, and what an iPod says of its
//! songs. (What is to be copied is asked elsewhere: that is about the list behind it.)

use super::field::{Field, Go};
use super::rules::{RuleSpots, Rules};
use super::*;
use crate::library::More;

pub(super) enum What {
    NewList(Vec<Arc<Track>>),
    Rename(ListName),
    Delete(ListName),
    Edit(Vec<Arc<Track>>),
    DeleteSongs(Vec<Arc<Track>>),
    AddFolders(Vec<PathBuf>),
    /// A new one or one that is known: `rules` says which.
    Smart,
}

pub(super) struct Line {
    name: &'static str,
    pub field: Field,
    /// As it was; None if it isn't the same for all the songs.
    was: Option<String>,
    /// Several of these are beside each other.
    short: bool,
}

impl Line {
    fn new(name: &'static str, was: Option<String>, most: usize) -> Line {
        let short = most < 10;
        Line { name, field: Field::new(was.as_deref().unwrap_or_default(), most, short), was, short }
    }

    pub fn with(name: &'static str, was: &str, most: usize, digits: bool) -> Line {
        Line { name, field: Field::new(was, most, digits), was: Some(was.into()), short: digits }
    }

    /// What it is now, if that is something else.
    fn changed(&self) -> Option<String> {
        let now = self.field.text().trim().to_string();
        let was = self.was.as_deref().unwrap_or_default();
        (now != was).then_some(now)
    }
}

pub(super) struct Dialog {
    place: Place,
    what: What,
    pub title: String,
    pub note: String,
    /// It is a warning.
    warns: bool,
    pub lines: Vec<Line>,
    /// Of a smart playlist.
    pub rules: Option<Box<Rules>>,
    /// 0 to 5, and as it was; None if the songs differ.
    stars: Option<[Option<u8>; 2]>,
    /// The line that is written to; after them come the stars.
    pub focus: usize,
    button: &'static str,
    /// Songs that would be lost: they can be copied to this computer first.
    only_there: Vec<Arc<Track>>,
    /// Enter is for "Cancel": what can't be undone isn't to happen by a key too many.
    careful: bool,
}

pub(super) struct Spots {
    pub all: Rect,
    /// The name beside it, and the field.
    pub lines: Vec<(Rect, Rect)>,
    pub stars: Option<[Rect; 5]>,
    pub cancel: Rect,
    pub go: Rect,
    pub other: Option<Rect>,
    pub rules: Option<RuleSpots>,
}

impl Dialog {
    pub fn new(place: Place, what: What, title: impl Into<String>, button: &'static str) -> Dialog {
        Dialog { place, what, title: title.into(), note: String::new(), warns: false, lines: vec![], rules: None, stars: None, focus: 0, button, only_there: vec![], careful: false }
    }

    fn for_songs(root: PathBuf, songs: Vec<Arc<Track>>) -> Dialog {
        let same = |of: &dyn Fn(&Track, &More) -> String| {
            let mut all = songs.iter().map(|t| of(t, t.more.as_deref().unwrap_or(&More::default())));
            let first = all.next()?;
            all.all(|t| t == first).then_some(first)
        };
        let number = |n: u32| if n == 0 { String::new() } else { n.to_string() };
        let one = songs.len() == 1;
        let all = [
            ("Title", same(&|t, _| t.title.clone()), 255),
            ("Artist", same(&|t, _| t.artist.clone()), 255),
            ("Album", same(&|t, _| t.album.clone()), 255),
            ("Album artist", same(&|_, m| m.album_artist.clone()), 255),
            ("Genre", same(&|_, m| m.genre.clone()), 255),
            ("Composer", same(&|_, m| m.composer.clone()), 255),
            ("Year", same(&|_, m| number(m.year)), 4),
            ("Track", same(&|_, m| number(m.track)), 3),
            ("Disc", same(&|_, m| number(m.disc)), 3),
        ];
        // Several songs have neither the title nor the place on the album in common.
        let lines: Vec<_> = all.into_iter().filter(|l| one || !matches!(l.0, "Title" | "Track")).map(|(name, was, most)| Line::new(name, was, most)).collect();
        let stars = same(&|_, m| m.stars.to_string()).and_then(|s| s.parse().ok());
        let title = if one { "Edit info".into() } else { format!("Edit info of {}", count(songs.len(), "song")) };
        let note = if one { String::new() } else { "What you leave alone stays as it is.".into() };
        Dialog { note, lines, stars: Some([stars, stars]), ..Dialog::new(Some(root), What::Edit(songs), title, "Save") }
    }

    /// The button does something.
    fn is_ready(&self) -> bool {
        match &self.what {
            What::NewList(_) | What::Rename(_) => !self.lines[0].field.text().trim().is_empty(),
            What::Delete(_) | What::DeleteSongs(_) | What::AddFolders(_) => true,
            What::Smart => self.rules.as_ref().map(|r| r.now(&self.lines)).is_some_and(|s| !s.name.is_empty() && s.rules.iter().all(|r| r.is_good())),
            // A song without a title couldn't be found on the iPod.
            What::Edit(_) => self.lines[0].name != "Title" || !self.lines[0].field.text().trim().is_empty(),
        }
    }

    /// What is to be done; None if all is as it was.
    fn change(self) -> Option<Change> {
        let name = self.lines.first().map(|l| l.field.text().trim().to_string()).unwrap_or_default();
        match self.what {
            What::NewList(songs) => Some(Change::NewList(name, songs)),
            What::Rename(from) => (from.1 != name).then_some(Change::Rename(from, name)),
            What::Delete(which) => Some(Change::Delete(which)),
            What::DeleteSongs(songs) => Some(Change::DeleteSongs(songs)),
            What::AddFolders(_) => None,
            What::Smart => self.rules.and_then(|r| r.change(&self.lines)),
            What::Edit(songs) => {
                let of = |name: &str| self.lines.iter().find(|l| l.name == name).and_then(Line::changed);
                let number = |name: &str| of(name).map(|n| n.parse().unwrap_or(0));
                let stars = self.stars.and_then(|[now, was]| now.filter(|_| now != was));
                let edit = Edit {
                    title: of("Title"), artist: of("Artist"), album: of("Album"), album_artist: of("Album artist"), genre: of("Genre"), composer: of("Composer"),
                    year: number("Year"), track: number("Track"), disc: number("Disc"), stars,
                };
                (edit != Edit::default()).then_some(Change::Edit(songs, edit))
            }
        }
    }

    /// To another line, all of it selected.
    fn turn_to(&mut self, i: usize) {
        if let Some(line) = self.lines.get_mut(self.focus) {
            line.field.none();
        }
        self.focus = i;
        if let Some(line) = self.lines.get_mut(i) {
            line.field.all();
        }
    }

    fn walk(&mut self, by: isize) {
        let n = self.lines.len() + self.stars.is_some() as usize;
        if n > 1 {
            self.turn_to((self.focus as isize + by).rem_euclid(n as isize) as usize);
        }
    }

    /// The same star again: none.
    fn give(&mut self, n: u8) {
        if let Some([now, _]) = &mut self.stars {
            *now = Some(if *now == Some(n) { 0 } else { n });
        }
    }

    fn write(&mut self, text: &str) {
        match self.lines.get_mut(self.focus) {
            Some(line) => line.field.write(text),
            None => {
                if let (Some([now, _]), Ok(n @ 0..=5)) = (&mut self.stars, text.parse()) {
                    *now = Some(n);
                }
            }
        }
    }
}

impl Ui {
    // ---- opening one ----

    /// Is there anything in the way of changing it now? Then that is said.
    pub(super) fn may_change(&mut self, place: &Place) -> bool {
        let Some(root) = place else { return true };
        let ipod = self.ipods.iter().find(|(i, _)| i.root == *root).map(|(i, _)| i);
        let why = match ipod {
            None => Some("The iPod isn't there any more".into()),
            Some(ipod) => self.is_copied(root).or(ipod.refuses.clone()),
        };
        why.map(|w| self.say(w)).is_none()
    }

    /// A new playlist, with these songs.
    pub(super) fn ask_new_list(&mut self, place: Place, songs: Vec<Arc<Track>>) {
        if self.may_change(&place) {
            let note = match &songs[..] {
                [] => String::new(),
                [one] => format!("“{}” goes into it.", one.title),
                all => format!("{} go into it.", count(all.len(), "song")),
            };
            // That of an album or an artist is a good beginning.
            let common = |of: &dyn Fn(&Track) -> &str| songs.get(1).map(|_| of(&songs[0])).filter(|name| songs.iter().all(|t| of(t) == *name)).unwrap_or_default().to_string();
            let name = Some(common(&|t| &t.album)).filter(|n| !n.is_empty()).unwrap_or_else(|| common(&|t| &t.album_artist));
            let lines = vec![Line::new("", Some(name), 255)];
            self.dialog = Some(Dialog { note, lines, ..Dialog::new(place, What::NewList(songs), "New playlist", "Create") });
        }
    }

    pub(super) fn ask_name(&mut self, place: Place, list: ListName) {
        if self.may_change(&place) {
            let lines = vec![Line::new("", Some(list.1.clone()), 255)];
            self.dialog = Some(Dialog { lines, ..Dialog::new(place, What::Rename(list), "Rename playlist", "Rename") });
        }
    }

    /// Folders that songs were dragged from: are they to be music folders?
    pub(super) fn ask_folders(&mut self, folders: Vec<PathBuf>) {
        let (title, note) = match &folders[..] {
            [one] => (format!("Add the folder “{}”?", Ui::folder_name(one)), "All music in it comes into the library. No file is moved."),
            all => (format!("Add {}?", count(all.len(), "folder")), "All music in them comes into the library. No file is moved."),
        };
        self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(None, What::AddFolders(folders), title, "Add") });
    }

    pub(super) fn ask_delete(&mut self, place: Place, list: ListName) {
        if self.may_change(&place) {
            let title = format!("Delete the playlist “{}”?", list.1);
            let note = if place.is_some() { "Its songs stay on the iPod." } else { "Its songs stay where they are." };
            self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(place, What::Delete(list), title, "Delete") });
        }
    }

    /// Off the iPod: songs of this computer, and files in the iPod's folder, are not for us to delete.
    pub(super) fn ask_delete_songs(&mut self, songs: Vec<Arc<Track>>) {
        let songs: Vec<_> = songs.into_iter().filter(|t| t.more.is_some()).collect();
        let Some(root) = songs.first().and_then(|t| self.home_of(t)).map(|i| self.ipods[i].0.root.clone()) else { return };
        if !self.may_change(&Some(root.clone())) {
            return;
        }
        let elsewhere: Vec<_> = {
            let mut here = self.stand_ins();
            let mut all: Vec<_> = songs.iter().collect();
            all.sort_by_key(|t| t.gone);
            all.into_iter().filter(|t| here(t).is_none()).collect()
        };
        // One whose file is missing there is no loss.
        let only_there: Vec<_> = elsewhere.iter().filter(|t| !t.gone).map(|t| Arc::clone(t)).collect();
        let lost = only_there.len();
        let title = if let [one] = &songs[..] { format!("Delete “{}”?", one.title) } else { format!("Delete {}?", count(songs.len(), "song")) };
        let note = match (songs.len(), lost, elsewhere.len()) {
            (1, 0, 0) => "From the iPod; it stays on this computer.".into(),
            (1, 0, _) => "From the iPod; its file is missing there anyway.".into(),
            (1, ..) => "It wasn't found on this computer: it will be gone for good.".into(),
            (_, 0, 0) => "From the iPod; they stay on this computer.".into(),
            (all, 0, n) if n == all => "From the iPod; their files are missing there anyway.".into(),
            (_, 0, n) => format!("{n} {} no file there; the others stay on this computer.", if n == 1 { "has" } else { "have" }),
            (all, n, _) if n == all => "They weren't found on this computer: they'll be gone for good.".into(),
            (_, 1, _) => "One wasn't found on this computer: it will be gone for good.".into(),
            (_, n, _) => format!("{n} weren't found on this computer: they'll be gone for good."),
        };
        self.dialog = Some(Dialog { note, warns: lost > 0, careful: lost > 0, only_there, ..Dialog::new(Some(root), What::DeleteSongs(songs), title, "Delete") });
    }

    pub(super) fn ask_info(&mut self, songs: Vec<Arc<Track>>) {
        let songs: Vec<_> = songs.into_iter().filter(|t| t.more.is_some()).collect();
        let Some(root) = songs.first().and_then(|t| self.home_of(t)).map(|i| self.ipods[i].0.root.clone()) else { return };
        if self.may_change(&Some(root.clone())) {
            self.dialog = Some(Dialog::for_songs(root, songs));
        }
    }

    // ---- where things are ----

    fn spots(&self, d: &Dialog) -> Spots {
        if let Some(rules) = &d.rules {
            return self.rule_spots(rules);
        }
        let s = |v: f32| (v * self.scale).round();
        let songs = matches!(d.what, What::Edit(_));
        let (side, high, beside) = (s(20.0), s(30.0), if songs { s(100.0) } else { 0.0 });
        let top = s(if d.note.is_empty() { 54.0 } else { 78.0 });
        let rows = d.lines.iter().filter(|l| !l.short).count() + d.lines.iter().any(|l| l.short) as usize + d.stars.is_some() as usize;
        let (w, h) = (s(if songs { 480.0 } else { 430.0 }), top + s(35.0) * rows as f32 + s(62.0));
        let all = Rect::new(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), w, h);
        let (left, right) = (all.x + side, all.right() - side);
        let mut y = all.y + top;
        let mut x = left;
        let lines = d.lines.iter().enumerate().map(|(i, l)| {
            let first = i == 0 || !d.lines[i - 1].short;
            if !l.short {
                y += s(35.0);
                return (Rect::new(left, y - s(35.0), beside, high), Rect::new(left + beside, y - s(35.0), right - left - beside, high));
            }
            let name = if first { Rect::new(left, y, beside, high) } else { Rect::new(x + s(18.0), y, s(42.0), high) };
            x = name.right() + s(64.0);
            (name, Rect::new(name.right(), y, s(64.0), high))
        });
        let lines: Vec<_> = lines.collect();
        let y = lines.last().map_or(y, |(_, r)| r.bottom() + s(5.0));
        let stars = d.stars.map(|_| std::array::from_fn(|i| Rect::new(left + beside + i as f32 * s(28.0), y, s(28.0), high)));
        let bottom = all.bottom() - s(16.0) - s(32.0);
        let go = Rect::new(right - s(110.0), bottom, s(110.0), s(32.0));
        let other = (!d.only_there.is_empty()).then(|| Rect::new(left, bottom, s(150.0), s(32.0)));
        Spots { all, lines, stars, cancel: Rect::new(go.x - s(10.0) - s(96.0), bottom, s(96.0), s(32.0)), go, other, rules: None }
    }

    #[cfg(test)]
    pub(super) fn dialog_other(&self) -> Option<Rect> {
        self.spots(self.dialog.as_ref()?).other
    }

    /// None if the mouse is beside it.
    pub(super) fn dialog_hit(&self, d: &Dialog, p: (f32, f32)) -> Option<Hit> {
        let at = self.spots(d);
        let field = at.lines.iter().position(|(_, r)| r.has(p)).map(|i| Hit::Field(i as u8));
        let star = at.stars.iter().flatten().position(|r| r.has(p)).map(|i| Hit::Star(i as u8 + 1));
        at.all.has(p).then(|| match () {
            () if at.cancel.has(p) => Hit::Cancel,
            () if at.go.has(p) => Hit::Go,
            () if at.other.is_some_and(|r| r.has(p)) => Hit::Other,
            () => field.or(star).or_else(|| self.rule_hit(at.rules.as_ref()?, p)).unwrap_or(Hit::Question),
        })
    }

    // ---- the mouse and the keys ----

    pub(super) fn click_dialog(&mut self, p: (f32, f32), double: bool, acts: &mut Vec<Act>) {
        let hit = self.hit(p);
        let shift = self.shift;
        let Some(d) = &mut self.dialog else { return };
        match hit {
            Hit::Cancel => self.dialog = None,
            Hit::Go => self.finish(acts),
            Hit::Other => {
                let songs = std::mem::take(&mut d.only_there);
                self.dialog = None;
                self.fetch(songs, None);
            }
            Hit::Field(i) => {
                let i = i as usize;
                if d.focus != i {
                    d.turn_to(i);
                    // A number is written anew, not into: there is no room for more digits.
                    if d.lines[i].short {
                        self.hover = hit;
                        return;
                    }
                    d.lines[i].field.none();
                }
                self.held = hit;
                self.in_field(i, p, |f, x| if double { f.click_twice(x) } else { f.click(x, shift) });
            }
            Hit::Star(n) => {
                d.turn_to(d.lines.len());
                d.give(n);
            }
            Hit::AllOrAny | Hit::RuleSort | Hit::RuleAdd | Hit::RuleField(_) | Hit::RuleIs(_) | Hit::RuleOut(_) => self.click_rules(hit),
            // Beside it: nothing that was written is lost that way.
            Hit::None if d.lines.is_empty() => self.dialog = None,
            _ => {}
        }
        self.hover = self.hit(p);
    }

    fn in_field(&mut self, i: usize, p: (f32, f32), does: impl FnOnce(&mut Field, f32)) {
        let Some(mut d) = self.dialog.take() else { return };
        if let Some((_, r)) = self.spots(&d).lines.get(i) {
            does(&mut d.lines[i].field, p.0 - self.inner(*r).x);
        }
        self.dialog = Some(d);
    }

    /// Where a field's letters are.
    fn inner(&self, field: Rect) -> Rect {
        field.inset((9.0 * self.scale).round(), 0.0)
    }

    pub(super) fn drag_field(&mut self, i: usize, p: (f32, f32)) {
        self.in_field(i, p, |f, x| f.click(x, true));
    }

    pub(super) fn write(&mut self, text: &str) {
        if let Some(d) = &mut self.dialog {
            d.write(text);
        }
    }

    pub(super) fn dialog_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        self.key_of_dialog(key, acts);
        self.see_rule();
    }

    fn key_of_dialog(&mut self, key: Key, acts: &mut Vec<Act>) {
        let (shift, control) = (self.shift, self.control);
        let Some(d) = &mut self.dialog else { return };
        // A question alone: the keys go from one button to the other.
        if d.lines.is_empty() && matches!(key, Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down) {
            d.careful = !d.careful;
            return;
        }
        match key {
            Key::Enter if d.careful => return self.dialog = None,
            Key::Enter => return self.finish(acts),
            Key::Escape => return self.dialog = None,
            Key::Tab => return d.walk(if shift { -1 } else { 1 }),
            Key::Up => return d.walk(-1),
            Key::Down => return d.walk(1),
            Key::Space => return d.write(" "),
            _ => {}
        }
        let Some(Line { field, .. }) = d.lines.get_mut(d.focus) else {
            if let Some([now, _]) = &mut d.stars {
                let n = now.unwrap_or(0);
                *now = match key {
                    Key::Left => Some(n.saturating_sub(1)),
                    Key::Right => Some((n + 1).min(5)),
                    Key::Delete | Key::Backspace => Some(0),
                    _ => *now,
                };
            }
            return;
        };
        match key {
            Key::Left => field.go(Go::Left, shift, control),
            Key::Right => field.go(Go::Right, shift, control),
            Key::Home => field.go(Go::Home, shift, false),
            Key::End => field.go(Go::End, shift, false),
            Key::Backspace => field.erase(false, control),
            Key::Delete => field.erase(true, control),
            Key::All => field.all(),
            Key::Copy | Key::Cut => {
                let text = field.selected();
                if !text.is_empty() {
                    acts.push(Act::Clip(text));
                    if key == Key::Cut {
                        field.erase(false, false);
                    }
                }
            }
            _ => {}
        }
    }

    /// The button at the right.
    fn finish(&mut self, acts: &mut Vec<Act>) {
        let Some(d) = self.dialog.take_if(|d| d.is_ready()) else { return };
        if !self.may_change(&d.place) {
            self.dialog = Some(d);
            return;
        }
        if let What::AddFolders(folders) = d.what {
            return acts.push(Act::AddFolders(folders));
        }
        let place = d.place.clone();
        acts.extend(d.change().map(|c| Act::Change(place, c)));
    }

    /// The iPod it is about has gone.
    pub(super) fn check_dialog(&mut self) {
        let ipods = &self.ipods;
        self.dialog.take_if(|d| d.place.as_ref().is_some_and(|p| ipods.iter().all(|(i, _)| i.root != *p)));
    }

    // ---- the look ----

    pub(super) fn paint_dialog(&mut self, c: &mut Canvas) {
        let Some(mut d) = self.dialog.take() else { return };
        let (s, at) = (self.scale, self.spots(&d));
        let k = self.motion.at(Thing::Dialog, 1.0);
        c.fill(c.whole(), rgb(5, 8, 16).alpha(0.55 * k));
        c.veiled(at.all, k, 10.0 * (1.0 - k) * s, |c| self.paint_spots(c, &mut d, &at));
        self.dialog = Some(d);
    }

    fn paint_spots(&self, c: &mut Canvas, d: &mut Dialog, at: &Spots) {
        let s = self.scale;
        c.round(at.all, 12.0 * s, PANEL);
        c.outline(at.all, 12.0 * s, rgb(70, 82, 120));
        let line = |y: f32| Rect::new(at.all.x + 20.0 * s, at.all.y + y * s, at.all.w - 40.0 * s, 24.0 * s);
        c.text(self.font(17.0, Weight::Semibold), &d.title, line(15.0), TEXT, Align::Left);
        c.text(self.font(14.0, Weight::Regular), &d.note, line(42.0), if d.warns { WARN } else { SUBTLE }, Align::Left);
        let ready = d.is_ready();
        self.paint_rules(c, d, at);
        for (i, (l, (name, r))) in d.lines.iter_mut().zip(&at.lines).enumerate().filter(|(_, (_, (_, r)))| r.w > 0.0) {
            c.text(self.font(13.5, Weight::Regular), l.name, *name, SUBTLE, Align::Left);
            self.paint_field(c, l, *r, d.focus == i);
        }
        if let (Some(all), Some([now, _])) = (at.stars, d.stars) {
            let name = Rect::new(at.all.x + 20.0 * s, all[0].y, all[0].x - at.all.x - 20.0 * s, all[0].h);
            c.text(self.font(13.5, Weight::Regular), "Stars", name, SUBTLE, Align::Left);
            let over = if let Hit::Star(n) = self.hover { n } else { 0 };
            for (i, r) in all.iter().enumerate() {
                let color = if now.is_some_and(|n| i < n as usize) { BRIGHT } else if i < over as usize { rgb(96, 110, 150) } else { rgb(58, 67, 96) };
                c.icon(Icon::Star, Rect::new(r.x, r.y, 20.0 * s, r.h), 18.0 * s, color);
            }
            if d.focus == d.lines.len() {
                c.outline(Rect::new(all[0].x - 5.0 * s, all[0].y, all[4].x + 25.0 * s - all[0].x, all[0].h), 7.0 * s, ACCENT);
            }
            if now.is_none() {
                c.text(self.font(13.0, Weight::Regular), "different ones", Rect::new(all[4].right() + 6.0 * s, all[0].y, 120.0 * s, all[0].h), FAINT, Align::Left);
            }
        }
        self.button(c, at.cancel, None, "Cancel", Hit::Cancel, d.careful, false);
        self.button(c, at.go, None, d.button, Hit::Go, !d.careful, !ready);
        if let Some(r) = at.other {
            self.button(c, r, Some(Icon::Down), if d.only_there.len() == 1 { "Copy it first…" } else { "Copy them first…" }, Hit::Other, false, false);
        }
    }

    fn paint_field(&self, c: &mut Canvas, line: &mut Line, r: Rect, on: bool) {
        let s = self.scale;
        c.round(r, 7.0 * s, CARD);
        c.outline(r, 7.0 * s, if on { ACCENT } else { rgb(58, 68, 98) });
        let (inner, font, field) = (self.inner(r), self.font(14.0, Weight::Regular), &mut line.field);
        let text = field.text();
        if field.stops.is_empty() {
            field.stops = c.text.stops(font, &text);
        }
        field.bring_up(inner.w);
        if text.is_empty() && line.was.is_none() {
            c.text(font, if line.short { "–" } else { "different ones" }, inner, FAINT, Align::Left);
        }
        let place = |i: usize| inner.x + field.stops[i] - field.away;
        let all = std::mem::replace(&mut c.clip, inner.inset(-2.0 * s, 0.0));
        let ((a, b), caret) = (field.selection(), field.caret());
        if on && a < b {
            c.fill(Rect::new(place(a), r.y + 5.0 * s, place(b) - place(a), r.h - 10.0 * s), ACCENT.alpha(0.5));
        }
        c.text(font, &text, Rect::new(inner.x - field.away, r.y, field.stops[text.chars().count()] + 4.0, r.h), TEXT, Align::Left);
        if on {
            c.fill(Rect::new(place(caret).round(), r.y + 6.0 * s, s.round().max(1.0), r.h - 12.0 * s), BRIGHT);
        }
        c.clip = all;
    }
}

#[cfg(test)]
mod tests;
