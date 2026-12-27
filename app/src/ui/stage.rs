//! The words of the song that plays, over the list. The line that is sung is bright and stays at one height; a click on
//! a line goes there.

use super::*;
use crate::lyrics::{Answer, Other, Sheet};

/// The line that is sung is this far down.
const HEIGHT: f32 = 0.42;
/// So long the wheel has it, before it goes back to what is sung.
const FREE: Duration = Duration::from_secs(4);
/// From one line to the next.
const HANDS_OVER: Duration = Duration::from_millis(320);

enum Words {
    Looking,
    Nothing(&'static str),
    Found(Sheet),
}

/// One line, or several if it is long.
struct Row {
    y: f32,
    h: f32,
    parts: Vec<String>,
}

/// What the picture was made for: the how manyth cover, and how big.
type For = (u64, u32, u32);

pub struct Stage {
    words: Words,
    /// It is on its way out.
    closing: bool,
    /// They come so many seconds later than they say.
    shift: f64,
    /// Others that somebody can choose from.
    others: Vec<Other>,
    sung: Option<usize>,
    before: Option<usize>,
    since: Option<Instant>,
    /// Laid out for this width and size of the letters.
    rows: Vec<Row>,
    laid: (f32, Option<Font>),
    scroll: f32,
    /// Where the wheel wants it, and since when.
    free: Option<(f32, Instant)>,
    /// It wasn't seen yet: no need to scroll there.
    fresh: bool,
    /// What is behind the words: the cover, and its colors around it. And that of the song before, while it goes.
    back: Option<(For, Pixmap)>,
    old: Option<Pixmap>,
}

impl Stage {
    /// The window has other colors.
    pub(super) fn forget_back(&mut self) {
        (self.back, self.old) = (None, None);
    }

    fn new() -> Stage {
        Stage { words: Words::Looking, closing: false, shift: 0.0, others: vec![], sung: None, before: None, since: None, rows: vec![], laid: (0.0, None), scroll: 0.0, free: None, fresh: true, back: None, old: None }
    }

    fn sheet(&self) -> Option<&Sheet> {
        if let Words::Found(sheet) = &self.words { Some(sheet) } else { None }
    }

    #[cfg(test)]
    pub fn sung(&self) -> Option<usize> {
        self.sung
    }

    fn is_timed(&self) -> bool {
        self.sheet().is_some_and(|s| s.timed)
    }

    fn set(&mut self, words: Words) {
        self.words = words;
        (self.sung, self.before, self.since, self.free, self.fresh, self.laid) = (None, None, None, None, true, (0.0, None));
        self.rows.clear();
    }

    fn high(&self) -> f32 {
        self.rows.last().map_or(0.0, |r| r.y + r.h)
    }

    /// Between which places it can be scrolled in a room so high.
    fn range(&self, room: f32) -> (f32, f32) {
        match (self.rows.first(), self.rows.last()) {
            (Some(a), Some(b)) if self.is_timed() => (a.y + a.h / 2.0, b.y + b.h / 2.0),
            _ => (0.0, (self.high() - room).max(0.0)),
        }
    }
}

/// Where things are on it.
struct Spots {
    all: Rect,
    /// None if there is only room for the words.
    cover: Option<Rect>,
    words: Rect,
    close: Rect,
    more: Rect,
    /// Sooner, by how much, later.
    shift: [Rect; 3],
    look: Rect,
}

impl Ui {
    /// The words are to be seen.
    pub fn has_stage(&self) -> bool {
        self.stage.as_ref().is_some_and(|s| !s.closing)
    }

    pub(super) fn open_stage(&mut self, acts: &mut Vec<Act>) {
        self.flyout = None;
        if self.has_stage() {
            return self.close_stage();
        }
        (self.stage, self.typing) = (Some(Stage::new()), false);
        self.no_words();
        acts.push(Act::Words(false));
    }

    pub(super) fn close_stage(&mut self) {
        if self.motion.calm {
            self.stage = None;
        } else if let Some(stage) = &mut self.stage {
            stage.closing = true;
        }
    }

