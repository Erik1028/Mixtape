//! One line of text that can be changed: its letters, the caret, and what is selected.

#[derive(Clone, Debug, Default)]
pub(super) struct Field {
    letters: Vec<char>,
    /// Where it writes, and where the selection began: 0 is before the first letter.
    caret: usize,
    from: usize,
    /// No more letters than this are taken, and maybe only digits.
    most: usize,
    digits: bool,
    /// It may have several lines, see [`super::pad`].
    long: bool,
    /// How far from the left each place between letters is, in pixels; empty until it is painted.
    pub stops: Vec<f32>,
    /// So much is out of sight at the left.
    pub away: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Go {
    Left,
    Right,
    Home,
    End,
}

impl Field {
    /// All of it selected, so that typing replaces it.
    pub fn new(text: &str, most: usize, digits: bool) -> Field {
        let mut field = Field { letters: text.chars().collect(), most, digits, ..Field::default() };
        field.all();
        field
    }

    pub fn long(text: &str) -> Field {
        Field { letters: text.chars().collect(), most: 100_000, long: true, ..Field::default() }
    }

    /// The caret goes there; `more`: what is between is selected.
    pub fn put(&mut self, at: usize, more: bool) {
        self.caret = at.min(self.letters.len());
        if !more {
            self.none();
        }
    }

