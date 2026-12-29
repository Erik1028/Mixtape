//! Questions about several things, each of which can be chosen or not: what the Library Doctor found, tags to tidy, the
//! notes on an iPod, and which of the lists that were kept is to come back. They are dialogs as the others.

use super::device::when;
use super::dialog::{Dialog, Spots, What};
use super::pad::Pad;
use super::*;
use crate::doctor::{Cure, Found};
use crate::notes::{self, Note};
use crate::tidy::{self, Fix};
use mixtape_core::words::fill;

const WIDE: f32 = 620.0;
pub(super) const NOTE: &str = "The iPod shows it under Extras, Notes, by this name.";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Cure,
    Tidy,
    Notes,
    /// Only one of them can be chosen.
    Back,
}

pub(super) struct Choices {
    kind: Kind,
    rows: Vec<Choice>,
    /// Said instead, if there are none.
    none: &'static str,
    /// The first that is seen, if there are more than fit.
    first: usize,
    /// The one that the keys are at.
    at: Option<usize>,
    /// Instead of them all, what this one is about is seen.
    open: Option<usize>,
}

#[derive(Default)]
struct Choice {
    /// Which of what was found it is.
    id: usize,
    /// None if there is nothing to choose.
    on: Option<bool>,
    name: String,
    note: String,
    right: String,
    more: Vec<(String, String)>,
}

#[derive(Default)]
pub(super) struct ChoiceSpots {
    list: Rect,
    /// Those that are seen, by their number.
    rows: Vec<(usize, Rect)>,
}

impl Choices {
    fn new(kind: Kind, rows: Vec<Choice>, none: &'static str) -> Choices {
        Choices { kind, rows, none, first: 0, at: None, open: None }
    }

    /// So many lines, and how high each is.
    fn size(&self) -> (usize, f32) {
        match (self.open, self.kind) {
            (Some(i), _) => (self.rows[i].more.len(), 26.0),
            (_, Kind::Cure) => (self.rows.len(), 68.0),
            (_, Kind::Tidy) => (self.rows.len(), 34.0),
            (_, Kind::Notes) => (self.rows.len(), 36.0),
            (_, Kind::Back) => (self.rows.len(), 54.0),
        }
    }

    fn chosen(&self) -> impl Iterator<Item = usize> {
        self.rows.iter().filter(|r| r.on == Some(true)).map(|r| r.id)
    }

    /// The title and the line under it while only one of them is seen.
    pub fn about(&self) -> Option<(&String, &String)> {
        self.open.map(|i| (&self.rows[i].name, &self.rows[i].note))
    }

    pub fn is_any(&self) -> bool {
        self.kind == Kind::Notes || self.chosen().next().is_some()
    }

    fn choose(&mut self, i: usize) {
        match self.kind {
            Kind::Back => self.rows.iter_mut().enumerate().for_each(|(k, r)| r.on = Some(k == i)),
            _ => if let Some(on) = &mut self.rows[i].on { *on = !*on },
        }
    }
}

/// `all` has a place for the number.
fn of(n: usize, one: &'static str, all: &'static str) -> String {
    fill(t(if n == 1 { one } else { all }), &[&n])
}

/// "F03\ABCD.mp3".
fn short_place(location: &str) -> String {
    location.rsplit(':').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\\")
}