    /// For a picture.
    pub fn show_words(&mut self, answer: Answer) {
        self.open_stage(&mut vec![]);
        self.set_words(answer, 0.2);
        self.step_stage(Duration::ZERO);
    }

    /// Another song: what there was isn't for it. True if its words are wanted.
    pub fn no_words(&mut self) -> bool {
        let song = self.now.track.is_some();
        if let Some(stage) = &mut self.stage {
            stage.set(if song { Words::Looking } else { Words::Nothing(t("Play a song to see its lyrics.")) });
            stage.others.clear();
        }
        self.has_stage() && song
    }

    pub fn set_words(&mut self, answer: Answer, shift: f64) {
        let Some(stage) = &mut self.stage else { return };
        stage.shift = shift;
        stage.set(match answer {
            Answer::Found(sheet) => Words::Found(sheet),
            Answer::Nothing => Words::Nothing(t("No lyrics found for this song.")),
            Answer::NotAsked => Words::Nothing(t("There are no lyrics in this song's file.")),
            Answer::Unheard => Words::Nothing(t("The lyrics couldn't be looked up. Is there internet?")),
        });
    }


    /// Several to choose from: in a menu.
    pub fn set_others(&mut self, others: Vec<Other>) {
        if !self.has_stage() || self.is_asking() {
            return;
        }
        if others.is_empty() {
            return self.say(t("There are no other lyrics for this song").into());
        }
        let more = self.spots_on_stage().more;
        self.message = None;
        self.menu_of_words((more.x, more.bottom() + 4.0 * self.scale), &others);
        if let Some(stage) = &mut self.stage {
            stage.others = others;
        }
    }

    pub(super) fn other_words(&mut self, i: usize, acts: &mut Vec<Act>) {
        if let Some(other) = self.stage.as_mut().and_then(|s| s.others.drain(..).nth(i)) {
            acts.push(Act::WordsChoose(other.text));
        }
    }

    fn spots_on_stage(&self) -> Spots {
        let s = |v: f32| (v * self.scale).round();
        let all = self.places().card;
        let wide = all.w >= s(680.0);
        let left = if wide { (all.w * 0.42).clamp(s(280.0), s(560.0)).round() } else { 0.0 };
        let cover = wide.then(|| {
            let size = (left - s(72.0)).min(all.h - s(150.0)).max(s(120.0)).round();
            Rect::new(all.x + ((left - size) / 2.0).round(), all.y + ((all.h - size - s(64.0)) / 2.0).round(), size, size)
        });
        let from = all.x + left + s(if wide { 12.0 } else { 34.0 });
        let words = Rect::new(from, all.y, (all.right() - s(34.0) - from).min(s(760.0)), all.h);
        let top = |x: f32, w: f32| Rect::new(all.right() - s(x), all.y + s(12.0), s(w), s(30.0));
        let look = Rect::new(words.x, (all.y + all.h * HEIGHT + s(28.0)).round(), s(190.0), s(34.0));
        Spots { all, cover, words, close: top(44.0, 30.0), more: top(78.0, 30.0), shift: [top(204.0, 30.0), top(174.0, 60.0), top(114.0, 30.0)], look }
    }

    /// In the old look the words are in a white field.
    fn white_field(&self, at: &Spots) -> Rect {
        let s = |v: f32| (v * self.scale).round();
        Rect::new(at.words.x - s(14.0), at.all.y + s(50.0), at.words.w + s(28.0), at.all.h - s(66.0))
    }

    /// Where a button of it is.
    pub(super) fn stage_spot(&self, hit: Hit) -> Rect {
        let at = self.spots_on_stage();
        if let Hit::Shift(i) = hit { at.shift[i as usize] } else { at.more }
    }

    /// They may only be looked for if it is allowed.
    fn can_allow(&self, stage: &Stage) -> bool {
        !self.online && self.now.track.is_some() && matches!(stage.words, Words::Nothing(_))
    }

