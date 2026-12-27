//! A text of several lines that can be changed. Its letters are in a [`Field`]; here is where they stand.

use super::field::{Field, Go};
use super::*;

const LINE_HIGH: f32 = 20.0;

pub(super) struct Pad {
    pub field: Field,
    /// Which letter each line begins with, and how far from the left each place between its letters is. Empty until
    /// it is painted.
    lines: Vec<(usize, Vec<f32>)>,
    /// So many pixels are above what is seen; and so much is seen.
    away: f32,
    high: f32,
    /// Up and down go straight, over short lines too.
    goal: Option<f32>,
    /// The caret has moved: it is to be seen.
    moved: bool,
}

impl Pad {
    pub fn new(text: &str) -> Pad {
        let mut field = Field::long(text);
        field.put(0, false);
        Pad { field, lines: vec![], away: 0.0, high: 0.0, goal: None, moved: true }
    }

    /// Any change to it goes through here.
    pub fn write(&mut self, text: &str) {
        self.field.write(text);
        self.changed();
    }

    pub fn erase(&mut self, forward: bool, word: bool) {
        self.field.erase(forward, word);
        self.changed();
    }

    pub fn changed(&mut self) {
        self.lines.clear();
        (self.goal, self.moved) = (None, true);
    }

    fn line_of(&self, at: usize) -> usize {
        self.lines.iter().rposition(|(from, _)| *from <= at).unwrap_or(0)
    }

    /// The place in a line that is nearest. Behind the last letter of a line that goes on in the next one is already there.
    fn near(&self, line: usize, x: f32) -> usize {
        let Some((from, stops)) = self.lines.get(line) else { return 0 };
        let x = x.min(stops[stops.len() - 1]);
        let i = stops.iter().enumerate().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).map_or(0, |s| s.0);
        let goes_on = self.lines.get(line + 1).is_some_and(|next| next.0 == from + stops.len() - 1);
        from + if goes_on { i.min(stops.len().saturating_sub(2)) } else { i }
    }

    pub fn click(&mut self, (x, y): (f32, f32), more: bool, scale: f32) {
        let line = ((y + self.away) / (LINE_HIGH * scale)).max(0.0) as usize;
        let at = self.near(line.min(self.lines.len().saturating_sub(1)), x);
        self.field.put(at, more);
        (self.goal, self.moved) = (None, true);
    }

    pub fn click_twice(&mut self) {
        let at = self.field.caret();
        self.field.put((at + 1).min(self.field.text().chars().count()), false);
        self.field.go(Go::Left, false, true);
        self.field.go(Go::Right, true, true);
        let word = self.field.selected();
        let end = self.field.selection().0 + word.trim_end().chars().count();
        self.field.put(end, true);
        self.moved = true;
    }

    /// True if the key means something here.
    pub fn key(&mut self, key: Key, shift: bool, control: bool) -> bool {
        let caret = self.field.caret();
        let line = self.line_of(caret);
        let page = ((self.high / LINE_HIGH) as usize).max(2) - 1;
        let to = match key {
            Key::Up => line.checked_sub(1),
            Key::Down => Some(line + 1),
            Key::PageUp => Some(line.saturating_sub(page)),
            Key::PageDown => Some((line + page).min(self.lines.len().saturating_sub(1))),
            _ => {
                match key {
                    Key::Left => self.field.go(Go::Left, shift, control),
                    Key::Right => self.field.go(Go::Right, shift, control),
                    Key::Home if control => self.field.go(Go::Home, shift, false),
                    Key::End if control => self.field.go(Go::End, shift, false),
                    Key::Home => self.field.put(self.near(line, 0.0), shift),
                    Key::End => self.field.put(self.near(line, f32::MAX), shift),
                    Key::Enter => self.write("\n"),
                    Key::Space => self.write(" "),
                    Key::Backspace => self.erase(false, control),
                    Key::Delete => self.erase(true, control),
                    Key::All => self.field.all(),
                    _ => return false,
                }
                (self.goal, self.moved) = (None, true);
                return true;
            }
        };
        let x = self.goal.or_else(|| self.lines.get(line).and_then(|(from, stops)| stops.get(caret - from).copied())).unwrap_or(0.0);
        let at = match to {
            None => 0,
            Some(i) if i >= self.lines.len() => self.field.text().chars().count(),
            Some(i) => self.near(i, x),
        };
        self.field.put(at, shift);
        (self.goal, self.moved) = (Some(x), true);
        true
    }

    /// Up is positive.
    pub fn scroll(&mut self, by: f32, scale: f32) {
        self.away = (self.away - by).clamp(0.0, self.most(scale));
    }

    fn most(&self, scale: f32) -> f32 {
        (self.lines.len() as f32 * LINE_HIGH * scale - self.high * scale).max(0.0)
    }

    /// Where each line begins and ends, in a room so wide.
    fn lay(&mut self, wide: f32, measure: &mut dyn FnMut(&str) -> Vec<f32>) {
        let text = self.field.text();
        let mut from = 0;
        self.lines.clear();
        for part in text.split('\n') {
            let letters: Vec<char> = part.chars().collect();
            let stops = if letters.is_empty() { vec![0.0] } else { measure(part) };
            let mut a = 0;
            loop {
                let fits = (a..=letters.len()).take_while(|b| stops[*b] - stops[a] <= wide).last().unwrap_or(a);
                let b = if fits == letters.len() {
                    fits
                } else {
                    // After the last space that fits; a word longer than a line is cut.
                    (a + 1..=fits).rev().find(|b| letters[b - 1].is_whitespace()).unwrap_or(fits.max(a + 1))
                };
                self.lines.push((from + a, stops[a..=b].iter().map(|x| x - stops[a]).collect()));
                a = b;
                if a >= letters.len() {
                    break;
                }
            }
            from += letters.len() + 1;
        }
    }
}

