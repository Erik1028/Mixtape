//! The photos on an iPod: small squares side by side, and one of them large over the window.

use super::*;
use crate::album::Album;
use crate::copy::Kind;
use crate::days;
use crate::draw::stretched;
use dialog::{Dialog, What};
use menu::{Menu, Pick};
use mixtape_core::pictures::Listed;

/// From one to the next; and what is around the large one: the buttons at its sides, and the line under it.
pub(super) const GAP: f32 = 12.0;
const SIDE: f32 = 64.0;
const TOP: f32 = 22.0;
const LOW: f32 = 58.0;
/// They are small: larger than this they would be nothing but blurred.
const MOST: f32 = 4.0;
const DARK: Color = rgb(9, 9, 11);

/// Which one, how large, and how it looks then.
type Fitted = (Listed, (u32, u32), Pixmap);

/// The large one is the selected one of the list. What is kept is how it looks in this size.
#[derive(Default)]
pub(super) struct Viewer {
    fitted: RefCell<Option<Fitted>>,
}

/// What a photo is known by among all small pictures; with its time and size, since another one may get its number.
fn key(album: &Album, l: &Listed, size: u32) -> (String, u32) {
    (format!("{}\u{1}photo {} {:?} {}", album.root.display(), l.id, l.taken, l.original), size)
}

impl Ui {
    fn album(&self) -> Option<&Arc<Album>> {
        self.ipod()?.photos.as_ref()
    }

    pub(super) fn photos(&self) -> &[Listed] {
        if let Rows::Photos(photos) = &self.rows { photos } else { &[] }
    }

    pub(super) fn has_viewer(&self) -> bool {
        self.viewer.is_some()
    }

    fn chosen_photos(&self) -> Vec<Listed> {
        let photos = self.photos();
        self.chosen_rows().into_iter().filter_map(|i| photos.get(i).copied()).collect()
    }

    /// Why no photos can go to this iPod or be deleted there, if so.
    pub(super) fn keeps_photos(&self) -> Option<String> {
        let ipod = self.ipod()?;
        match &ipod.photos {
            None => Some(ipod.no_photos.clone().unwrap_or_else(|| t("This iPod shows no photos").into())),
            Some(_) if !crate::ipod::may_write(&ipod.root) => Some(t("This is a test: a real iPod is only read").into()),
            Some(_) => None,
        }
    }

    /// The same for videos.
    pub(super) fn keeps_videos(&self) -> Option<String> {
        let ipod = self.ipod()?;
        ipod.refuses.clone().or_else(|| (!ipod.shows_videos).then(|| t("This iPod shows no videos").into()))
    }

    // ---- more of them, and away with some ----

    /// The button for more photos, or videos: files, or a whole folder?
    pub(super) fn menu_of_more(&mut self, at: (f32, f32)) {
        let films = self.view == View::Videos;
        let why = if films { self.keeps_videos() } else { self.keeps_photos() };
        if let Some(why) = why.or_else(|| self.album().filter(|a| !films && !a.takes_more()).map(|_| t("It isn't known in which sizes this iPod wants its photos").into())) {
            return self.say(why);
        }
        let mut menu = Menu::at(at);
        self.add_more(&mut menu);
        self.menu = Some(menu);
    }

    fn add_more(&self, menu: &mut Menu) {
        menu.group(|m| {
            m.add(Pick::MoreFiles, if self.view == View::Videos { t("Add videos…") } else { t("Add photos…") }, true);
            m.add(Pick::MoreFolder, t("Add a whole folder…"), true);
        });
    }

    /// `folder`: all that is in one.
    pub(super) fn choose_more(&mut self, folder: bool, acts: &mut Vec<Act>) {
        let kind = if self.view == View::Videos { Kind::Films } else { Kind::Photos };
        if let Some(root) = self.root().filter(|r| self.may_add(r)) {
            acts.push(Act::ChooseMore(root, kind, folder));
        }
    }

    /// Nothing is on its way there now, or it is said.
    pub fn may_add(&mut self, root: &Path) -> bool {
        let why = if self.copying.is_some() { Some(t("Something is still being copied").into()) } else { self.is_written(root) };
        why.map(|w| self.say(w)).is_none()
    }

    pub(super) fn ask_delete_photos(&mut self, photos: Vec<Listed>) {
        let Some(root) = self.root().filter(|_| !photos.is_empty()) else { return };
        if let Some(why) = self.keeps_photos().or_else(|| self.is_copied(&root)) {
            return self.say(why);
        }
        let title = if photos.len() == 1 { t("Delete this photo?").into() } else { say!("Delete {}?", count(photos.len(), "photo")) };
        let note = if photos.len() == 1 { t("From the iPod. The picture it was made from stays where it is.") } else { t("From the iPod. The pictures they were made from stay where they are.") };
        self.dialog = Some(Dialog { note: note.into(), ..Dialog::new(Some(root), What::DeletePhotos(photos), title, t("Delete")) });
    }

