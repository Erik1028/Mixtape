//! Small pictures of songs and albums. Which ones are missing is known after each painting; they come a little later.

use super::*;
use crate::album::Album;
use crate::draw::fitted;

/// So many bytes of them are kept, on a screen without a scale: a few windows full of cards.
const MOST: f32 = (40 << 20) as f32;
const COMES: Duration = Duration::from_millis(220);

/// What has a picture.
#[derive(Clone)]
pub enum Shown {
    Song(Arc<Track>),
    /// One of an iPod's photos, by its number there: the middle of it, or as it is.
    Photo(Arc<Album>, u32, bool),
}

/// A picture that is missing: what it is known by, how big in pixels and how round, and what has it.
#[derive(Clone)]
pub struct Wish {
    pub key: (String, u32),
    pub shape: Shape,
    pub radius: f32,
    pub of: Shown,
    /// Of a song: some more of its album: see [`Ui::missing`].
    pub others: Vec<Arc<Track>>,
}

impl Wish {
    /// How big, in pixels. The number that it is known by says as well what its corners are.
    pub fn size(&self) -> u32 {
        self.key.1 & 0xFFFF
    }
}

struct Thumb {
    /// None if there is none.
    picture: Option<Pixmap>,
    /// Of a big one: the same with round corners, in the size that it was wanted in last.
    fitted: Option<Pixmap>,
    came: Instant,
    used: u64,
}

#[derive(Default)]
pub(super) struct Thumbs {
    have: HashMap<(String, u32), Thumb>,
    missing: Vec<Wish>,
    bytes: usize,
    paint: u64,
    /// One came so late that it is still on its way.
    until: Option<Instant>,
    /// What stands for a missing cover, by its color and size.
    pub tiles: HashMap<(u32, u32), Option<Pixmap>>,
}

/// Big ones are kept in one size, whatever size they are painted in.
const BIG: f32 = 160.0;

fn size(p: &Option<Pixmap>) -> usize {
    p.as_ref().map_or(0, |p| p.data().len())
}

/// Songs of one album have one picture; without an album each has its own. An iPod may have none where this computer has one.
pub(super) fn key(song: &Track) -> String {
    let path = song.path.to_string_lossy();
    if song.album.is_empty() {
        return path.into_owned();
    }
    path.find("iPod_Control").map_or(String::new(), |i| path[..i].into()) + &album_key(song)
}

impl Thumbs {
    pub fn is_moving(&mut self, now: Instant) -> bool {
        let moves = self.until.is_some();
        self.until = self.until.filter(|u| now < *u);
        moves
    }

    /// Before a painting of the whole window.
    pub fn begin(&mut self) {
        self.paint += 1;
        self.missing.clear();
        // Another size of the window, another size of the cards.
        if self.tiles.len() > 240 {
            self.tiles.clear();
        }
    }

    pub fn wish(&mut self, wish: Wish) {
        self.missing.push(wish);
    }

    /// They are to have other corners.
    pub fn unfit(&mut self) {
        self.have.values_mut().for_each(|t| t.fitted = None);
        self.bytes = self.have.values().map(|t| size(&t.picture)).sum();
    }

    /// Those that had none may have one now.
    pub fn look_again(&mut self) {
        self.have.retain(|_, t| t.picture.is_some());
    }
}

impl Ui {
    /// What was missing in the last painting, the first first.
    pub fn missing(&self) -> Vec<Wish> {
        let mut all = self.thumbs.borrow().missing.clone();
        all.iter_mut().for_each(|w| if let Shown::Song(song) = &w.of { w.others = self.album_of(song) });
        all
    }