impl Ui {
    pub(super) fn paint_pad(&self, c: &mut Canvas, pad: &mut Pad, r: Rect, on: bool) {
        let s = self.scale;
        c.round(r, 7.0 * s, self.look.card);
        c.outline(r, 7.0 * s, if on { self.look.accent } else { self.look.frame });
        let (inner, font, high) = (pad_room(r, s), self.font(14.0, Weight::Regular), LINE_HIGH * s);
        if pad.lines.is_empty() {
            let text = &mut *c.text;
            pad.lay(inner.w, &mut |part| text.stops(font, part));
        }
        pad.high = inner.h / s;
        let caret = pad.field.caret();
        let line = pad.line_of(caret);
        if std::mem::take(&mut pad.moved) {
            let y = line as f32 * high;
            pad.away = pad.away.min(y).max(y + high - inner.h);
        }
        pad.away = pad.away.clamp(0.0, pad.most(s)).round();
        let all = std::mem::replace(&mut c.clip, inner.inset(-2.0 * s, 0.0));
        let letters: Vec<char> = pad.field.text().chars().collect();
        let (a, b) = pad.field.selection();
        for (i, (from, stops)) in pad.lines.iter().enumerate() {
            let y = inner.y + i as f32 * high - pad.away;
            if y + high < inner.y || y > inner.bottom() {
                continue;
            }
            let to = from + stops.len() - 1;
            if on && a < b && a <= to && b > *from {
                let (x, end) = (stops[a.max(*from) - from], stops[b.min(to) - from]);
                // The end of a line that is selected, too, is seen as a little more.
                c.fill(Rect::new(inner.x + x, y, end - x + if b > to { 5.0 * s } else { 0.0 }, high), self.look.accent.alpha(0.5));
            }
            let text: String = letters[*from..to].iter().collect();
            c.text(font, &text, Rect::new(inner.x, y, stops[stops.len() - 1] + 4.0, high), self.look.text, Align::Left);
            if on && i == line {
                c.fill(Rect::new((inner.x + stops[caret - from]).round(), y + 2.0 * s, s.round().max(1.0), high - 4.0 * s), self.look.bright);
            }
        }
        c.clip = all;
        let most = pad.most(s);
        if most > 0.0 {
            let long = (r.h * inner.h / (inner.h + most)).max(24.0 * s);
            c.round(Rect::new(r.right() - 7.0 * s, r.y + 4.0 * s + (r.h - 8.0 * s - long) * pad.away / most, 4.0 * s, long), 2.0 * s, self.look.thumb);
        }
    }
}

