//! What is asked in the middle of the window: a playlist's name, whether to delete one, and what an iPod says of its
//! songs. (What is to be copied is asked elsewhere: that is about the list behind it.)

use super::stage;
use super::choices::{ChoiceSpots, Choices};
use super::field::{Field, Go};
use super::pad::{self, Pad};
use super::pictures;
use super::rules::{RuleSpots, Rules};
use super::*;
use crate::doctor::Found;
use crate::library::More;
use crate::notes::{self, Note};
use crate::tidy::Fix;
use mixtape_core::pictures::Listed;
use std::borrow::Cow;

pub(super) enum What {
    NewList(Vec<Arc<Track>>),
    Rename(ListName),
    Delete(ListName),
    Edit(Vec<Arc<Track>>),
    DeleteSongs(Vec<Arc<Track>>),
    DeletePhotos(Vec<Listed>),
    /// Photos or videos that were let go here, for the iPod there.
    AddMore(PathBuf, Kind, Vec<PathBuf>),
    AddFolders(Vec<PathBuf>),
    /// Covers or lyrics for all songs of the iPod there.
    Renew(Kind),
    /// What the iPod is.
    Ask,
    /// The number of the application on Discord.
    Discord,
    /// Another key for phones.
    NewLink,
    /// The picture of a playlist: which list, and which one is chosen.
    Picture(ListName, Option<u32>),
    /// A new one or one that is known: `rules` says which.
    Smart,
    /// Something of [`crate::care`] goes on since then; and what comes back if it fails.
    Looking(Care, Instant, Option<Box<Dialog>>),
    Cure(Found),
    /// And the songs that it is about.
    Tidy(Vec<Fix>, Vec<mixtape_core::read::Track>),
    /// How old each of the lists is that can come back.
    Back([Option<i64>; 2]),
    Notes(Vec<Note>),
    /// One of them, or a new one; and all of them, to go back to.
    Note(Option<Note>, Vec<Note>),
    NoteOut(Note, Vec<Note>),
}

/// So long nobody sees that something goes on: a dialog that comes and goes at once is only a flash.
const SOON: Duration = Duration::from_millis(250);

pub(super) struct Line {
    /// In English; it is put into words when it is painted.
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
    pub place: Place,
    /// Which iPod a note is for: it may be another one by now.
    pub whose: Option<String>,
    pub what: What,
    pub title: String,
    pub note: String,
    /// It is a warning.
    pub warns: bool,
    pub lines: Vec<Line>,
    /// Of a smart playlist.
    pub rules: Option<Box<Rules>>,
    /// Of what was found, or what there is to choose from.
    pub choices: Option<Box<Choices>>,
    /// The text of a note; it comes after the lines.
    pub pad: Option<Box<Pad>>,
    /// 0 to 5, and as it was; None if the songs differ.
    pub(super) stars: Option<[Option<u8>; 2]>,
    /// The line that is written to; after them come the stars.
    pub focus: usize,
    pub button: Cow<'static, str>,
    /// Songs that would be lost: they can be copied to this computer first.
    pub only_there: Vec<Arc<Track>>,
    /// Enter is for "Cancel": what can't be undone isn't to happen by a key too many.
    pub careful: bool,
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
    pub choices: Option<ChoiceSpots>,
    pub pad: Option<Rect>,
}

impl Dialog {
    pub fn new(place: Place, what: What, title: impl Into<String>, button: &'static str) -> Dialog {
        Dialog { place, whose: None, what, title: title.into(), note: String::new(), warns: false, lines: vec![], rules: None, choices: None, pad: None, stars: None, focus: 0, button: button.into(), only_there: vec![], careful: false }
    }

    /// Only what takes long is explained in more than one line. About as many letters go into one.
    fn note_lines(&self) -> usize {
        if matches!(self.what, What::Renew(_) | What::Ask) { self.note.chars().count().div_ceil(60) } else { 1 }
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
        let title = if one { t("Edit info").into() } else { say!("Edit info of {}", count(songs.len(), if songs.iter().all(|t| t.film) { "video" } else { "song" })) };
        let note = if one { String::new() } else { t("What you leave alone stays as it is.").into() };
        Dialog { note, lines, stars: Some([stars, stars]), ..Dialog::new(Some(root), What::Edit(songs), title, t("Save")) }
    }