impl Dialog {
    fn of_found(place: Place, found: Found, ipod: &Ipod) -> Dialog {
        let may = ipod.refuses.is_none();
        let then = |note: String, does: &str| if may { format!("{note} {does}") } else { note };
        let named = |all: &[crate::doctor::Named]| all.iter().map(|t| (t.name.clone(), t.album.clone())).collect::<Vec<_>>();
        let choice = |id, n: usize, on: Option<bool>, name: &str, note: String, more: Vec<(String, String)>| (n > 0).then(|| Choice { id, on: on.filter(|_| may), name: name.into(), note, right: String::new(), more });
        let size = bytes(found.strays.iter().map(|s| s.size).sum());
        let strays = found.strays.iter().map(|s| (if s.name.is_empty() { short_place(&s.location) } else { s.name.clone() }, bytes(s.size.max(1_000_000)))).collect();
        let n = found.strays.len();
        let (stray_on, stray_note) = match &ipod.system {
            Some(system) if n == 1 => (None, say!("One file ({}) isn't in iTunes' list, but {} plays it all the same.", size, system)),
            Some(system) => (None, say!("{} files ({}) aren't in iTunes' list, but {} plays them all the same.", n, size, system)),
            None if n == 1 => (Some(false), then(say!("One file ({}) that no song in the list belongs to.", size), t("It is deleted for good."))),
            None => (Some(false), then(say!("{} files ({}) that no song in the list belongs to.", n, size), t("They are deleted for good."))),
        };
        let (missing, extra) = (found.missing.len(), found.extra());
        // If most of them are missing, something else is wrong.
        let sure = missing * 2 <= found.songs;
        let rows = [
            choice(0, missing, Some(sure), t("Songs without a file"), then(of(missing, "One song is in the list, but not on the iPod.", "{} songs are in the list, but not on the iPod."), if missing == 1 { t("It goes out of the list.") } else { t("They go out of the list.") }), named(&found.missing)),
            choice(1, extra, Some(false), t("Songs that are there twice"), then(if extra == 1 { t("1 more copy of 1 song.").into() } else { say!("{} more copies of {}.", extra, count(found.copies.len(), "song")) }, t("The best file stays, in every playlist and with all plays.")), found.copies.iter().map(|(t, all)| (t.name.clone(), say!("{} times", all.len() + 1))).collect()),
            choice(2, n, stray_on, t("Files without a song"), stray_note, strays),
            choice(3, found.short.len(), None, t("Damaged files"), of(found.short.len(), "One file isn't whole. Delete the song and copy it once more.", "{} files aren't whole. Delete the songs and copy them once more."), named(&found.short)),
            choice(4, found.untagged.len(), None, t("Songs without a name"), of(found.untagged.len(), "One song has no title, artist or album. “Edit info” can add it.", "{} songs have no title, artist or album. “Edit info” can add it."), named(&found.untagged)),
            choice(5, found.gaps.len(), None, t("Albums with gaps"), of(found.gaps.len(), "One album lacks a song between two others. Maybe you wanted it so.", "{} albums lack a song between two others. Maybe you wanted it so."), found.gaps.iter().map(|(album, n)| (album.clone(), say!("lacks {}", n))).collect()),
        ];
        let rows: Vec<Choice> = rows.into_iter().flatten().collect();
        let looked = say!("{} looked at.", count(found.songs, "song"));
        let note = match () {
            () if rows.iter().any(|r| r.on.is_some()) => say!("{} Choose what is to be put right.", looked),
            () if rows.is_empty() || may => looked,
            () => say!("{} Nothing can be changed on this iPod.", looked),
        };
        let mut dialog = Dialog::new(place, What::Cure(found), t("Library Doctor"), t("Put right"));
        dialog.note = note;
        dialog.choices = Some(Box::new(Choices::new(Kind::Cure, rows, t("All is as it should be: every song has its file, and every file its song."))));
        dialog
    }

    fn of_tidy(place: Place, fixes: Vec<Fix>, tracks: Vec<mixtape_core::read::Track>) -> Dialog {
        let row = |(id, f): (usize, &Fix)| Choice { id, on: Some(true), name: if f.spaces { say!("“{}”", f.from) } else { f.from.clone() }, note: f.to.clone(), right: if f.by.is_empty() { format!("{}  ·  {}", f.tag.name(), count(f.songs, "song")) } else { say!("{} by {}  ·  {}", f.tag.name(), f.by, count(f.songs, "song")) }, more: vec![] };
        let rows: Vec<_> = fixes.iter().enumerate().map(row).collect();
        let note = if rows.is_empty() { "" } else { t("Only the iPod's list is changed, not the songs' files. Untick what is meant to be so.") };
        let mut dialog = Dialog::new(place, What::Tidy(fixes, tracks), t("Tidy tags"), t("Tidy"));
        dialog.note = note.into();
        dialog.choices = Some(Box::new(Choices::new(Kind::Tidy, rows, t("Nothing to tidy: every name is written in one way only."))));
        dialog.name_button();
        dialog
    }

    pub(super) fn of_notes(place: Place, notes: Vec<Note>) -> Dialog {
        let row = |(id, n): (usize, &Note)| {
            let first = n.text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
            Choice { id, on: None, name: n.name.clone(), note: first.trim().into(), right: if n.size as usize > notes::MOST { t("too long").into() } else { String::new() }, more: vec![] }
        };
        let rows = notes.iter().enumerate().map(row).collect();
        let mut dialog = Dialog::new(place, What::Notes(notes), t("Notes on the iPod"), t("Done"));
        dialog.note = t("It shows them under Extras, Notes: the first 4 KB of each.").into();
        dialog.choices = Some(Box::new(Choices::new(Kind::Notes, rows, t("No notes yet."))));
        dialog
    }