    pub(super) fn delete_photos(&mut self) {
        self.ask_delete_photos(self.chosen_photos());
    }

    /// The menu of the right button, on the row that is selected; or where there is none.
    pub(super) fn menu_of_photo(&mut self, at: (f32, f32), on_one: bool) {
        let mut menu = Menu::at(at);
        let n = self.chosen_rows().len();
        if on_one {
            menu.add(Pick::Large, t("Show large"), n == 1);
            menu.group(|m| m.add(Pick::DeletePhotos, if n > 1 { say!("Delete {} photos from the iPod…", n) } else { t("Delete from the iPod…").into() }, self.keeps_photos().is_none()));
        }
        if self.keeps_photos().is_none() && self.album().is_some_and(|a| a.takes_more()) {
            self.add_more(&mut menu);
        }
        self.menu = Some(menu);
    }

    // ---- side by side ----

    pub(super) fn paint_photos(&self, c: &mut Canvas, l: &Places) {
        let (Some(album), photos) = (self.album(), self.photos()) else { return };
        let lifted = |i: &usize| self.warm(Hit::Row(*i)) > 0.0;
        let all: Vec<usize> = self.seen(l.list).collect();
        for i in all.iter().copied().filter(|i| !lifted(i)).chain(all.iter().copied().filter(lifted)) {
            self.paint_photo(c, album, &photos[i], i, self.card(l.list, i));
        }
    }

    fn paint_photo(&self, c: &mut Canvas, album: &Arc<Album>, l: &Listed, i: usize, r: Rect) {
        let (s, lift) = (self.scale, self.warm(Hit::Row(i)));
        let old = self.look.is_classic();
        let by = if old { 0.0 } else { (4.0 * lift * s).round() };
        let (r, radius) = (r.inset(-by, -by), 10.0 * s);
        if lift > 0.0 && !old {
            for i in [3.0, 2.0, 1.0] {
                let i: f32 = i * s;
                c.round(Rect::new(r.x - i, r.y + i + s, r.w + 2.0 * i, r.h + i), radius + i, rgb(0, 0, 0).alpha(0.07 * lift));
            }
        }
        let size = (GRID * s).round() as u32;
        let wish = || Wish { key: key(album, l, size), shape: Shape::Round, radius: 0.0, of: Shown::Photo(album.clone(), l.id, false), others: vec![] };
        self.paint_big(c, wish, r, radius, 0.08 * lift, |c| {
            c.round(r, radius, self.look.panel);
            c.icon(Icon::Picture, r, r.w * 0.34, self.look.faint.alpha(0.7));
        });
        self.deeper(c, r);
        if self.is_chosen(i) {
            for w in 0..(3.0 * s).round() as i32 {
                let out = w as f32 - (1.0 * s).round();
                c.outline(r.inset(out, out), (radius - out).max(0.0), if old { self.look.accent } else { self.look.bright });
            }
        }
    }

    // ---- a large one ----

    pub(super) fn open_viewer(&mut self, i: usize) {
        if i < self.photos().len() {
            self.choose(Some(i));
            self.bring_up(i);
            self.viewer = Some(Viewer::default());
            self.hover = Hit::None;
        }
    }

    /// True if there was one.
    pub(super) fn close_viewer(&mut self) -> bool {
        let was = self.viewer.take().is_some();
        if was {
            self.hover = Hit::None;
        }
        was
    }

    /// To another one.
    pub(super) fn step_viewer(&mut self, by: isize) {
        let last = self.photos().len() as isize - 1;
        if last >= 0 {
            let i = (self.selected.unwrap_or(0) as isize).saturating_add(by).clamp(0, last) as usize;
            self.choose(Some(i));
            self.bring_up(i);
        }
    }

    /// All under the strip; the buttons at its sides, and the one that closes it.
    fn viewer_places(&self) -> (Rect, [Rect; 2], Rect) {
        let s = |v: f32| (v * self.scale).round();
        let all = Rect::new(0.0, self.above(), self.size.0, self.size.1 - self.above());
        let side = |x: f32| Rect::new(x, (all.y + (all.h - s(44.0)) / 2.0).round(), s(40.0), s(44.0));
        (all, [side(s(12.0)), side(all.right() - s(52.0))], Rect::new(all.right() - s(48.0), all.y + s(12.0), s(36.0), s(36.0)))
    }