    /// The button does something.
    fn is_ready(&self) -> bool {
        match &self.what {
            What::NewList(_) | What::Rename(_) => !self.lines[0].field.text().trim().is_empty(),
            What::Delete(_) | What::DeleteSongs(_) | What::DeletePhotos(_) | What::AddMore(..) | What::AddFolders(_) | What::Renew(_) | What::Ask | What::NewLink | What::Picture(..) | What::Notes(_) | What::NoteOut(..) => true,
            // Its address has it in it, too; and it can be taken out.
            What::Discord => Some(self.lines[0].field.text().trim()).is_some_and(|t| t.is_empty() || t.contains(|c: char| c.is_ascii_digit())),
            What::Looking(..) => false,
            What::Cure(_) | What::Tidy(..) | What::Back(_) => self.choices.as_ref().is_some_and(|c| c.is_any()),
            What::Note(..) => !self.lines[0].field.text().trim().is_empty(),
            What::Smart => self.rules.as_ref().map(|r| r.now(&self.lines)).is_some_and(|s| !s.name.is_empty() && s.rules.iter().all(|r| r.is_good())),
            // A song without a title couldn't be found on the iPod.
            What::Edit(_) => self.lines[0].name != "Title" || !self.lines[0].field.text().trim().is_empty(),
        }
    }