    pub fn text(&self) -> String {
        self.letters.iter().collect()
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    /// From where to where it is selected.
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.from), self.caret.max(self.from))
    }

    pub fn selected(&self) -> String {
        let (a, b) = self.selection();
        self.letters[a..b].iter().collect()
    }

    pub fn all(&mut self) {
        (self.from, self.caret) = (0, self.letters.len());
    }

    pub fn none(&mut self) {
        self.from = self.caret;
    }

    fn cut(&mut self, a: usize, b: usize) {
        self.letters.drain(a..b);
        (self.caret, self.from) = (a, a);
        self.stops.clear();
    }

    /// Instead of what is selected.
    pub fn write(&mut self, text: &str) {
        let takes = |c: &char| if self.digits { c.is_ascii_digit() } else { !c.is_control() || self.long && *c == '\n' };
        let new: Vec<char> = text.chars().map(|c| if c == '\t' && self.long { ' ' } else { c }).filter(takes).collect();
        if new.is_empty() {
            return;
        }
        let (a, b) = self.selection();
        self.cut(a, b);
        let room = self.most.saturating_sub(self.letters.len()).min(new.len());
        self.letters.splice(a..a, new[..room].iter().copied());
        (self.caret, self.from) = (a + room, a + room);
    }

    /// What is selected, or else the letter or the word before or after the caret.
    pub fn erase(&mut self, forward: bool, word: bool) {
        let (mut a, mut b) = self.selection();
        if a == b {
            let to = self.next(if forward { Go::Right } else { Go::Left }, word);
            (a, b) = (a.min(to), b.max(to));
        }
        self.cut(a, b);
    }

    fn next(&self, go: Go, word: bool) -> usize {
        let (n, at) = (self.letters.len(), self.caret);
        let space = |i: usize| self.letters[i].is_whitespace();
        match go {
            Go::Home => 0,
            Go::End => n,
            Go::Left if !word => at.saturating_sub(1),
            Go::Right if !word => (at + 1).min(n),
            Go::Left => {
                let end = (0..at).rev().find(|i| !space(*i)).map_or(0, |i| i + 1);
                (0..end).rev().find(|i| space(*i)).map_or(0, |i| i + 1)
            }
            Go::Right => {
                let end = (at..n).find(|i| space(*i)).unwrap_or(n);
                (end..n).find(|i| !space(*i)).unwrap_or(n)
            }
        }
    }

    /// `more`: what is between is selected.
    pub fn go(&mut self, go: Go, more: bool, word: bool) {
        let (a, b) = self.selection();
        // Out of a selection: to its end, on that side.
        self.caret = match go {
            Go::Left if !more && !word && a < b => a,
            Go::Right if !more && !word && a < b => b,
            _ => self.next(go, word),
        };
        if !more {
            self.none();
        }
    }

    /// The place nearest to `x`, from the field's left edge.
    fn at(&self, x: f32) -> usize {
        let x = x + self.away;
        let near = |(_, a): &(usize, &f32), (_, b): &(usize, &f32)| (*a - x).abs().total_cmp(&(*b - x).abs());
        self.stops.iter().enumerate().min_by(near).map_or(self.letters.len(), |(i, _)| i).min(self.letters.len())
    }

    pub fn click(&mut self, x: f32, more: bool) {
        self.caret = self.at(x);
        if !more {
            self.none();
        }
    }

    /// The word there.
    pub fn click_twice(&mut self, x: f32) {
        self.caret = (self.at(x) + 1).min(self.letters.len());
        self.caret = self.next(Go::Left, true);
        self.from = self.caret;
        self.caret = (self.from..self.letters.len()).find(|i| self.letters[*i].is_whitespace()).unwrap_or(self.letters.len());
    }

    /// Move the text so that the caret is seen in a field so wide.
    pub fn bring_up(&mut self, wide: f32) {
        let at = self.stops.get(self.caret).copied().unwrap_or(0.0);
        let most = (self.stops.last().copied().unwrap_or(0.0) - wide).max(0.0);
        self.away = self.away.clamp((at - wide).max(0.0), at.max(0.0)).min(most);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_erasing_and_going_about() {
        let mut f = Field::new("Őszi séta 東京", 20, false);
        assert_eq!((f.selected().as_str(), f.caret()), ("Őszi séta 東京", 12));
        f.go(Go::Left, false, false);
        assert_eq!((f.caret(), f.selected().as_str()), (0, ""));
        f.go(Go::Right, false, true);
        f.go(Go::Right, true, true);
        assert_eq!(f.selected(), "séta ");
        f.write("tél\n\t ");
        assert_eq!((f.text().as_str(), f.caret()), ("Őszi tél 東京", 9));
        f.erase(false, false);
        f.erase(false, true);
        f.erase(true, false);
        assert_eq!((f.text().as_str(), f.caret()), ("Őszi 京", 5));
        f.go(Go::Home, true, false);
        assert_eq!(f.selected(), "Őszi ");
        f.erase(true, false);
        f.erase(false, true); // nothing before it
        f.go(Go::End, false, false);
        f.erase(true, false);
        assert_eq!(f.text(), "京");
        f.write(&"x".repeat(50));
        assert_eq!((f.text().chars().count(), f.caret()), (20, 20));
        f.write(""); // nothing to paste: what is selected stays
        f.all();
        f.write("\r\n");
        assert_eq!(f.selected().len(), 22);

        let mut n = Field::new("1999", 4, true);
        n.write("2a0b05-7");
        assert_eq!(n.text(), "2005");
        n.write("1");
        assert_eq!(n.text(), "2005");
        n.all();
        n.erase(false, false);
        assert_eq!(n.text(), "");
    }

    #[test]
    fn with_the_mouse() {
        let mut f = Field::new("ab cde f", 99, false);
        f.click(12.0, false); // not painted yet: the end
        assert_eq!(f.caret(), 8);
        f.stops = (0..=8).map(|i| i as f32 * 10.0).collect();
        f.click(12.0, false);
        f.click(47.0, true);
        assert_eq!((f.selected().as_str(), f.caret()), ("b cd", 5));
        for x in [31.0, 45.0, 52.0] {
            f.click_twice(x);
            assert_eq!(f.selected(), "cde", "{x}");
        }
        // More than fits: the caret comes into sight, and the end stays at the right edge.
        f.go(Go::End, false, false);
        f.bring_up(30.0);
        assert_eq!(f.away, 50.0);
        f.click(0.0, false);
        assert_eq!(f.caret(), 5);
        f.go(Go::Home, false, false);
        f.bring_up(30.0);
        assert_eq!(f.away, 0.0);
        f.click(-500.0, false);
        f.click(9999.0, true);
        assert_eq!(f.selected(), "ab cde f");
    }
}