    fn of_note(place: Place, note: Option<Note>, all: Vec<Note>) -> Dialog {
        let (title, name, text) = match &note {
            Some(n) => (t("Note"), n.name.clone(), n.text.clone()),
            None => (t("New note"), String::new(), String::new()),
        };
        let is_new = note.is_none();
        let mut dialog = Dialog::new(place, What::Note(note, all), title, t("Save"));
        dialog.note = t(NOTE).into();
        dialog.lines = vec![super::dialog::Line::with(t("Name"), &name, 40, false)];
        dialog.pad = Some(Box::new(Pad::new(&text)));
        if !is_new {
            dialog.turn_to(1);
        }
        dialog
    }

    /// Tidying says on its button how many songs will be changed.
    fn name_button(&mut self) {
        if let (What::Tidy(fixes, tracks), Some(all)) = (&self.what, &self.choices) {
            let picked: Vec<Fix> = all.chosen().map(|i| fixes[i].clone()).collect();
            let n = tidy::many(tracks, &picked);
            self.button = if n == 0 { t("Tidy").into() } else { say!("Tidy {}", count(n, "song")).into() };
        }
    }

    #[cfg(test)]
    fn is_any_chosen(&self) -> bool {
        self.choices.as_ref().is_some_and(|c| c.is_any())
    }

    /// What was chosen of what was found.
    pub(super) fn chosen_change(&self) -> Option<Change> {
        let all = self.choices.as_ref()?;
        let has = |id: usize| all.chosen().any(|i| i == id);
        Some(match &self.what {
            What::Cure(found) => Change::Cure(Cure {
                missing: if has(0) { found.missing.clone() } else { vec![] },
                copies: if has(1) { found.copies.clone() } else { vec![] },
                strays: if has(2) { found.strays.clone() } else { vec![] },
            }),
            What::Tidy(fixes, _) => Change::Tidy(all.chosen().map(|i| fixes[i].clone()).collect()),
            What::Back(kept) => Change::Restore { first: has(1), age: kept[has(1) as usize]? },
            _ => return None,
        })
    }

    /// What stands on the buttons: "Cancel", "do it", and the one at the left.
    pub(super) fn buttons(&self) -> (Option<&'static str>, Option<&str>, Option<&'static str>) {
        let other = match self.only_there.len() {
            0 => None,
            1 => Some(t("Copy it first…")),
            _ => Some(t("Copy them first…")),
        };
        match (&self.what, &self.choices) {
            (What::Looking(..), _) => (Some(t("Cancel")), None, None),
            (_, Some(all)) if all.open.is_some() => (Some(t("Back")), None, None),
            (What::Notes(_), _) => (None, Some(&self.button), Some(t("New note…"))),
            (_, Some(all)) if all.rows.iter().all(|r| r.on.is_none()) => (Some(t("Close")), None, None),
            _ => (Some(t("Cancel")), Some(&self.button), other),
        }
    }
}

impl Ui {
    // ---- opening one ----

    /// It takes a while: until then there is a dialog that says so.
    pub fn look_at(&mut self, care: Care, acts: &mut Vec<Act>) {
        let Some(root) = self.ipod().map(|i| i.root.clone()) else { return };
        if !matches!(care, Care::Notes) && let Some(why) = self.is_copied(&root) {
            return self.say(why);
        }
        self.wait_for(root, care, None, acts);
    }

    /// `before`: what comes back if it fails.
    pub(super) fn wait_for(&mut self, root: PathBuf, care: Care, before: Option<Box<Dialog>>, acts: &mut Vec<Act>) {
        let title = match care {
            Care::Check => t("Looking through the iPod…"),
            Care::Tidy => t("Looking at the tags…"),
            Care::Notes => t("Reading the notes…"),
            Care::Note(..) => t("Writing the note…"),
            Care::NoteOut(_) => t("Deleting the note…"),
            Care::Ask => t("Asking the iPod…"),
        };
        self.dialog = Some(Dialog::new(Some(root.clone()), What::Looking(care.clone(), Instant::now(), before), title, ""));
        acts.push(Act::Care(root, care));
    }