    pub(super) fn stage_hit(&self, p: (f32, f32)) -> Hit {
        let (Some(stage), at) = (&self.stage, self.spots_on_stage()) else { return Hit::None };
        match () {
            () if at.close.has(p) => Hit::StageClose,
            () if at.more.has(p) && self.now.track.is_some() => Hit::StageMore,
            () if stage.is_timed() && let Some(i) = at.shift.iter().position(|r| r.has(p)) => Hit::Shift(i as u8),
            () if self.can_allow(stage) && at.look.has(p) => Hit::WordsOn,
            // In the old look they are only seen inside their field.
            () if stage.is_timed() && at.words.has(p) && (!self.look.is_classic() || self.white_field(&at).has(p)) => {
                let y = p.1 - self.words_top(&at, stage);
                let row = stage.rows.iter().position(|r| (r.y - 6.0 * self.scale..r.y + r.h + 6.0 * self.scale).contains(&y) && !r.parts.is_empty());
                row.map_or(Hit::Stage, |i| Hit::Word(i as u16))
            }
            () => Hit::Stage,
        }
    }

    pub(super) fn click_stage(&mut self, hit: Hit, acts: &mut Vec<Act>) {
        let Some(stage) = &mut self.stage else { return };
        match hit {
            Hit::StageClose => self.close_stage(),
            Hit::StageMore => {
                let more = self.spots_on_stage().more;
                self.menu_of_stage((more.x, more.bottom() + 4.0 * self.scale));
            }
            Hit::Shift(i) => {
                // Hundredths of a second, or 0.2 five times isn't 1.
                let shift = if i == 1 { 0.0 } else { ((stage.shift + if i == 0 { -0.2 } else { 0.2 }) * 100.0).round() / 100.0 };
                stage.shift = shift.clamp(-30.0, 30.0);
                acts.push(Act::WordsShift(stage.shift));
            }
            Hit::Word(i) => {
                if let Some(at) = stage.sheet().and_then(|s| s.lines.get(i as usize)).map(|l| l.at + stage.shift) {
                    stage.free = None;
                    acts.push(Act::Seek(at.max(0.0)));
                }
            }
            Hit::WordsOn => {
                self.online = true;
                acts.push(Act::Online);
            }
            _ => {}
        }
    }

    pub(super) fn stage_key(&mut self, key: Key, acts: &mut Vec<Act>) {
        let louder = |by: f32| Act::Volume((self.now.volume + by).clamp(0.0, 1.0));
        match key {
            Key::Up => acts.push(louder(0.05)),
            Key::Down => acts.push(louder(-0.05)),
            Key::PageUp => self.scroll_words(4.0),
            Key::PageDown => self.scroll_words(-4.0),
            Key::Space => self.play_or_pause(acts),
            Key::Left => acts.push(Act::Seek((self.now.at - 5.0).max(0.0))),
            Key::Right => acts.push(Act::Seek(self.now.at + 5.0)),
            Key::Escape | Key::Backspace => self.close_stage(),
            Key::Find => {
                self.close_stage();
                self.typing = true;
            }
            _ => {}
        }
    }

    /// Up is positive, as with the wheel.
    pub(super) fn scroll_words(&mut self, steps: f32) {
        let (now, by, room) = (self.motion.clock, steps * 96.0 * self.scale, self.room_for_words());
        if let Some(stage) = &mut self.stage {
            let (first, last) = stage.range(room);
            let at = stage.free.map_or(stage.scroll, |f| f.0);
            stage.free = Some(((at - by).clamp(first, last), now));
        }
    }

    /// For words without times: the height that they are seen in.
    fn room_for_words(&self) -> f32 {
        self.places().card.h - 110.0 * self.scale
    }

    /// Where the first line would be.
    fn words_top(&self, at: &Spots, stage: &Stage) -> f32 {
        (at.all.y + if stage.is_timed() { at.all.h * HEIGHT } else { 60.0 * self.scale } - stage.scroll).round()
    }

