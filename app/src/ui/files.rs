//! Files and folders that are dragged here from the Explorer. Not the place under the mouse decides what becomes of
//! them, but the page that is open: this computer's library, or an iPod.

use super::*;
use crate::films::is_film;
use crate::library::{is_in, is_music};
use crate::photo::is_photo;

impl Ui {
    /// They are held over the window, or not any more.
    pub fn hold_files(&mut self, over: bool) {
        self.files_over = over && self.dialog.is_none() && self.question.is_none() && !self.mini;
        if self.files_over {
            self.let_go();
            (self.menu, self.flyout) = (None, None);
        }
    }

    /// They were let go here.
    pub fn drop_files(&mut self, paths: Vec<PathBuf>, acts: &mut Vec<Act>) {
        self.files_over = false;
        if self.mini {
            return self.say(t("The big window takes files").into());
        }
        if self.dialog.is_some() || self.question.is_some() {
            return self.say(t("There is a question to answer first").into());
        }
        self.prefs = None;
        let nothing = t("There is no music in it that can be played");
        if let Some(i) = self.on {
            let ipod = self.ipods[i].0.clone();
            if let Some(kind) = self.kind_of(&paths) {
                return self.drop_more(ipod.root.clone(), kind, paths, acts);
            }
            match ipod.refuses.clone() {
                Some(why) => self.say(why),
                None if paths.iter().any(|p| self.ipods.iter().any(|(i, _)| is_in(p, &i.root))) => self.say(t("These are on an iPod already").into()),
                None => {
                    self.say(t("Reading them…").into());
                    acts.push(Act::Read(ipod.root.clone(), paths));
                }
            }
            return;
        }
        let (mut folders, files): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| p.is_dir());
        if !folders.is_empty() {
            return acts.push(Act::AddFolders(folders));
        }
        folders = files.iter().filter(|f| is_music(f)).filter_map(|f| f.parent()).map(Path::to_path_buf).collect();
        folders.sort();
        folders.dedup();
        if folders.is_empty() {
            return self.say(nothing.into());
        }
        folders.retain(|f| !self.folders.iter().any(|k| is_in(f, k)));
        if folders.is_empty() {
            return self.say(t("The library has it already").into());
        }
        // There may be much more in it than what was dragged.
        self.ask_folders(folders);
    }

    /// Photos or videos, if that is what these are: by the page that is open, or because there is nothing else.
    fn kind_of(&self, paths: &[PathBuf]) -> Option<Kind> {
        let all = |is: fn(&Path) -> bool| paths.iter().all(|p| p.is_file() && is(p));
        match self.view {
            View::Photos => Some(Kind::Photos),
            View::Videos => Some(Kind::Films),
            _ if all(is_photo) => Some(Kind::Photos),
            _ if all(is_film) => Some(Kind::Films),
            _ => None,
        }
    }

    fn drop_more(&mut self, root: PathBuf, kind: Kind, paths: Vec<PathBuf>, acts: &mut Vec<Act>) {
        let is_photos = kind == Kind::Photos;
        let why = if is_photos { self.keeps_photos() } else { self.keeps_videos() };
        let is_wrong = !paths.iter().any(|p| p.is_dir() || if is_photos { is_photo(p) } else { is_film(p) });
        let on_one = paths.iter().any(|p| self.ipods.iter().any(|(i, _)| is_in(p, &i.root)));
        let why = match () {
            () if on_one => Some(t("These are on an iPod already").into()),
            () if is_wrong && is_photos => Some(t("There are no pictures in it").into()),
            () if is_wrong => Some(t("There are no videos in it").into()),
            () => why,
        };
        if let Some(why) = why {
            return self.say(why);
        }
        if !self.may_add(&root) {
            return;
        }
        // On their own page it is clear what is meant.
        if self.is_no_music() {
            return acts.push(Act::AddMore(root, kind, paths));
        }
        let name = self.ipod().map(|i| i.name.clone()).unwrap_or_default();
        let title = say!("Copy {} to “{}”?", kind.count(paths.len()), name);
        let note = if is_photos { t("They are made small on the way, as the iPod shows them.") } else { t("What the iPod can't show is converted on the way; that takes a while.") };
        self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(Some(root.clone()), dialog::What::AddMore(root, kind, paths), title, t("Copy")) });
    }

    /// The songs that were dropped on an iPod's page have been read. It is asked as soon as nothing else is open.
    pub fn ask_for_files(&mut self, root: PathBuf, songs: Vec<Arc<Track>>) {
        self.files_read.push((root, songs));
        if !self.ask_files() && self.copying.is_some() {
            self.say(t("You will be asked about them when the copying is done").into());
        }
    }

    /// True if there was something to ask.
    pub(super) fn ask_files(&mut self) -> bool {
        if self.is_asking() || self.mini || self.menu.is_some() || self.files_over || self.is_carrying() || self.copying.is_some() {
            return false;
        }
        if self.files_read.first().is_none_or(|(root, _)| self.changing.contains(root)) {
            return false;
        }
        let (root, songs) = self.files_read.remove(0);
        self.message = None;
        if !self.ipods.iter().any(|(i, _)| i.root == root) {
            self.say(t("The iPod isn't there any more").into());
        } else if songs.is_empty() {
            self.say(t("There is no music in it that can be played").into());
        } else {
            self.chosen = root;
            self.ask_for(songs, None);
        }
        true
    }

    pub(super) fn paint_files(&self, c: &mut Canvas) {
        if !self.files_over {
            return;
        }
        let s = self.scale;
        let refuses = match self.view {
            View::Photos => self.keeps_photos(),
            View::Videos => self.keeps_videos(),
            _ => self.ipod().and_then(|i| i.refuses.clone()),
        };
        let (title, note) = match (self.ipod(), &refuses) {
            (_, Some(why)) => (t("Not to this iPod").into(), why.clone()),
            (Some(i), _) if self.view == View::Photos => (say!("Drop to copy to “{}”", i.name), t("Photos, or folders with photos").into()),
            (Some(i), _) if self.view == View::Videos => (say!("Drop to copy to “{}”", i.name), t("Videos, or folders with videos").into()),
            (Some(i), _) => (say!("Drop to copy to “{}”", i.name), t("Before that you'll be asked").into()),
            _ => (t("Drop to add to the library").into(), t("Folders or songs").into()),
        };
        let k = self.motion.at(Thing::Files, 1.0);
        let (w, h) = ((either(440.0, 480.0) * s).min(self.size.0 - 64.0 * s).round(), (210.0 * s).min(self.size.1 - 48.0 * s).round());
        let r = Rect::new(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) / 2.0).round(), w, h);
        self.dim(c, 0.72 * k);
        c.veiled(r, k, 8.0 * (1.0 - k) * s, |c| {
            let color = if refuses.is_some() { self.look.warn } else { self.look.accent };
            let (old, icon) = (self.look.is_classic(), if refuses.is_some() { Icon::Close } else { Icon::Down });
            if old {
                c.fill(r, self.look.card);
                self.raised(c, r);
            } else {
                c.round(r, 22.0 * s, mix(self.look.panel, color, 0.10));
                c.dashed(r.inset(2.0 * s, 2.0 * s), 20.0 * s, 2.5 * s, color);
            }
            let top = r.y + (h - 134.0 * s) / 2.0;
            let round = Rect::new(r.x, top, r.w, 52.0 * s);
            if old {
                c.sign(icon, round, 34.0 * s, color);
            } else {
                c.circle(r.x + r.w / 2.0, top + 26.0 * s, 26.0 * s, color);
                c.icon(icon, round, 26.0 * s, self.look.on_accent);
            }
            c.text(self.font(19.0, Weight::Semibold), &title, Rect::new(r.x + 20.0 * s, top + 66.0 * s, r.w - 40.0 * s, 30.0 * s), self.look.text, Align::Centre);
            c.text(self.font(13.5, Weight::Regular), &note, Rect::new(r.x + 20.0 * s, top + 100.0 * s, r.w - 40.0 * s, 24.0 * s), self.look.subtle, Align::Centre);
        });
    }
}

#[cfg(test)]
mod tests;