    /// What came of it. Nobody may wait for it any more.
    pub fn told(&mut self, root: &Path, care: &Care, seen: Result<Seen, String>) {
        let is_it = |d: &mut Dialog| d.place.as_deref() == Some(root) && matches!(&d.what, What::Looking(c, ..) if c == care);
        let Some(Dialog { what: What::Looking(_, _, before), .. }) = self.dialog.take_if(is_it) else {
            // Nobody waits for it any more; but that a note wasn't written has to be said all the same, and here it is again.
            let aside = self.aside.iter().position(|(r, c, _)| r == root && c == care).map(|i| self.aside.remove(i).2);
            if let (Err(why), Care::Note(..) | Care::NoteOut(_)) = (seen, care) {
                self.say(why);
                self.unwritten.extend(aside);
                self.bring_back();
            }
            return;
        };
        let place = Some(root.to_path_buf());
        let ipod = self.ipods.iter().find(|(i, _)| i.root == root).map(|(i, _)| i.clone());
        self.dialog = match (seen, ipod) {
            (Err(why), _) => {
                self.say(why);
                before.map(|b| *b)
            }
            // It has gone meanwhile; what was written isn't lost for that.
            (_, None) => before.map(|b| *b).filter(|b| matches!(b.what, What::Note(..))),
            (Ok(Seen::Known), Some(ipod)) => {
                self.say(say!("“{}” has said what it is: songs can be put on it now", ipod.name));
                None
            }
            (Ok(Seen::Found(found)), Some(ipod)) => Some(Dialog::of_found(place, found, &ipod)),
            (Ok(Seen::Tidy(fixes, tracks)), _) => Some(Dialog::of_tidy(place, fixes, tracks)),
            (Ok(Seen::Notes(notes)), Some(ipod)) => Some(Dialog { whose: Some(ipod.facts.whose.clone()), ..Dialog::of_notes(place, notes) }),
        };
        self.hover = self.hit(self.mouse);
    }

    /// A note that wasn't written, once there is nothing in its way. True if there was one.
    pub(super) fn bring_back(&mut self) -> bool {
        if self.unwritten.is_empty() || self.is_asking() || self.mini || self.menu.is_some() || self.files_over || self.is_carrying() {
            return false;
        }
        self.dialog = Some(*self.unwritten.remove(0));
        self.hover = self.hit(self.mouse);
        true
    }

    /// Is there anything written that isn't saved? Then that is said once before the window closes, and it stays open.
    pub fn keeps_open(&mut self) -> bool {
        let mut open = self.dialog.as_mut().filter(|d| d.is_unsaved());
        if open.is_none() && !self.unwritten.is_empty() {
            (self.prefs, self.question) = (None, None);
            self.close_menu();
            self.dialog = Some(*self.unwritten.remove(0));
            open = self.dialog.as_mut();
        }
        open.filter(|d| !d.warns).map(Dialog::warn).is_some()
    }

    /// Which list is to come back?
    pub fn ask_back(&mut self) {
        let Some(ipod) = self.ipod().cloned() else { return };
        if let Some(why) = self.is_written(&ipod.root) {
            return self.say(why);
        }
        let row = |id: usize, name: &str| ipod.facts.kept[id].map(|t| Choice { id, on: Some(false), name: name.into(), note: say!("The list of {}", when(t).to_lowercase_first()), ..Choice::default() });
        let same = ipod.facts.kept[0] == ipod.facts.kept[1];
        let mut rows: Vec<_> = [row(0, t("Before the last change")), row(1, t("Before the very first change by Mixtape")).filter(|_| !same)].into_iter().flatten().collect();
        let Some(first) = rows.first_mut() else { return };
        first.on = Some(true);
        let mut dialog = Dialog::new(Some(ipod.root.clone()), What::Back(ipod.facts.kept), t("Go back to an earlier song list"), t("Go back"));
        dialog.note = t("Playlists and names are as they were then. Songs whose files are deleted don't come back.").into();
        dialog.choices = Some(Box::new(Choices::new(Kind::Back, rows, "")));
        self.dialog = Some(dialog);
    }

    // ---- where things are ----

    /// So many lines of this height are seen at the same time.
    fn fit_choices(&self, high: f32) -> usize {
        (((self.size.1 / self.scale - 24.0 - 78.0 - 66.0) / high).max(1.0) as usize).min((400.0 / high) as usize)
    }