    /// As with all that moves: whether it has to be painted, and when to look again.
    pub(super) fn step_stage(&mut self, passed: Duration) -> (bool, Option<Duration>) {
        let (now, at, playing, calm, room) = (self.motion.clock, self.now.at, self.now.playing, self.motion.calm, self.room_for_words());
        let Some(stage) = &mut self.stage else { return (false, None) };
        let mut again = None;
        let mut dirty = false;
        let mut soon = |after: Duration| again = Some(again.map_or(after, |a: Duration| a.min(after)));
        if stage.is_timed() {
            let time = at - stage.shift;
            let lines = &stage.sheet().expect("it is timed").lines;
            // Several may begin at once: a voice behind another. The first of them is the one to look at.
            let next = lines.partition_point(|l| l.at <= time);
            let sung = next.checked_sub(1).map(|last| lines.partition_point(|l| l.at < lines[last].at));
            if let Some(line) = lines.get(next).filter(|_| playing) {
                soon(Duration::from_secs_f64((line.at - time).clamp(0.005, 60.0)));
            }
            if sung != stage.sung {
                (stage.before, stage.sung, stage.since) = (stage.sung, sung, Some(now));
                dirty = true;
            }
            if let Some(since) = stage.since {
                dirty = true;
                if calm || now.saturating_duration_since(since) >= HANDS_OVER {
                    (stage.before, stage.since) = (None, None);
                } else {
                    soon(motion::FRAME);
                }
            }
            if let Some((_, since)) = stage.free {
                let left = FREE.saturating_sub(now.saturating_duration_since(since));
                if left.is_zero() { stage.free = None } else { soon(left) }
            }
        }
        let (first, last) = stage.range(room);
        let follows = stage.sung.and_then(|i| stage.rows.get(i)).map_or(first, |r| r.y + r.h / 2.0);
        let target = stage.free.map_or(if stage.is_timed() { follows } else { stage.scroll }, |f| f.0).clamp(first, last.max(first));
        if stage.scroll != target && !stage.rows.is_empty() {
            let away = target - stage.scroll;
            // Under the wheel it is quick; from line to line it takes its time.
            let slow = if stage.free.is_some() { 0.05 } else { 0.16 };
            stage.scroll = if away.abs() < 0.5 || calm || stage.fresh { target } else { stage.scroll + away * (1.0 - (-passed.as_secs_f32().min(0.05) / slow).exp()) };
            dirty = true;
            soon(motion::FRAME);
        }
        stage.fresh &= stage.rows.is_empty();
        (dirty, again)
    }

    fn lay_words(&self, c: &mut Canvas, stage: &mut Stage, at: &Spots) -> Font {
        let timed = stage.is_timed();
        let size = (at.all.h / self.scale / 18.0).clamp(26.0, 40.0) * if at.words.w < 420.0 * self.scale { 0.8 } else { 1.0 };
        let font = self.font(if timed { size } else { (size * 0.62).max(18.0) }, Weight::Semibold);
        let laid = (at.words.w, Some(font));
        if stage.laid != laid {
            let (high, gap) = (font.0 as f32 * 1.28, font.0 as f32 * if timed { 0.62 } else { 0.3 });
            let mut y = 0.0;
            let lines = stage.sheet().map_or(&[][..], |s| &s.lines);
            let rows = lines.iter().map(|line| {
                let parts = wrap(c, font, &line.text, at.words.w);
                let h = if parts.is_empty() { high * 0.5 } else { high * parts.len() as f32 };
                let row = Row { y, h, parts };
                y += h + gap;
                row
            });
            stage.rows = rows.collect();
            stage.laid = laid;
            stage.fresh = true;
        }
        font
    }

    pub(super) fn paint_stage(&mut self, c: &mut Canvas) {
        let Some(mut stage) = self.stage.take() else { return };
        let (at, k) = (self.spots_on_stage(), self.motion.at(Thing::Stage, 1.0));
        self.make_back(c, &mut stage, &at);
        let font = self.lay_words(c, &mut stage, &at);
        if stage.fresh {
            // The first time: there at once.
            let (first, last) = stage.range(self.room_for_words());
            let sung = stage.sung.and_then(|i| stage.rows.get(i)).map_or(first, |r| r.y + r.h / 2.0);
            stage.scroll = if stage.is_timed() { sung } else { stage.scroll.clamp(first, last) };
        }
        c.veiled(at.all, k, 0.0, |c| self.paint_all_of_stage(c, &stage, &at, font));
        self.stage = Some(stage);
    }