/// Where its letters are.
pub(super) fn pad_room(r: Rect, s: f32) -> Rect {
    r.inset((10.0 * s).round(), (7.0 * s).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each letter is 10 wide.
    fn laid(text: &str) -> Pad {
        let mut pad = Pad::new(text);
        lay(&mut pad);
        pad.high = 60.0;
        pad
    }

    fn lay(pad: &mut Pad) {
        pad.lay(60.0, &mut |part| (0..=part.chars().count()).map(|i| i as f32 * 10.0).collect());
    }

    fn lines(pad: &Pad) -> Vec<String> {
        let letters: Vec<char> = pad.field.text().chars().collect();
        pad.lines.iter().map(|(from, stops)| letters[*from..from + stops.len() - 1].iter().collect()).collect()
    }

    #[test]
    fn lines_and_the_way_through_them() {
        let mut pad = laid("egy kettő három\n\nabcdefghij\nvége");
        assert_eq!(lines(&pad), ["egy ", "kettő ", "három", "", "abcdef", "ghij", "vége"]);
        let mut go = |key, shift| {
            pad.key(key, shift, false);
            pad.field.caret()
        };
        // Straight down over short lines, and to the last letter from the last line.
        assert_eq!([Key::Right, Key::Right, Key::Right].map(|k| go(k, false)), [1, 2, 3]);
        assert_eq!([Key::Down, Key::Down, Key::Down, Key::Down, Key::Down].map(|k| go(k, false)), [7, 13, 16, 20, 26]);
        assert_eq!([Key::End, Key::Down, Key::Down, Key::Up].map(|k| go(k, false)), [27, 32, 32, 27]);
        // The end of a line that goes on is before its last letter: behind it is the next line.
        assert_eq!([Key::Up, Key::End, Key::Home, Key::PageUp, Key::Up, Key::Up, Key::Up].map(|k| go(k, false)), [21, 22, 17, 10, 4, 0, 0]);
        assert_eq!((go(Key::Down, true), pad.field.selected().as_str()), (4, "egy "));
        pad.click((1000.0, 25.0), false, 1.0);
        assert_eq!(pad.field.caret(), 9);
        pad.click((12.0, 1000.0), true, 1.0);
        assert_eq!(pad.field.selected(), " három\n\nabcdefghij\nv");
        pad.write("X\r\nY");
        assert!(pad.lines.is_empty());
        lay(&mut pad);
        assert_eq!(lines(&pad), ["egy ", "kettőX", "Yége"]);
        pad.key(Key::Enter, false, false);
        pad.key(Key::Backspace, false, false);
        lay(&mut pad);
        pad.key(Key::Up, false, false);
        pad.click((25.0, 45.0), false, 1.0);
        pad.click_twice();
        assert_eq!(pad.field.selected(), "Yége");
        assert!(!pad.key(Key::Escape, false, false) && !pad.key(Key::Tab, false, false));
        // Nothing in it at all, and only an end of a line.
        let mut none = laid("");
        assert!(none.key(Key::Down, false, false) && none.key(Key::End, false, false) && none.key(Key::PageUp, false, false) && none.field.caret() == 0);
        assert_eq!((lines(&none).len(), lines(&laid("\n")).len()), (1, 2));
    }
}