    pub(super) fn choice_spots(&self, d: &Dialog, all: &Choices) -> Spots {
        let s = |v: f32| (v * self.scale).round();
        let (n, high) = all.size();
        let seen = n.min(self.fit_choices(high));
        let first = all.first.min(n - seen);
        let top = s(if d.note.is_empty() && all.open.is_none() { 54.0 } else { 78.0 });
        let (w, h) = (s(WIDE), top + if n == 0 { s(56.0) } else { s(high) * seen as f32 } + s(66.0));
        let whole = Rect::new(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), w, h);
        let list = Rect::new(whole.x + s(20.0), whole.y + top, w - s(40.0), h - top - s(66.0));
        let rows = (first..first + seen).map(|i| (i, Rect::new(list.x, list.y + (i - first) as f32 * s(high), list.w, s(high)))).collect();
        let bottom = whole.bottom() - s(16.0) - s(32.0);
        let (cancel, go, other) = d.buttons();
        let wide = s(if all.kind == Kind::Tidy { 150.0 } else { 110.0 });
        let go = go.map_or(Rect::default(), |_| Rect::new(list.right() - wide, bottom, wide, s(32.0)));
        let right = if go.w > 0.0 { go.x - s(10.0) } else { list.right() };
        let cancel = cancel.map_or(Rect::default(), |_| Rect::new(right - s(96.0), bottom, s(96.0), s(32.0)));
        let other = other.map(|_| Rect::new(list.x, bottom, s(120.0), s(32.0)));
        Spots { all: whole, lines: vec![], stars: None, cancel, go, other, rules: None, choices: Some(ChoiceSpots { list, rows }), pad: None }
    }

    /// The button that shows what a row is about; and the cross at a note.
    fn more_button(&self, all: &Choices, i: usize, r: Rect) -> Option<Rect> {
        let s = |v: f32| (v * self.scale).round();
        let row = &all.rows[i];
        match all.kind {
            Kind::Cure => {
                let right = r.right() - if row.on.is_some() { s(58.0) } else { 0.0 };
                Some(Rect::new(right - s(64.0), r.y + ((r.h - s(28.0)) / 2.0).round(), s(64.0), s(28.0)))
            }
            Kind::Notes => Some(Rect::new(r.right() - s(34.0), r.y + s(4.0), s(28.0), s(28.0))),
            _ => None,
        }
    }

    pub(super) fn choice_hit(&self, all: &Choices, at: &ChoiceSpots, p: (f32, f32)) -> Option<Hit> {
        let (i, r) = at.rows.iter().find(|(_, r)| r.has(p)).filter(|_| all.open.is_none())?;
        let is_more = self.more_button(all, *i, *r).is_some_and(|b| b.has(p));
        Some(match (is_more, all.kind) {
            (true, Kind::Notes) => Hit::ChoiceOut(*i as u16),
            (true, _) => Hit::ChoiceMore(*i as u16),
            _ => Hit::Choice(*i as u16),
        })
    }

    // ---- the mouse and the keys ----

    pub(super) fn click_choice(&mut self, hit: Hit) {
        let Some(mut d) = self.dialog.take() else { return };
        if let Some(all) = &mut d.choices {
            match hit {
                Hit::ChoiceMore(i) => (all.open, all.first) = (Some(i as usize), 0),
                Hit::Choice(i) if all.kind == Kind::Notes => return self.open_note(d, Some(i as usize)),
                Hit::Choice(i) => {
                    let i = i as usize;
                    if all.rows[i].on.is_none() && !all.rows[i].more.is_empty() {
                        (all.open, all.first) = (Some(i), 0);
                    } else {
                        all.choose(i);
                    }
                    d.name_button();
                }
                Hit::ChoiceOut(i) => {
                    let What::Notes(notes) = d.what else { return };
                    let note = notes[i as usize].clone();
                    let title = say!("Delete the note “{}”?", note.name);
                    let mut ask = Dialog::new(d.place, What::NoteOut(note, notes), title, t("Delete"));
                    (ask.note, ask.careful, ask.whose) = (t("It is only on the iPod: it will be gone for good.").into(), true, d.whose);
                    self.dialog = Some(ask);
                    return;
                }
                _ => {}
            }
        }
        self.dialog = Some(d);
    }

    /// One of them, or a new one.
    fn open_note(&mut self, d: Dialog, i: Option<usize>) {
        if let What::Notes(notes) = d.what {
            let mut note = Dialog::of_note(d.place, i.map(|i| notes[i].clone()), notes);
            note.whose = d.whose;
            self.dialog = Some(note);
        }
    }

    /// Which iPod is there now.
    fn whose(&self, root: Option<&Path>) -> Option<String> {
        self.ipods.iter().find(|(i, _)| Some(i.root.as_path()) == root).map(|(i, _)| i.facts.whose.clone())
    }

    /// The button at the left of the notes.
    pub(super) fn new_note(&mut self) {
        if let Some(d) = self.dialog.take() {
            self.open_note(d, None);
        }
    }

    /// One step back: from what a row is about to all of them, from a note to all notes, or out.
    pub(super) fn leave_dialog(&mut self) {
        let Some(mut d) = self.dialog.take() else { return };
        if d.is_unsaved() && !d.warns {
            d.warn();
            self.dialog = Some(d);
            return;
        }
        if let (What::Looking(care @ Care::Note(..), _, Some(before)), Some(root)) = (&mut d.what, &d.place) {
            // It is still being written, and that may fail.
            self.aside.push((root.clone(), care.clone(), std::mem::replace(before, Box::new(Dialog::of_notes(None, vec![])))));
        } else if let Some(all) = d.choices.as_mut().filter(|a| a.open.is_some()) {
            (all.open, all.first) = (None, 0);
            self.dialog = Some(d);
        } else if let What::Discord = d.what {
            self.prefs = Some(prefs::NET);
        } else if let What::NewLink = d.what {
            self.prefs = Some(prefs::PHONE);
        } else if let What::Note(_, notes) | What::NoteOut(_, notes) = d.what {
            self.dialog = Some(Dialog { whose: d.whose, ..Dialog::of_notes(d.place, notes) });
        }
    }

    /// A note is written or deleted.
    pub(super) fn finish_note(&mut self, d: Dialog, acts: &mut Vec<Act>) {
        let Some(root) = d.place.clone() else { return };
        // Another one may have its letter by now.
        let there = self.whose(Some(&root));
        if there.is_none() || there != d.whose {
            self.say(if there.is_none() { t("The iPod isn't there any more") } else { t("This is another iPod than the one that the note is for") }.into());
            self.dialog = Some(d);
            return;
        }
        let care = match (&d.what, &d.pad) {
            (What::Note(was, _), Some(pad)) => Care::Note(was.clone(), d.lines[0].field.text().trim().into(), pad.field.text()),
            (What::NoteOut(note, _), _) => Care::NoteOut(note.clone()),
            _ => return,
        };
        self.wait_for(root, care, Some(Box::new(d)), acts);
    }

    /// True if the key was for the rows.
    pub(super) fn choice_key(&mut self, key: Key) -> bool {
        let Some(all) = self.dialog.as_mut().and_then(|d| d.choices.as_mut()) else { return false };
        let n = all.rows.len();
        if all.open.is_some() {
            let by = match key {
                Key::Up => 1.0,
                Key::Down => -1.0,
                Key::PageUp => 10.0,
                Key::PageDown => -10.0,
                Key::Left | Key::Backspace => {
                    self.leave_dialog();
                    return true;
                }
                _ => return false,
            };
            self.scroll_choices(by);
            return true;
        }
        if n == 0 {
            return false;
        }
        let at = match (key, all.at) {
            (Key::Down | Key::Tab, at) => at.map_or(0, |i| (i + 1).min(n - 1)),
            (Key::Up, at) => at.map_or(0, |i| i.saturating_sub(1)),
            (Key::Home, _) => 0,
            (Key::End, _) => n - 1,
            (Key::Space, Some(i)) => {
                self.click_choice(Hit::Choice(i as u16));
                return true;
            }
            (Key::Right, Some(i)) if !all.rows[i].more.is_empty() => {
                self.click_choice(Hit::ChoiceMore(i as u16));
                return true;
            }
            (Key::Enter, Some(i)) if all.kind == Kind::Notes => {
                self.click_choice(Hit::Choice(i as u16));
                return true;
            }
            (Key::Delete, Some(i)) if all.kind == Kind::Notes => {
                self.click_choice(Hit::ChoiceOut(i as u16));
                return true;
            }
            _ => return false,
        };
        let high = all.size().1;
        let fit = self.fit_choices(high);
        if let Some(all) = self.dialog.as_mut().and_then(|d| d.choices.as_mut()) {
            all.at = Some(at);
            all.first = all.first.clamp((at + 1).saturating_sub(fit), at);
        }
        true
    }

    /// Up is positive.
    pub(super) fn scroll_choices(&mut self, steps: f32) {
        let s = self.scale;
        let Some(high) = self.dialog.as_ref().and_then(|d| d.choices.as_ref()).map(|c| c.size().1) else {
            if let Some(pad) = self.dialog.as_mut().and_then(|d| d.pad.as_mut()) {
                pad.scroll(steps * 60.0 * s, s);
            }
            return;
        };
        let fit = self.fit_choices(high);
        if let Some(all) = self.dialog.as_mut().and_then(|d| d.choices.as_mut()) {
            let last = all.size().0.saturating_sub(fit) as f32;
            let by = steps * (120.0 / high).max(1.0).round();
            all.first = (all.first as f32 - by).round().clamp(0.0, last) as usize;
        }
        self.hover = self.hit(self.mouse);
    }

    // ---- the look ----

    pub(super) fn paint_choices(&self, c: &mut Canvas, all: &Choices, at: &ChoiceSpots) {
        let s = self.scale;
        let (bold, plain) = (self.font(14.0, Weight::Semibold), self.font(13.0, Weight::Regular));
        if at.rows.is_empty() {
            c.text(self.font(14.0, Weight::Regular), all.none, at.list, self.look.text, Align::Left);
            return;
        }
        if all.open.is_some() || matches!(all.kind, Kind::Tidy | Kind::Notes) {
            if self.look.is_classic() { self.hollow(c, at.list.inset(-6.0 * s, -4.0 * s)) } else { c.round(at.list.inset(-6.0 * s, -4.0 * s), 9.0 * s, self.look.card) }
        }
        let n = all.size().0;
        if n > at.rows.len() {
            let long = at.list.h * at.rows.len() as f32 / n as f32;
            c.round(Rect::new(at.list.right() + 9.0 * s, at.list.y + at.list.h * at.rows[0].0 as f32 / n as f32, 4.0 * s, long), 2.0 * s, self.look.thumb);
        }
        for (i, r) in &at.rows {
            if let Some(open) = all.open {
                let (name, right) = &all.rows[open].more[*i];
                let wide = c.text.width(plain, right) as f32;
                let wide = wide.min(r.w * 0.45);
                c.text(plain, right, Rect::new(r.right() - wide - 4.0 * s, r.y, wide + 1.0, r.h), self.look.subtle, Align::Left);
                c.text(plain, name, Rect::new(r.x + 4.0 * s, r.y, r.w - wide - 24.0 * s, r.h), self.look.text, Align::Left);
                continue;
            }
            let (row, hit) = (&all.rows[*i], Hit::Choice(*i as u16));
            let warm = self.warm(hit);
            if warm > 0.0 && (row.on.is_some() || all.kind == Kind::Notes) {
                c.round(r.inset(-4.0 * s, 1.0 * s), 7.0 * s, self.look.hover.alpha(warm));
            }
            if all.at == Some(*i) {
                c.outline(r.inset(-4.0 * s, 1.0 * s), 7.0 * s, self.look.accent);
            }
            match all.kind {
                Kind::Cure => {
                    if *i > at.rows[0].0 {
                        c.fill(Rect::new(r.x, r.y, r.w, 1.0), self.look.border);
                    }
                    let button = self.more_button(all, *i, *r).unwrap_or_default();
                    self.words(c, row, Rect::new(r.x, r.y, button.x - 16.0 * s - r.x, r.h), bold, plain);
                    self.button(c, button, None, t("Show"), Hit::ChoiceMore(*i as u16), false, false);
                    if let Some(on) = row.on {
                        let w = Rect::new(r.right() - 42.0 * s, (r.y + (r.h - 23.0 * s) / 2.0).round(), 42.0 * s, 23.0 * s);
                        self.paint_switch(c, w, on as u8 as f32, warm);
                    }
                }
                Kind::Tidy => {
                    let on = row.on == Some(true);
                    self.tick(c, Rect::new(r.x + 2.0 * s, r.y + (r.h - 18.0 * s) / 2.0, 18.0 * s, 18.0 * s), on);
                    self.paint_fix(c, row, *r, plain, bold, on);
                }
                Kind::Notes => {
                    let cross = self.more_button(all, *i, *r).unwrap_or_default();
                    let wide = (c.text.width(bold, &row.name) as f32 + 2.0).min(r.w * 0.5);
                    c.text(bold, &row.name, Rect::new(r.x + 6.0 * s, r.y, wide, r.h), self.look.text, Align::Left);
                    let right = if row.right.is_empty() { 0.0 } else { c.text.width(plain, &row.right) as f32 + 12.0 * s };
                    let x = r.x + 6.0 * s + wide + 14.0 * s;
                    c.text(plain, &row.note, Rect::new(x, r.y, cross.x - 8.0 * s - right - x, r.h), self.look.faint, Align::Left);
                    c.text(plain, &row.right, Rect::new(cross.x - right, r.y, right, r.h), self.look.warn, Align::Left);
                    let lit = self.warm(Hit::ChoiceOut(*i as u16));
                    c.round(cross, 6.0 * s, self.look.border.alpha(lit));
                    c.icon(Icon::Close, cross, 11.0 * s, mix(self.look.faint, self.look.text, lit));
                }
                Kind::Back => {
                    let (x, y, on) = (r.x + 12.0 * s, r.y + r.h / 2.0, row.on == Some(true));
                    c.circle(x, y, 9.0 * s, if on { self.look.accent } else { self.look.thumb });
                    c.circle(x, y, if on { 4.0 * s } else { 7.5 * s }, if on { self.look.on_accent } else { self.look.panel });
                    self.words(c, row, Rect::new(r.x + 34.0 * s, r.y, r.w - 40.0 * s, r.h), bold, plain);
                }
            }
        }
    }

    /// A name, and under it what it means, in two lines at most.
    fn words(&self, c: &mut Canvas, row: &Choice, r: Rect, bold: Font, plain: Font) {
        let s = self.scale;
        let mut lines = stage::wrap(c, plain, &row.note, r.w);
        if lines.len() > 2 {
            let rest = lines.split_off(1).join(" ");
            lines.push(rest);
        }
        let top = r.y + (r.h - 20.0 * s - lines.len() as f32 * 17.0 * s) / 2.0;
        c.text(bold, &row.name, Rect::new(r.x, top, r.w, 20.0 * s), self.look.text, Align::Left);
        for (i, line) in lines.iter().enumerate() {
            c.text(plain, line, Rect::new(r.x, top + 20.0 * s + i as f32 * 17.0 * s, r.w, 17.0 * s), self.look.subtle, Align::Left);
        }
    }

    /// "akos → Ákos", and how many songs.
    fn paint_fix(&self, c: &mut Canvas, row: &Choice, r: Rect, plain: Font, bold: Font, on: bool) {
        let s = self.scale;
        let songs = c.text.width(plain, &row.right) as f32 + 4.0 * s;
        c.text(plain, &row.right, Rect::new(r.right() - songs, r.y, songs, r.h), self.look.faint, Align::Left);
        let left = r.x + 32.0 * s;
        let room = r.right() - songs - 16.0 * s - left;
        let from = (c.text.width(plain, &row.name) as f32 + 2.0).min((room - 30.0 * s) / 2.0);
        c.text(plain, &row.name, Rect::new(left, r.y, from, r.h), if on { self.look.subtle } else { self.look.faint }, Align::Left);
        c.text(plain, "→", Rect::new(left + from + 8.0 * s, r.y, 16.0 * s, r.h), self.look.faint, Align::Left);
        let x = left + from + 30.0 * s;
        c.text(bold, &row.note, Rect::new(x, r.y, left + room - x, r.h), if on { self.look.text } else { self.look.faint }, Align::Left);
    }

    fn tick(&self, c: &mut Canvas, r: Rect, on: bool) {
        let s = self.scale;
        if self.look.is_classic() {
            return self.tick_box(c, r, on);
        }
        if on {
            c.round(r, 5.0 * s, self.look.accent);
            c.icon(Icon::Tick, r, 12.0 * s, self.look.on_accent);
        } else {
            c.outline(r, 5.0 * s, self.look.empty);
        }
    }
}

pub(super) trait Lower {
    fn to_lowercase_first(&self) -> String;
}

impl Lower for String {
    /// "Today, 14:03" in the middle of a sentence; a month keeps its large letter.
    fn to_lowercase_first(&self) -> String {
        if self.starts_with(t("Today")) || self.starts_with(t("Yesterday")) { self[..1].to_lowercase() + &self[1..] } else { self.clone() }
    }
}

#[cfg(test)]
pub(super) mod tests;