    fn make_back(&self, c: &mut Canvas, stage: &mut Stage, at: &Spots) {
        let (s, w, h) = (self.scale, at.all.w as u32, at.all.h as u32);
        let made = (self.covers, w, h);
        if stage.back.as_ref().is_some_and(|b| b.0 == made) {
            if !self.motion.moves(Thing::Cover) {
                stage.old = None;
            }
            return;
        }
        let old = stage.back.take();
        stage.old = old.filter(|o| o.0.0 != made.0 && self.motion.moves(Thing::Cover)).map(|o| o.1);
        let old = self.look.is_classic();
        let plain = || {
            let mut plain = Pixmap::new(w, h)?;
            let gray = self.look.card;
            plain.fill(tiny_skia::Color::from_rgba8(gray.2, gray.1, gray.0, 255));
            Some(plain)
        };
        let Some(mut back) = (if old { plain() } else { wash(self.look.card, self.cover.as_ref(), w, h, at.cover.is_some()) }) else { return };
        if let (Some(r), Some(mut on)) = (at.cover, Canvas::new(back.data_mut(), w, h, c.text)) {
            let r = Rect::new(r.x - at.all.x, r.y - at.all.y, r.w, r.h);
            on.shape = self.look.shape();
            match self.cover.as_ref().and_then(|cover| picture(cover, r.w as u32, self.look.shape(), 12.0 * s)) {
                Some(big) => {
                    self.paint_shadow(&mut on, r, 12.0);
                    on.image(&big, r.x, r.y, 1.0);
                }
                None if old => self.no_cover(&mut on, r),
                None => {
                    on.round(r, 12.0 * s, self.look.panel.alpha(0.8));
                    on.icon(Icon::Note, r, r.w * 0.36, self.look.faint);
                }
            }
            self.deeper(&mut on, r);
        }
        stage.back = Some((made, back));
    }

    /// What is written there.
    fn stage_ink(&self) -> Color {
        if self.look.is_classic() { self.look.text } else { WHITE }
    }