    pub fn set_thumb(&mut self, key: (String, u32), picture: Option<Pixmap>) {
        if let Some(name) = key.0.strip_prefix(flow::OURS) {
            return self.set_flow_cover(name, key.1, picture);
        }
        let mut t = self.thumbs.borrow_mut();
        t.bytes += size(&picture);
        let now = self.motion.clock;
        if picture.is_some() && !self.motion.calm {
            t.until = Some(now + COMES);
        }
        let used = t.paint;
        if let Some(old) = t.have.insert(key, Thumb { picture, fitted: None, came: now, used }) {
            t.bytes -= size(&old.picture) + size(&old.fitted);
        }
        if t.bytes as f32 > MOST * self.scale * self.scale {
            // Those that weren't seen for the longest time go.
            let mut all: Vec<u64> = t.have.values().map(|t| t.used).collect();
            all.sort_unstable();
            let middle = all[all.len() / 2].min(used.saturating_sub(1));
            t.have.retain(|_, t| t.used > middle);
            t.bytes = t.have.values().map(|t| size(&t.picture) + size(&t.fitted)).sum();
        }
    }

    /// The picture of a song's album in `r`, or a note until it is there. True if it is there.
    pub(super) fn paint_thumb(&self, c: &mut Canvas, song: &Arc<Track>, r: Rect, radius: f32) -> bool {
        let mut t = self.thumbs.borrow_mut();
        let (paint, key, radius) = (t.paint, (key(song), r.w as u32 | (self.look.shape() as u32) << 16), radius * self.scale);
        let mut shows = 0.0;
        if let Some(thumb) = t.have.get_mut(&key) {
            thumb.used = paint;
            if thumb.picture.is_some() {
                shows = if self.motion.calm { 1.0 } else { soft((self.motion.clock.saturating_duration_since(thumb.came).as_secs_f32() / COMES.as_secs_f32()).min(1.0)) };
            }
        } else if !t.missing.iter().any(|m| m.key == key) {
            t.missing.push(Wish { key: key.clone(), shape: self.look.shape(), radius, of: Shown::Song(song.clone()), others: vec![] });
        }
        if shows < 1.0 && self.look.is_classic() {
            self.no_cover(c, r);
        } else if shows < 1.0 {
            c.round(r, radius, self.look.panel);
            c.icon(Icon::Note, r, r.w * 0.45, self.look.faint.alpha(0.8));
        }
        if let Some(picture) = t.have.get(&key).and_then(|t| t.picture.as_ref()) {
            c.image_inside(picture, r.x, r.y, shows);
        }
        self.deeper(c, r);
        shows > 0.0
    }

    /// Something with the big picture of a song, if it happens to be there.
    pub(super) fn shown_cover<T>(&self, song: &Track, look: impl FnOnce(&Pixmap) -> T) -> Option<T> {
        self.thumbs.borrow().have.get(&self.big_key(song)).and_then(|t| t.picture.as_ref()).map(look)
    }

    /// Those that are missing may be looked for now.
    pub fn look_for_covers(&mut self) {
        self.thumbs.borrow_mut().look_again();
        self.flow_cover_came("");
    }

    /// All are to be read again.
    pub fn forget_covers(&mut self) {
        let mut t = self.thumbs.borrow_mut();
        t.have.clear();
        t.bytes = 0;
        drop(t);
        if let Some(flow) = &mut self.flow {
            flow.forget_covers();
        }
    }

    /// The cover of an album has come from the internet: what stood for it goes.
    pub fn cover_came(&mut self, album: &str) {
        self.thumbs.borrow_mut().have.retain(|(name, _), t| t.picture.is_some() || !name.ends_with(album));
        self.flow_cover_came(album);
    }

    fn big_key(&self, song: &Track) -> (String, u32) {
        (key(song), (BIG * self.scale).round() as u32)
    }

    pub(super) fn has_cover(&self, song: &Track) -> bool {
        self.thumbs.borrow().have.get(&self.big_key(song)).is_some_and(|t| t.picture.is_some())
    }

    /// Something with the big picture of a song's album. None if it isn't there: then it is wanted.
    pub(super) fn with_cover<T>(&self, song: &Arc<Track>, look: impl FnOnce(&Pixmap) -> T) -> Option<T> {
        self.with_big(|| self.big_wish(song), look)
    }