    pub(super) fn viewer_hit(&self, p: (f32, f32)) -> Hit {
        let (all, [before, after], close) = self.viewer_places();
        let (i, n) = (self.selected.unwrap_or(0), self.photos().len());
        match () {
            () if close.has(p) => Hit::ViewerClose,
            () if before.has(p) && i > 0 => Hit::ViewerStep(false),
            () if after.has(p) && i + 1 < n => Hit::ViewerStep(true),
            () if all.has(p) => Hit::Viewer,
            () => Hit::None,
        }
    }

    pub(super) fn viewer_key(&mut self, key: Key) {
        match key {
            Key::Left | Key::Up => self.step_viewer(-1),
            Key::Right | Key::Down | Key::Space => self.step_viewer(1),
            Key::PageUp => self.step_viewer(-10),
            Key::PageDown => self.step_viewer(10),
            Key::Home => self.step_viewer(isize::MIN),
            Key::End => self.step_viewer(isize::MAX),
            Key::Escape | Key::Backspace | Key::Enter => drop(self.close_viewer()),
            Key::Delete => self.delete_photos(),
            _ => {}
        }
    }

    pub(super) fn paint_viewer(&self, c: &mut Canvas) {
        let (Some(viewer), Some(album)) = (&self.viewer, self.album()) else { return };
        let Some((i, l)) = self.selected.and_then(|i| Some((i, self.photos().get(i)?))) else { return };
        let (s, (all, sides, close)) = (self.scale, self.viewer_places());
        c.fill(all, DARK);
        let room = Rect::new(all.x + SIDE * s, all.y + TOP * s, all.w - 2.0 * SIDE * s, all.h - (TOP + LOW) * s);
        // The ones beside it come soon, most likely.
        for near in [Some(i + 1), i.checked_sub(1)].into_iter().flatten().filter_map(|n| self.photos().get(n)) {
            self.with_big(|| self.whole(album, near), |_| ());
        }
        let shown = self.with_big(|| self.whole(album, l), |p| {
            let by = (room.w / p.width() as f32).min(room.h / p.height() as f32).min(MOST * s).max(0.01);
            let size = ((p.width() as f32 * by).round().max(1.0) as u32, (p.height() as f32 * by).round().max(1.0) as u32);
            let mut fitted = viewer.fitted.borrow_mut();
            if fitted.as_ref().is_none_or(|(which, of, _)| which != l || *of != size) {
                *fitted = stretched(p, size.0, size.1, self.look.shape()).map(|p| (*l, size, p));
            }
            if let Some((_, _, p)) = &*fitted {
                c.image(p, (room.x + (room.w - size.0 as f32) / 2.0).round(), (room.y + (room.h - size.1 as f32) / 2.0).round(), 1.0);
            }
        });
        if shown.is_none() {
            c.icon(Icon::Picture, room, 64.0 * s, WHITE.alpha(0.14));
        }
        let when = l.taken.map(|unix| format!("   ·   {}  {}", days::said(days::day(unix), days::day(days::now())), days::clock(unix))).unwrap_or_default();
        let line = format!("{} / {}{when}", i + 1, self.photos().len());
        c.text(self.font(13.5, Weight::Regular), &line, Rect::new(all.x, all.bottom() - 40.0 * s, all.w, 22.0 * s), WHITE.alpha(0.72), Align::Centre);
        let round = |c: &mut Canvas, r: Rect, icon: Icon, size: f32, hit: Hit, on: bool| {
            let warm = self.warm(hit);
            if on {
                c.round(self.pushed(r, hit), if self.look.is_classic() { 0.0 } else { 9.0 * s }, WHITE.alpha(0.07 + 0.12 * warm));
            }
            c.icon(icon, r, size * s, WHITE.alpha(if on { 0.7 + 0.3 * warm } else { 0.12 }));
        };
        round(c, sides[0], Icon::Back, 17.0, Hit::ViewerStep(false), i > 0);
        round(c, sides[1], Icon::More, 17.0, Hit::ViewerStep(true), i + 1 < self.photos().len());
        round(c, close, Icon::Close, 13.0, Hit::ViewerClose, true);
    }

    fn whole(&self, album: &Arc<Album>, l: &Listed) -> Wish {
        Wish { key: key(album, l, 0), shape: Shape::Square, radius: 0.0, of: Shown::Photo(album.clone(), l.id, true), others: vec![] }
    }
}

/// The small ones are kept in one size, whatever size they are painted in.
const GRID: f32 = 168.0;

#[cfg(test)]
mod tests;