    /// What is to be done; None if all is as it was.
    fn change(self) -> Option<Change> {
        if self.choices.is_some() {
            return self.chosen_change();
        }
        let name = self.lines.first().map(|l| l.field.text().trim().to_string()).unwrap_or_default();
        match self.what {
            What::NewList(songs) => Some(Change::NewList(name, songs)),
            What::Rename(from) => (from.1 != name).then_some(Change::Rename(from, name)),
            What::Delete(which) => Some(Change::Delete(which)),
            What::DeleteSongs(songs) => Some(Change::DeleteSongs(songs)),
            What::DeletePhotos(photos) => Some(Change::DeletePhotos(photos)),
            What::AddMore(..) | What::AddFolders(_) | What::Renew(_) | What::Ask | What::Discord | What::NewLink | What::Picture(..) | What::Looking(..) | What::Cure(_) | What::Tidy(..) | What::Back(_) | What::Notes(_) | What::Note(..) | What::NoteOut(..) => None,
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
    pub fn turn_to(&mut self, i: usize) {
        if let Some(line) = self.lines.get_mut(self.focus) {
            line.field.none();
        }
        self.focus = i;
        if let Some(line) = self.lines.get_mut(i) {
            line.field.all();
        }
    }

    fn walk(&mut self, by: isize) {
        let n = self.lines.len() + (self.stars.is_some() || self.pad.is_some()) as usize;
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

    /// The places of its letters are measured anew: they have another size now.
    pub fn measure(&mut self) {
        self.lines.iter_mut().for_each(|l| l.field.stops.clear());
        if let Some(pad) = &mut self.pad {
            pad.changed();
        }
        if let What::Looking(_, _, Some(before)) = &mut self.what {
            before.measure();
        }
    }

    /// A note with something in it that is nowhere else. Said once, `warns` stays until there is more in it.
    pub(super) fn is_unsaved(&self) -> bool {
        let What::Note(was, _) = &self.what else { return false };
        let now = (self.lines[0].field.text(), self.pad.as_ref().map(|p| p.field.text()).unwrap_or_default());
        now != was.as_ref().map(|n| (n.name.clone(), n.text.clone())).unwrap_or_default()
    }

    pub(super) fn warn(&mut self) {
        (self.note, self.warns) = (t("What you wrote isn't saved. Once more, and it is gone.").into(), true);
    }

    fn write(&mut self, text: &str) {
        match self.lines.get_mut(self.focus) {
            Some(line) => line.field.write(text),
            None => {
                if let Some(pad) = &mut self.pad {
                    pad.write(text);
                }
                if let (Some([now, _]), Ok(n @ 0..=5)) = (&mut self.stars, text.parse()) {
                    *now = Some(n);
                }
            }
        }
    }
}

impl Ui {
    /// What is asked. If a click changes this, its other half isn't meant for what has come up there instead.
    pub fn answering(&self) -> impl PartialEq + use<> {
        let dialog = |d: &Dialog| (std::mem::discriminant(&d.what), d.choices.as_ref().map(|c| c.about().is_some()), d.rules.as_ref().map(|_| d.lines.len()), d.warns);
        (self.is_asking(), self.dialog.as_ref().map(dialog))
    }

    /// Something goes on that takes a while, and that is seen.
    pub(super) fn is_looking(&self) -> bool {
        self.dialog.as_ref().is_some_and(|d| matches!(d.what, What::Looking(..)))
    }

    // ---- opening one ----

    /// Is there anything in the way of changing it now? Then that is said.
    pub(super) fn may_change(&mut self, place: &Place) -> bool {
        let Some(root) = place else { return true };
        self.why_not(root).map(|w| self.say(w)).is_none()
    }

    pub fn why_not(&self, root: &Path) -> Option<String> {
        match self.ipods.iter().find(|(i, _)| i.root == *root) {
            None => Some(t("The iPod isn't there any more").into()),
            Some((ipod, _)) => self.is_copied(root).or(ipod.refuses.clone()),
        }
    }

    /// A new playlist, with these songs.
    pub(super) fn ask_new_list(&mut self, place: Place, songs: Vec<Arc<Track>>) {
        if self.may_change(&place) {
            let note = match &songs[..] {
                [] => String::new(),
                [one] => say!("“{}” goes into it.", one.title),
                all => say!("{} go into it.", count(all.len(), "song")),
            };
            // That of an album or an artist is a good beginning.
            let common = |of: &dyn Fn(&Track) -> &str| songs.get(1).map(|_| of(&songs[0])).filter(|name| songs.iter().all(|t| of(t) == *name)).unwrap_or_default().to_string();
            let name = Some(common(&|t| &t.album)).filter(|n| !n.is_empty()).unwrap_or_else(|| common(&|t| &t.album_artist));
            let lines = vec![Line::new("", Some(name), 255)];
            self.dialog = Some(Dialog { note, lines, ..Dialog::new(place, What::NewList(songs), t("New playlist"), t("Create")) });
        }
    }

    pub(super) fn ask_name(&mut self, place: Place, list: ListName) {
        if self.may_change(&place) {
            let lines = vec![Line::new("", Some(list.1.clone()), 255)];
            self.dialog = Some(Dialog { lines, ..Dialog::new(place, What::Rename(list), t("Rename playlist"), t("Rename")) });
        }
    }

    /// Folders that songs were dragged from: are they to be music folders?
    pub(super) fn ask_folders(&mut self, folders: Vec<PathBuf>) {
        let (title, note) = match &folders[..] {
            [one] => (say!("Add the folder “{}”?", Ui::folder_name(one)), t("All music in it comes into the library. No file is moved.")),
            all => (say!("Add {}?", count(all.len(), "folder")), t("All music in them comes into the library. No file is moved.")),
        };
        self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(None, What::AddFolders(folders), title, t("Add")) });
    }

    /// The settings are there again after it.
    pub(super) fn ask_discord(&mut self) {
        self.prefs = None;
        let note = t("Make a free application at discord.com/developers and copy its “Application ID” here. It is no secret.").into();
        let lines = vec![Line::new("", Some(self.discord.id.clone()), 200)];
        self.dialog = Some(Dialog { note, lines, ..Dialog::new(None, What::Discord, t("Discord application"), t("Save")) });
    }

    /// So are they after this.
    pub(super) fn ask_link(&mut self) {
        self.prefs = None;
        let note = t("Phones that are paired now can't get in until they pair again.").into();
        self.dialog = Some(Dialog { note, ..Dialog::new(None, What::NewLink, t("Make a new link?"), t("Make")) });
    }

    pub(super) fn ask_delete(&mut self, place: Place, list: ListName) {
        if self.may_change(&place) {
            let title = say!("Delete the playlist “{}”?", list.1);
            let note = if place.is_some() { t("Its songs stay on the iPod.") } else { t("Its songs stay where they are.") };
            self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(place, What::Delete(list), title, t("Delete")) });
        }
    }

    /// Off the iPod: songs of this computer, and files in the iPod's folder, are not for us to delete.
    pub(super) fn ask_delete_songs(&mut self, songs: Vec<Arc<Track>>) {
        let songs: Vec<_> = songs.into_iter().filter(|t| t.more.is_some()).collect();
        let Some(root) = songs.first().and_then(|t| self.home_of(t)).map(|i| self.ipods[i].0.root.clone()) else { return };
        if !self.may_change(&Some(root.clone())) {
            return;
        }
        if songs.iter().all(|t| t.film) {
            let title = if let [one] = &songs[..] { say!("Delete “{}”?", one.title) } else { say!("Delete {}?", count(songs.len(), "video")) };
            let note = if songs.len() == 1 { t("From the iPod. The file it was made from stays where it is.") } else { t("From the iPod. The files they were made from stay where they are.") };
            self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(Some(root), What::DeleteSongs(songs), title, t("Delete")) });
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
        let title = if let [one] = &songs[..] { say!("Delete “{}”?", one.title) } else { say!("Delete {}?", count(songs.len(), "song")) };
        let note = match (songs.len(), lost, elsewhere.len()) {
            (1, 0, 0) => t("From the iPod; it stays on this computer.").into(),
            (1, 0, _) => t("From the iPod; its file is missing there anyway.").into(),
            (1, ..) => t("It wasn't found on this computer: it will be gone for good.").into(),
            (_, 0, 0) => t("From the iPod; they stay on this computer.").into(),
            (all, 0, n) if n == all => t("From the iPod; their files are missing there anyway.").into(),
            (_, 0, 1) => t("1 has no file there; the others stay on this computer.").into(),
            (_, 0, n) => say!("{} have no file there; the others stay on this computer.", n),
            (all, n, _) if n == all => t("They weren't found on this computer: they'll be gone for good.").into(),
            (_, 1, _) => t("One wasn't found on this computer: it will be gone for good.").into(),
            (_, n, _) => say!("{} weren't found on this computer: they'll be gone for good.", n),
        };
        self.dialog = Some(Dialog { note, warns: lost > 0, careful: lost > 0, only_there, ..Dialog::new(Some(root), What::DeleteSongs(songs), title, t("Delete")) });
    }

    pub(super) fn ask_info(&mut self, songs: Vec<Arc<Track>>) {
        let songs: Vec<_> = songs.into_iter().filter(|t| t.more.is_some()).collect();
        let Some(root) = songs.first().and_then(|t| self.home_of(t)).map(|i| self.ipods[i].0.root.clone()) else { return };
        if self.may_change(&Some(root.clone())) {
            self.dialog = Some(Dialog::for_songs(root, songs));
        }
    }

    // ---- where things are ----

    pub(super) fn spots(&self, d: &Dialog) -> Spots {
        if let Some(rules) = &d.rules {
            return self.rule_spots(rules);
        }
        if let Some(choices) = &d.choices {
            return self.choice_spots(d, choices);
        }
        if let What::Picture(..) = d.what {
            return self.picture_spots();
        }
        let s = |v: f32| (v * self.scale).round();
        let songs = matches!(d.what, What::Edit(_));
        let (side, high, beside) = (s(20.0), s(30.0), if songs { s(100.0) } else if d.pad.is_some() { s(56.0) } else { 0.0 });
        let top = s(if d.note.is_empty() { 54.0 } else { 58.0 + 20.0 * d.note_lines() as f32 });
        let rows = d.lines.iter().filter(|l| !l.short).count() + d.lines.iter().any(|l| l.short) as usize + d.stars.is_some() as usize;
        let is_looking = matches!(d.what, What::Looking(..));
        // As high as a note that the iPod shows, if the window is high enough.
        let text = if d.pad.is_some() { s((self.size.1 / self.scale - 24.0 - 78.0 - 35.0 - 78.0).clamp(80.0, 300.0)) } else { 0.0 };
        let (w, h) = (s(if d.pad.is_some() { 560.0 } else if songs || d.note_lines() > 1 { 480.0 } else { 430.0 }), top + s(35.0) * rows as f32 + s(62.0) + if text > 0.0 { text + s(12.0) } else if is_looking { s(16.0) } else { 0.0 });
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
            let name = if first { Rect::new(left, y, beside, high) } else { Rect::new(x + s(14.0), y, s(46.0), high) };
            x = name.right() + s(64.0);
            (name, Rect::new(name.right(), y, s(64.0), high))
        });
        let lines: Vec<_> = lines.collect();
        let y = lines.last().map_or(y, |(_, r)| r.bottom() + s(5.0));
        let stars = d.stars.map(|_| std::array::from_fn(|i| Rect::new(left + beside + i as f32 * s(28.0), y, s(28.0), high)));
        let pad = d.pad.as_ref().map(|_| Rect::new(left, y, right - left, text));
        let bottom = all.bottom() - s(16.0) - s(32.0);
        let go = Rect::new(right - s(110.0), bottom, s(110.0), s(32.0));
        if is_looking {
            return Spots { all, lines, stars, cancel: Rect::new(right - s(96.0), bottom, s(96.0), s(32.0)), go: Rect::default(), other: None, rules: None, choices: None, pad };
        }
        let other = (!d.only_there.is_empty()).then(|| Rect::new(left, bottom, s(150.0), s(32.0)));
        Spots { all, lines, stars, cancel: Rect::new(go.x - s(10.0) - s(96.0), bottom, s(96.0), s(32.0)), go, other, rules: None, choices: None, pad }
    }

    #[cfg(test)]
    pub(super) fn dialog_other(&self) -> Option<Rect> {
        self.spots(self.dialog.as_ref()?).other
    }

    #[cfg(test)]
    pub(super) fn dialog_pad(&self) -> Option<Rect> {
        self.spots(self.dialog.as_ref()?).pad
    }

    /// None if the mouse is beside it.
    pub(super) fn dialog_hit(&self, d: &Dialog, p: (f32, f32)) -> Option<Hit> {
        let at = self.spots(d);
        let field = at.lines.iter().map(|l| l.1).chain(at.pad).position(|r| r.has(p)).map(|i| Hit::Field(i as u8));
        let star = at.stars.iter().flatten().position(|r| r.has(p)).map(|i| Hit::Star(i as u8 + 1));
        at.all.has(p).then(|| match () {
            () if at.cancel.has(p) || d.buttons().0.is_some() && self.close_box(at.all).has(p) => Hit::Cancel,
            () if at.go.has(p) => Hit::Go,
            () if at.other.is_some_and(|r| r.has(p)) => Hit::Other,
            () if let What::Picture(..) = d.what => self.picture_hit(at.all, p).unwrap_or(Hit::Question),
            () => field.or(star).or_else(|| self.rule_hit(at.rules.as_ref()?, p)).or_else(|| self.choice_hit(d.choices.as_ref()?, at.choices.as_ref()?, p)).unwrap_or(Hit::Question),
        })
    }

    // ---- the mouse and the keys ----

    pub(super) fn click_dialog(&mut self, p: (f32, f32), double: bool, acts: &mut Vec<Act>) {
        let hit = self.hit(p);
        let shift = self.shift;
        let Some(d) = &mut self.dialog else { return };
        match hit {
            Hit::Cancel => self.leave_dialog(),
            Hit::Go => self.finish(acts),
            Hit::Other if d.only_there.is_empty() => self.new_note(),
            Hit::Other => {
                let songs = std::mem::take(&mut d.only_there);
                self.dialog = None;
                self.fetch(songs, None);
            }
            Hit::Field(i) => {
                let i = i as usize;
                if i == d.lines.len() {
                    d.turn_to(i);
                    // A word stays selected, wherever the mouse goes before it is let go.
                    self.held = if double { Hit::None } else { hit };
                    self.in_pad(p, |pad, at, s| {
                        pad.click(at, shift, s);
                        if double {
                            pad.click_twice();
                        }
                    });
                    self.hover = hit;
                    return;
                }
                if d.focus != i {
                    d.turn_to(i);
                    // A number is written anew, not into: there is no room for more digits.
                    if d.lines[i].short {
                        self.hover = hit;
                        return;
                    }
                    d.lines[i].field.none();
                }
                self.held = if double { Hit::None } else { hit };
                self.in_field(i, p, |f, x| if double { f.click_twice(x) } else { f.click(x, shift) });
            }
            Hit::Star(n) => {
                d.turn_to(d.lines.len());
                d.give(n);
            }
            Hit::AllOrAny | Hit::RuleSort | Hit::RuleAdd | Hit::RuleField(_) | Hit::RuleIs(_) | Hit::RuleOut(_) => self.click_rules(hit),
            Hit::Choice(_) | Hit::ChoiceMore(_) | Hit::ChoiceOut(_) => self.click_choice(hit),
            Hit::Picture(i) => {
                if let What::Picture(_, which) = &mut d.what {
                    *which = pictures::number(i as usize);
                }
                if double {
                    self.finish(acts);
                }
            }
            // Beside it: nothing that was written is lost that way, or what took long to find.
            Hit::None if d.lines.is_empty() && !matches!(d.what, What::Cure(_) | What::Tidy(..) | What::Looking(Care::Note(..), ..)) => self.leave_dialog(),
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

    fn in_pad(&mut self, p: (f32, f32), does: impl FnOnce(&mut Pad, (f32, f32), f32)) {
        let Some(mut d) = self.dialog.take() else { return };
        if let (Some(r), s) = (self.spots(&d).pad, self.scale) && let Some(pad) = &mut d.pad {
            let room = pad::pad_room(r, s);
            does(pad, (p.0 - room.x, p.1 - room.y), s);
        }
        self.dialog = Some(d);
    }

    /// Where a field's letters are.
    fn inner(&self, field: Rect) -> Rect {
        field.inset((9.0 * self.scale).round(), 0.0)
    }

    pub(super) fn drag_field(&mut self, i: usize, p: (f32, f32)) {
        if self.dialog.as_ref().is_some_and(|d| i == d.lines.len()) {
            return self.in_pad(p, |pad, at, s| pad.click(at, true, s));
        }
        self.in_field(i, p, |f, x| f.click(x, true));
    }

    pub(super) fn write(&mut self, text: &str) {
        self.goes_on();
        if let Some(d) = &mut self.dialog {
            d.write(text);
        }
    }

    /// Somebody was warned that a note isn't saved, and goes on with it: the next time it is said once more.
    fn goes_on(&mut self) {
        if let Some(d) = self.dialog.as_mut().filter(|d| matches!(d.what, What::Note(..))) {
            (d.note, d.warns) = (t(choices::NOTE).into(), false);
        }
    }

    pub(super) fn dialog_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        if key != Key::Escape {
            self.goes_on();
        }
        self.key_of_dialog(key, acts);
        self.see_rule();
    }

    fn key_of_dialog(&mut self, key: Key, acts: &mut Vec<Act>) {
        let (shift, control) = (self.shift, self.control);
        if self.choice_key(key) || self.picture_key_down(key) {
            return;
        }
        let Some(d) = &mut self.dialog else { return };
        // In a text Enter is a new line; with Ctrl it is for the button.
        if d.focus == d.lines.len() && let Some(pad) = d.pad.as_mut().filter(|_| key != Key::Enter || !control) {
            if pad.key(key, shift, control) {
                return;
            }
            if matches!(key, Key::Copy | Key::Cut) {
                let text = pad.field.selected();
                if !text.is_empty() {
                    acts.push(Act::Clip(text.replace('\n', "\r\n")));
                    if key == Key::Cut {
                        pad.erase(false, false);
                    }
                }
                return;
            }
        }
        // There is nothing to say yes to.
        if key == Key::Enter && d.buttons().1.is_none() {
            return if d.choices.is_some() { self.leave_dialog() };
        }
        // A question alone: the keys go from one button to the other.
        if d.lines.is_empty() && d.choices.is_none() && matches!(key, Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down) {
            d.careful = !d.careful;
            return;
        }
        match key {
            Key::Enter if d.careful => return self.leave_dialog(),
            Key::Enter => return self.finish(acts),
            Key::Escape => return self.leave_dialog(),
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
        match d.what {
            What::Notes(_) => return,
            What::Note(..) | What::NoteOut(..) => return self.finish_note(d, acts),
            // This is what it is for: that it can be changed.
            What::Ask => return if let Some(root) = d.place { self.wait_for(root, Care::Ask, None, acts) },
            // It is kept here, whatever goes on with the iPod.
            What::Picture(list, which) => return self.set_picture(&d.place, list.0, which, acts),
            _ => {}
        }
        // Going back to another list is for one that is damaged, too.
        let copied = || d.place.as_ref().and_then(|root| self.is_written(root)).filter(|_| matches!(d.what, What::Back(_)));
        if let Some(why) = copied() {
            self.say(why);
            self.dialog = Some(d);
            return;
        }
        // Its photos have a list of their own: that of its songs may be as it wants.
        if !matches!(d.what, What::Back(_) | What::DeletePhotos(_) | What::AddMore(..)) && !self.may_change(&d.place) {
            self.dialog = Some(d);
            return;
        }
        match d.what {
            What::AddFolders(folders) => return acts.push(Act::AddFolders(folders)),
            What::AddMore(root, kind, paths) => return acts.push(Act::AddMore(root, kind, paths)),
            What::Renew(kind) => return acts.extend(d.place.map(|root| Act::Renew(root, kind))),
            What::Discord => {
                // Whatever is copied with it.
                self.discord.id = d.lines[0].field.text().chars().filter(char::is_ascii_digit).collect();
                self.prefs = Some(prefs::NET);
                return acts.push(Act::Internet);
            }
            What::NewLink => {
                self.prefs = Some(prefs::PHONE);
                return acts.push(Act::NewLink);
            }
            _ => {}
        }
        let place = d.place.clone();
        acts.extend(d.change().map(|c| Act::Change(place, c)));
    }

    /// The iPod it is about has gone. What was written into a note stays: it may come back.
    pub(super) fn check_dialog(&mut self) {
        let ipods = &self.ipods;
        let gone = |d: &mut Dialog| !matches!(d.what, What::Note(..)) && d.place.as_ref().is_some_and(|p| ipods.iter().all(|(i, _)| i.root != *p));
        if let Some(Dialog { what: What::Looking(Care::Note(..), _, Some(note)), .. }) = self.dialog.take_if(gone) {
            self.dialog = Some(*note);
        }
    }

    // ---- the look ----

    pub(super) fn paint_dialog(&mut self, c: &mut Canvas) {
        let Some(mut d) = self.dialog.take() else { return };
        let (s, at) = (self.scale, self.spots(&d));
        let k = self.motion.at(Thing::Dialog, 1.0);
        self.dim(c, 0.55 * k);
        if let What::Looking(_, since, before) = &mut d.what && since.elapsed() < SOON {
            if let Some(before) = before {
                let at = self.spots(before);
                self.paint_spots(c, before, &at);
            }
            self.dialog = Some(d);
            return;
        }
        c.veiled(at.all, k, 10.0 * (1.0 - k) * s, |c| self.paint_spots(c, &mut d, &at));
        self.dialog = Some(d);
    }

    fn paint_spots(&self, c: &mut Canvas, d: &mut Dialog, at: &Spots) {
        let s = self.scale;
        self.floating(c, at.all, 12.0, self.look.panel, self.look.thumb);
        let line = |y: f32| Rect::new(at.all.x + 20.0 * s, at.all.y + y * s, at.all.w - 40.0 * s, 24.0 * s);
        let (title, note) = d.choices.as_ref().and_then(|c| c.about()).unwrap_or((&d.title, &d.note));
        if !self.titled(c, at.all, title, d.buttons().0.map(|_| Hit::Cancel)) {
            c.text(self.font(17.0, Weight::Semibold), title, line(15.0), self.look.text, Align::Left);
        }
        let (font, color) = (self.font(14.0, Weight::Regular), if d.warns { self.look.warn } else { self.look.subtle });
        match d.note_lines() {
            0 | 1 => {
                c.text(font, note, line(42.0), color, Align::Left);
            }
            n => {
                let mut lines = stage::wrap(c, font, note, at.all.w - 40.0 * s);
                if lines.len() > n {
                    let rest = lines.split_off(n - 1).join(" ");
                    lines.push(rest);
                }
                for (i, text) in lines.iter().enumerate() {
                    c.text(font, text, line(42.0 + 20.0 * i as f32), color, Align::Left);
                }
            }
        }
        let ready = d.is_ready();
        self.paint_rules(c, d, at);
        if let What::Picture(list, which) = &d.what {
            self.paint_pictures(c, at.all, &list.1, *which);
        }
        if let (Some(all), Some(at)) = (&d.choices, &at.choices) {
            self.paint_choices(c, all, at);
        }
        if let (Some(pad), Some(r)) = (&mut d.pad, at.pad) {
            self.paint_pad(c, pad, r, d.focus == d.lines.len());
            let size = notes::size(&pad.field.text());
            let kb = if size == 0 { 0.0 } else { (size as f64 / 1024.0).max(0.1) };
            let (said, color) = if size > notes::MOST { (say!("{} KB: the iPod shows only the first 4", dec(kb, 1)), self.look.warn) } else { (say!("{} of 4 KB", dec(kb, 1)), self.look.faint) };
            c.text(self.font(13.0, Weight::Regular), &said, Rect::new(r.x, at.cancel.y, at.cancel.x - r.x - 12.0 * s, at.cancel.h), color, Align::Left);
        }
        if let What::Looking(_, since, _) = &d.what {
            // It goes from side to side: how long it will take isn't known.
            let r = Rect::new(at.all.x + 20.0 * s, at.all.y + 58.0 * s, at.all.w - 40.0 * s, 4.0 * s);
            c.round(r, 2.0 * s, self.look.border);
            let to = 0.5 - 0.5 * (since.elapsed().as_secs_f32() * 2.2).cos();
            c.round(Rect::new(r.x + to * r.w * 0.7, r.y, r.w * 0.3, r.h), 2.0 * s, self.look.accent);
        }
        for (i, (l, (name, r))) in d.lines.iter_mut().zip(&at.lines).enumerate().filter(|(_, (_, (_, r)))| r.w > 0.0) {
            c.text(self.font(13.5, Weight::Regular), if l.name.is_empty() { "" } else { t(l.name) }, *name, self.look.subtle, Align::Left);
            self.paint_field(c, l, *r, d.focus == i);
        }
        if let (Some(all), Some([now, _])) = (at.stars, d.stars) {
            let name = Rect::new(at.all.x + 20.0 * s, all[0].y, all[0].x - at.all.x - 20.0 * s, all[0].h);
            c.text(self.font(13.5, Weight::Regular), t("Stars"), name, self.look.subtle, Align::Left);
            let over = if let Hit::Star(n) = self.hover { n } else { 0 };
            for (i, r) in all.iter().enumerate() {
                let color = if now.is_some_and(|n| i < n as usize) { self.look.bright } else if i < over as usize { self.look.empty } else { self.look.edge };
                c.icon(Icon::Star, Rect::new(r.x, r.y, 20.0 * s, r.h), 18.0 * s, color);
            }
            if d.focus == d.lines.len() {
                c.outline(Rect::new(all[0].x - 5.0 * s, all[0].y, all[4].x + 25.0 * s - all[0].x, all[0].h), 7.0 * s, self.look.accent);
            }
            if now.is_none() {
                c.text(self.font(13.0, Weight::Regular), t("different ones"), Rect::new(all[4].right() + 6.0 * s, all[0].y, 120.0 * s, all[0].h), self.look.faint, Align::Left);
            }
        }
        let (cancel, go, other) = d.buttons();
        if let Some(text) = cancel {
            self.button(c, at.cancel, None, text, Hit::Cancel, d.careful, false);
        }
        if let Some(text) = go {
            self.button(c, at.go, None, text, Hit::Go, !d.careful, !ready);
        }
        self.paint_scan(c, Thing::Dialog, at.all);
        if let (Some(text), Some(r)) = (other, at.other) {
            self.button(c, r, Some(if d.only_there.is_empty() { Icon::Plus } else { Icon::Down }), text, Hit::Other, false, false);
        }
    }

    fn paint_field(&self, c: &mut Canvas, line: &mut Line, r: Rect, on: bool) {
        let s = self.scale;
        self.ink_field(c, r, on);
        let (inner, font, field) = (self.inner(r), self.font(14.0, Weight::Regular), &mut line.field);
        let text = field.text();
        if field.stops.is_empty() {
            field.stops = c.text.stops(font, &text);
        }
        field.bring_up(inner.w);
        if text.is_empty() && line.was.is_none() {
            c.text(font, if line.short { "–" } else { t("different ones") }, inner, self.look.faint, Align::Left);
        }
        let place = |i: usize| inner.x + field.stops[i] - field.away;
        let all = std::mem::replace(&mut c.clip, inner.inset(-2.0 * s, 0.0));
        let ((a, b), caret) = (field.selection(), field.caret());
        if on && a < b {
            c.fill(Rect::new(place(a), r.y + 5.0 * s, place(b) - place(a), r.h - 10.0 * s), self.look.accent.alpha(0.5));
        }
        c.text(font, &text, Rect::new(inner.x - field.away, r.y, field.stops[text.chars().count()] + 4.0, r.h), self.look.text, Align::Left);
        if on {
            c.fill(Rect::new(place(caret).round(), r.y + 6.0 * s, s.round().max(1.0), r.h - 12.0 * s), self.look.bright);
        }
        c.clip = all;
    }
}

#[cfg(test)]
mod tests;
