//! Small pictures of songs and albums. Which ones are missing is known after each painting; they come a little later.

use super::*;

/// So many bytes of them are kept.
const MOST: usize = 72 << 20;
const COMES: Duration = Duration::from_millis(220);

/// A picture that is missing: what it is known by, how big in pixels and how round, and a song that has it.
#[derive(Clone, Debug)]
pub struct Wish {
    pub key: (String, u32),
    pub radius: f32,
    pub song: Arc<Track>,
}

struct Thumb {
    /// None if there is none.
    picture: Option<Pixmap>,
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
}

/// Songs of one album have one picture; without an album each has its own.
fn key(song: &Track) -> String {
    if song.album.is_empty() { song.path.to_string_lossy().into_owned() } else { album_key(song) }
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
    }

    /// Those that had none may have one now.
    pub fn look_again(&mut self) {
        self.have.retain(|_, t| t.picture.is_some());
    }
}

impl Ui {
    /// What was missing in the last painting, the first first.
    pub fn missing(&self) -> Vec<Wish> {
        self.thumbs.borrow().missing.clone()
    }

    pub fn set_thumb(&mut self, key: (String, u32), picture: Option<Pixmap>) {
        let mut t = self.thumbs.borrow_mut();
        let size = |p: &Option<Pixmap>| p.as_ref().map_or(0, |p| p.data().len());
        t.bytes += size(&picture);
        let now = self.motion.clock;
        if picture.is_some() && !self.motion.calm {
            t.until = Some(now + COMES);
        }
        let used = t.paint;
        if let Some(old) = t.have.insert(key, Thumb { picture, came: now, used }) {
            t.bytes -= size(&old.picture);
        }
        if t.bytes > MOST {
            // Those that weren't seen for the longest time go.
            let mut all: Vec<u64> = t.have.values().map(|t| t.used).collect();
            all.sort_unstable();
            let middle = all[all.len() / 2].min(used.saturating_sub(1));
            t.have.retain(|_, t| t.used > middle);
            t.bytes = t.have.values().map(|t| size(&t.picture)).sum();
        }
    }

    /// The picture of a song's album in `r`, or a note until it is there. True if it is there.
    pub(super) fn paint_thumb(&self, c: &mut Canvas, song: &Arc<Track>, r: Rect, radius: f32) -> bool {
        let mut t = self.thumbs.borrow_mut();
        let (paint, key, radius) = (t.paint, (key(song), r.w as u32), radius * self.scale);
        let mut shows = 0.0;
        if let Some(thumb) = t.have.get_mut(&key) {
            thumb.used = paint;
            if thumb.picture.is_some() {
                shows = if self.motion.calm { 1.0 } else { soft((self.motion.clock.saturating_duration_since(thumb.came).as_secs_f32() / COMES.as_secs_f32()).min(1.0)) };
            }
        } else if !t.missing.iter().any(|m| m.key == key) {
            t.missing.push(Wish { key: key.clone(), radius, song: song.clone() });
        }
        if shows < 1.0 {
            c.round(r, radius, PANEL);
            c.icon(Icon::Note, r, r.w * 0.45, FAINT.alpha(0.8));
        }
        if let Some(picture) = t.have.get(&key).and_then(|t| t.picture.as_ref()) {
            c.image_inside(picture, r.x, r.y, shows);
        }
        shows > 0.0
    }
}