    fn paint_all_of_stage(&self, c: &mut Canvas, stage: &Stage, at: &Spots, font: Font) {
        let (s, ink, old) = (self.scale, self.stage_ink(), self.look.is_classic());
        if let Some(old) = &stage.old {
            c.put(old, at.all.x, at.all.y);
        }
        if let Some((_, back)) = &stage.back {
            if stage.old.is_some() { c.image(back, at.all.x, at.all.y, self.motion.at(Thing::Cover, 1.0)) } else { c.put(back, at.all.x, at.all.y) }
        }
        if let (Some(r), Some(song)) = (at.cover, &self.now.track) {
            let k = self.motion.at(Thing::Title, 1.0);
            let rise = 7.0 * (1.0 - k) * s;
            c.text(self.font(19.0, Weight::Semibold), &song.title, Rect::new(r.x, r.bottom() + 16.0 * s + rise, r.w, 28.0 * s), ink.alpha(k), Align::Left);
            let second = [song.artist.as_str(), song.album.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  ·  ");
            c.text(self.font(14.0, Weight::Regular), &second, Rect::new(r.x, r.bottom() + 43.0 * s + rise, r.w, 22.0 * s), ink.alpha(0.65 * k), Align::Left);
        }
        c.corners(at.all, 10.0 * s, self.look.ground(self.scale));
        self.paint_words(c, stage, at, font);
        // The buttons at the top.
        let button = |c: &mut Canvas, hit: Hit, r: Rect, icon: Icon, size: f32| {
            if old {
                return self.old_tool(c, r.inset(2.0 * s, 2.0 * s), icon, size - 2.0, hit, false, false);
            }
            let r = self.pushed(r, hit);
            c.round(r, 8.0 * s, ink.alpha(0.07 + 0.11 * self.warm(hit)));
            c.icon(icon, r, size * s, ink.alpha(0.7 + 0.3 * self.warm(hit)));
        };
        button(c, Hit::StageClose, at.close, Icon::Clear, 15.0);
        if self.now.track.is_some() {
            button(c, Hit::StageMore, at.more, Icon::Dots, 15.0);
        }
        if stage.is_timed() {
            let all = Rect::new(at.shift[0].x, at.shift[0].y, at.shift[2].right() - at.shift[0].x, at.shift[0].h);
            if !old {
                c.round(all, 8.0 * s, ink.alpha(0.07));
            }
            for (i, r) in at.shift.iter().enumerate() {
                let warm = self.warm(Hit::Shift(i as u8));
                let r = &if old { self.plate_of(c, r.inset(0.0, 2.0 * s), self.pressed == Hit::Shift(i as u8), false, false) } else { *r };
                if !old {
                    c.round(*r, 8.0 * s, ink.alpha(0.11 * warm));
                }
                let text = match i {
                    0 => "−".to_string(),
                    1 if stage.shift == 0.0 => t("0 s").into(),
                    1 => say!("{} s", if stage.shift > 0.0 { "+" } else { "" }.to_string() + &dec(stage.shift, 1).replace('-', "−")),
                    _ => "+".into(),
                };
                c.text(self.font(if i == 1 { 12.5 } else { 17.0 }, Weight::Regular), &text, *r, ink.alpha(if old { 1.0 } else { 0.7 + 0.3 * warm }), Align::Centre);
            }
        }
    }

    fn paint_words(&self, c: &mut Canvas, stage: &Stage, at: &Spots, font: Font) {
        let (s, ink, old) = (self.scale, self.stage_ink(), self.look.is_classic());
        let field = self.white_field(at);
        if old {
            self.hollow(c, field);
        }
        let say = |c: &mut Canvas, text: &str| {
            let r = Rect::new(at.words.x, (at.all.y + at.all.h * HEIGHT - 20.0 * s).round(), at.words.w, 40.0 * s);
            c.text(self.font(if at.words.w < 420.0 * s { 15.0 } else { 18.0 }, Weight::Semibold), text, r, ink.alpha(0.6), Align::Left);
        };
        let sheet = match &stage.words {
            Words::Looking => return say(c, t("Looking for lyrics…")),
            Words::Nothing(text) => {
                say(c, text);
                if self.can_allow(stage) {
                    self.button(c, at.look, Some(Icon::Search), t("Look on the internet"), Hit::WordsOn, true, false);
                }
                return;
            }
            Words::Found(sheet) => sheet,
        };
        let top = self.words_top(at, stage);
        let high = font.0 as f32 * 1.28;
        let handed = stage.since.map_or(1.0, |since| soft((self.motion.clock.saturating_duration_since(since).as_secs_f32() / HANDS_OVER.as_secs_f32()).min(1.0)));
        let clip = std::mem::replace(&mut c.clip, if old { field.inset(2.0 * s, 2.0 * s) } else { Rect::new(at.all.x, at.all.y + 2.0 * s, at.all.w, at.all.h - 4.0 * s) });
        // All that begin with the one that is sung are sung with it.
        let with = |i: usize, sung: Option<usize>| sung.is_some_and(|n| i >= n && sheet.lines[i].at == sheet.lines[n].at);
        for (i, row) in stage.rows.iter().enumerate() {
            let y = top + row.y;
            if y + row.h < at.all.y || y > at.all.bottom() {
                continue;
            }
            let mut alpha = 0.86;
            if sheet.timed {
                let far = i.abs_diff(stage.sung.unwrap_or(0)) as f32;
                let mut rests = (0.52 - 0.06 * far).max(0.16);
                if stage.free.is_some() {
                    rests = rests.max(0.45);
                }
                let k = if with(i, stage.sung) { handed } else if with(i, stage.before) { 1.0 - handed } else { 0.0 };
                alpha = rests + (1.0 - rests) * k;
                if self.hover == Hit::Word(i as u16) {
                    alpha = alpha.max(0.82);
                }
            }
            // What is sung stands in a bar there.
            let is_sung = old && sheet.timed && with(i, stage.sung) && !row.parts.is_empty();
            if is_sung {
                let bar = Rect::new(field.x, y - 2.0 * s, field.w, row.h + 4.0 * s);
                c.round(bar, 0.0, if self.now.playing { self.look.accent } else { self.look.card });
            }
            // It fades towards the edges.
            let middle = y + row.h / 2.0;
            let edge = ((middle - at.all.y - 44.0 * s).min(at.all.bottom() - 14.0 * s - middle) / (70.0 * s)).clamp(0.0, 1.0);
            if row.parts.is_empty() && sheet.timed && with(i, stage.sung) {
                // Only music.
                c.icon(Icon::Note, Rect::new(at.words.x, y, font.0 as f32, row.h), font.0 as f32 * 0.8, ink.alpha(0.7 * handed * edge));
            }
            for (n, part) in row.parts.iter().enumerate() {
                let color = match () {
                    () if is_sung && self.now.playing => WHITE,
                    () if old => ink,
                    () => ink.alpha(alpha * edge),
                };
                c.text(font, part, Rect::new(at.words.x, y + n as f32 * high, at.words.w + 4.0, high), color, Align::Left);
            }
        }
        c.clip = clip;
    }
}

/// A line in as many as it takes. A word that is too long for one is cut off there.
pub(super) fn wrap(c: &mut Canvas, font: Font, text: &str, wide: f32) -> Vec<String> {
    let mut parts: Vec<String> = vec![];
    for word in text.split_whitespace() {
        if let Some(last) = parts.last_mut() {
            let longer = format!("{last} {word}");
            if c.text.width(font, &longer) as f32 <= wide {
                *last = longer;
                continue;
            }
        }
        parts.push(word.into());
    }
    parts
}

/// The colors of a cover, washed out over the whole of it: strongest where the cover is, if it is there.
fn wash(ground: Color, cover: Option<&RgbaImage>, w: u32, h: u32, at_left: bool) -> Option<Pixmap> {
    const N: usize = 10;
    let back = [ground.0, ground.1, ground.2].map(f32::from);
    let mut spots = [[back; N]; N];
    if let Some(cover) = cover {
        let small = image::imageops::resize(cover, N as u32, N as u32, image::imageops::FilterType::Triangle);
        let small = image::imageops::blur(&small, 1.1);
        for (x, y, p) in small.enumerate_pixels() {
            let [r, g, b, _] = p.0.map(f32::from);
            // In the middle of so many pixels all is a little gray.
            let gray = 0.299 * r + 0.587 * g + 0.114 * b;
            spots[y as usize][x as usize] = [r, g, b].map(|c| (gray + (c - gray) * 1.35).clamp(0.0, 255.0));
        }
    }
    let mut out = Pixmap::new(w, h)?;
    let place = |at: u32, all: u32| {
        let at = (at as f32 + 0.5) / all as f32 * (N - 1) as f32;
        let k = at.fract();
        (at as usize, (at as usize + 1).min(N - 1), k * k * (3.0 - 2.0 * k))
    };
    let strong = |x: u32| if at_left { 0.62 - 0.52 * ((x as f32 / w as f32 - 0.25) / 0.5).clamp(0.0, 1.0) } else { 0.3 };
    let across: Vec<_> = (0..w).map(|x| (place(x, w), strong(x))).collect();
    for (y, row) in out.data_mut().chunks_exact_mut(w as usize * 4).enumerate() {
        let (up, down, ky) = place(y as u32, h);
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let ((left, right, kx), strong) = across[x];
            // So soft a change shows steps, unless neighbors are rounded differently.
            let rounding = [[0.1, 0.6], [0.85, 0.35]][y % 2][x % 2];
            for (i, color) in back.iter().enumerate() {
                let over = |row: usize| spots[row][left][i] + (spots[row][right][i] - spots[row][left][i]) * kx;
                let c = over(up) + (over(down) - over(up)) * ky;
                pixel[2 - i] = ((color + (c - color) * strong) * 0.86 + rounding) as u8;
            }
            pixel[3] = 255;
        }
    }
    Some(out)
}