    fn big_wish(&self, song: &Arc<Track>) -> Wish {
        Wish { key: self.big_key(song), shape: Shape::Round, radius: 0.0, of: Shown::Song(song.clone()), others: vec![] }
    }

    /// The same of whatever has a picture.
    pub(super) fn with_big<T>(&self, wish: impl Fn() -> Wish, look: impl FnOnce(&Pixmap) -> T) -> Option<T> {
        let (mut t, wish) = (self.thumbs.borrow_mut(), wish());
        let paint = t.paint;
        if let Some(thumb) = t.have.get_mut(&wish.key) {
            thumb.used = paint;
            return thumb.picture.as_ref().map(look);
        }
        if !t.missing.iter().any(|m| m.key == wish.key) {
            t.missing.push(wish);
        }
        None
    }

    /// The same picture in any size. `under` paints what is there as long as it isn't; how much of it is there.
    pub(super) fn paint_cover(&self, c: &mut Canvas, song: Option<&Arc<Track>>, r: Rect, radius: f32, light: f32, under: impl FnOnce(&mut Canvas)) -> f32 {
        match song {
            Some(song) => self.paint_big(c, || self.big_wish(song), r, radius, light, under),
            None => {
                under(c);
                0.0
            }
        }
    }

    pub(super) fn paint_big(&self, c: &mut Canvas, wish: impl Fn() -> Wish, r: Rect, radius: f32, light: f32, under: impl FnOnce(&mut Canvas)) -> f32 {
        let key = wish().key;
        let came = self.with_big(&wish, |_| ()).and_then(|_| self.thumbs.borrow().have.get(&key).map(|t| t.came));
        let shows = came.map_or(0.0, |came| if self.motion.calm { 1.0 } else { soft((self.motion.clock.saturating_duration_since(came).as_secs_f32() / COMES.as_secs_f32()).min(1.0)) });
        if shows < 1.0 {
            under(c);
        }
        if shows <= 0.0 {
            return 0.0;
        }
        if light > 0.0 {
            if let Some(Some(big)) = self.with_big(&wish, |p| fitted(p, r.w as u32, self.look.shape(), radius, light)) {
                c.image_inside(&big, r.x, r.y, shows);
            }
            return shows;
        }
        let t = &mut *self.thumbs.borrow_mut();
        if let Some(thumb) = t.have.get_mut(&key) {
            if thumb.fitted.as_ref().is_none_or(|p| p.width() != r.w as u32) {
                t.bytes -= size(&thumb.fitted);
                thumb.fitted = thumb.picture.as_ref().and_then(|p| fitted(p, r.w as u32, self.look.shape(), radius, 0.0));
                t.bytes += size(&thumb.fitted);
            }
            if let Some(picture) = &thumb.fitted {
                c.image_inside(picture, r.x, r.y, shows);
            }
        }
        shows
    }

    /// One that is there already, on its way from one place to another.
    pub(super) fn paint_shown(&self, c: &mut Canvas, song: &Arc<Track>, r: Rect, radius: f32, shows: f32) {
        if let Some(Some(picture)) = self.with_cover(song, |p| fitted(p, r.w as u32, self.look.shape(), radius, 0.0)) {
            c.image(&picture, r.x, r.y, shows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ipod_may_have_none_where_this_computer_has_one() {
        let of = |path: &str, album: &str| {
            let mut t = Track::named("a", "Verges", album);
            t.path = path.into();
            key(&t)
        };
        let (here, there) = (of("Z:/Music/a.mp3", "Drive"), of("X:/iPod_Control/Music/F00/A.mp3", "Drive"));
        assert_ne!(here, there);
        assert_eq!((of("Y:/b.mp3", "Drive"), of("X:/iPod_Control/Music/F07/B.mp3", "Drive")), (here, there));
        assert_ne!(of("Z:/a.mp3", ""), of("Z:/b.mp3", ""));
    }
}
