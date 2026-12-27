//! Letters where there is no Windows. The fonts that came with the program are used first, so that it looks the same
//! everywhere; what those don't have, like Japanese, comes from the computer's own.

use super::{Face, Font, HEIGHT, KEPT, Mask, WIDTH, Weight};
use cosmic_text::{Attrs, Buffer, CacheKeyFlags, Family, FontSystem, Hinting, LayoutGlyph, Metrics, Shaping, SwashCache, SwashContent, Wrap, fontdb};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// The names to try, and how much bigger or smaller each is drawn to be as wide as Windows' own.
type Names = &'static [(&'static str, f32)];
const PLAIN: Names = &[("Open Sans", 0.95), ("Noto Sans", 0.95), ("Segoe UI", 1.0), ("Inter", 0.93), ("Roboto", 0.98), ("Cantarell", 0.97), ("Ubuntu", 0.98), ("Liberation Sans", 0.96), ("DejaVu Sans", 0.87)];
const NARROW: Names = &[("Roboto Condensed", 1.0), ("Bahnschrift", 1.0), ("Open Sans Condensed", 1.0), ("Liberation Sans Narrow", 1.0), ("DejaVu Sans Condensed", 0.87)];
const MONO: Names = &[("Cascadia Mono", 1.0), ("Cascadia Code", 1.0), ("Consolas", 1.05), ("Liberation Mono", 0.97), ("DejaVu Sans Mono", 0.96), ("Noto Sans Mono", 0.96)];
const OLD: Names = &[("Liberation Sans", 1.0), ("Arimo", 1.0), ("Arial", 1.0), ("DejaVu Sans", 0.9)];

/// Finding the computer's fonts takes a while, so all texts share them.
static FONTS: LazyLock<Mutex<Fonts>> = LazyLock::new(|| Mutex::new(Fonts::new()));

struct Fonts {
    system: FontSystem,
    letters: SwashCache,
    /// The computer's own, which are looked for meanwhile: that takes a while. None when they are among the others.
    more: Option<JoinHandle<fontdb::Database>>,
    found: HashMap<Face, (String, f32)>,
}

/// One line, ready to be drawn.
struct Line {
    glyphs: Vec<LayoutGlyph>,
    wide: f32,
}

/// Beside the program, as in the AppImage; tests may name another folder.
fn ours() -> Option<PathBuf> {
    let beside = || Some(std::env::current_exe().ok()?.parent()?.parent()?.join("share/mixtape/fonts"));
    std::env::var_os("MIXTAPE_FONTS").map(PathBuf::from).or_else(beside).filter(|f| f.is_dir())
}

impl Fonts {
    fn new() -> Fonts {
        let mut known = fontdb::Database::new();
        ours().iter().for_each(|f| known.load_fonts_dir(f));
        let look = || {
            let mut all = fontdb::Database::new();
            all.load_system_fonts();
            all
        };
        let mut more = None;
        if known.is_empty() {
            known = look();
        } else {
            // Not before the window is there, unless somebody wants them.
            let later = move || {
                std::thread::park_timeout(Duration::from_secs(2));
                look()
            };
            more = std::thread::Builder::new().name("fonts".into()).spawn(later).ok();
        }
        let language = std::env::var("LANG").ok().and_then(|l| Some(l.split(['.', '@']).next()?.replace('_', "-"))).filter(|l| l.len() > 1 && l != "POSIX");
        let system = FontSystem::new_with_locale_and_db(language.unwrap_or("en-US".into()), known);
        Fonts { system, letters: SwashCache::new(), more, found: HashMap::new() }
    }

    /// The name of the font for this face, and how big it is to be drawn.
    fn name(&mut self, face: Face) -> (String, f32) {
        let known = self.system.db();
        let is_there = |name: &str| known.faces().any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)));
        let of = |names: Names| names.iter().find(|n| is_there(n.0)).map(|n| (n.0.to_string(), n.1));
        let any = || known.faces().next().and_then(|f| f.families.first()).map_or((String::new(), 1.0), |n| (n.0.clone(), 1.0));
        let first = match face {
            Face::Plain => PLAIN,
            Face::Narrow | Face::Title => NARROW,
            Face::Mono => MONO,
            Face::Pixel | Face::Wide => OLD,
        };
        self.found.entry(face).or_insert_with(|| of(first).or_else(|| of(PLAIN)).unwrap_or_else(any)).clone()
    }

    fn lay(&mut self, font: Font, text: &str) -> Line {
        // Europe's letters are in every font. For others all that there are have to be known.
        let is_common = |c: char| c < '\u{250}' || ('\u{2010}'..='\u{203A}').contains(&c) || c == '€';
        if !text.chars().all(is_common) && let Some(more) = self.more.take() {
            more.thread().unpark();
            let all = more.join().unwrap_or_default();
            all.faces().for_each(|f| _ = self.system.db_mut().push_face_info(f.clone()));
        }
        let (name, scale) = self.name(font.2);
        let is_old = matches!(font.2, Face::Pixel | Face::Wide);
        let weight = match (font.1, is_old) {
            (Weight::Regular, _) => 400,
            // The narrow one has nothing between; asked for that, the computer's own would come first.
            (Weight::Semibold, false) if !matches!(font.2, Face::Narrow | Face::Title) => 600,
            (Weight::Semibold, _) => 700,
        };
        let size = (font.0.max(1) as f32 * scale).max(1.0);
        let mut look = Attrs::new().family(Family::Name(&name)).weight(fontdb::Weight(weight));
        if is_old {
            look = look.cache_key_flags(CacheKeyFlags::PIXEL_FONT);
        }
        let mut buffer = Buffer::new_empty(Metrics::new(size, size * 1.4));
        buffer.set_wrap(Wrap::None);
        buffer.set_hinting(Hinting::Enabled);
        buffer.set_text(text, &look, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        let mut line = Line { glyphs: vec![], wide: 0.0 };
        if let Some(run) = buffer.layout_runs().next() {
            // Each letter begins at a whole pixel, which the width it tells of the line doesn't know.
            // And one from right to left may begin before the first of them.
            let first = run.glyphs.iter().map(|g| g.x).reduce(f32::min).unwrap_or(0.0);
            line.glyphs = run.glyphs.iter().map(|g| LayoutGlyph { x: g.x - first, ..g.clone() }).collect();
            line.wide = line.glyphs.iter().map(|g| g.x + g.w).fold(0.0, f32::max);
        }
        line
    }
}

/// Each letter is one letter, whatever it is: a line's end inside a title is a space.
fn clean(text: &str) -> String {
    text.chars().take(1000).map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') { ' ' } else { c }).collect()
}

/// Where each letter ends, from the left; several may be drawn as one.
fn ends(line: &Line, text: &str) -> Vec<f32> {
    let mut parts: BTreeMap<usize, (usize, f32)> = BTreeMap::new();
    for g in &line.glyphs {
        let part = parts.entry(g.start).or_insert((g.end, 0.0));
        *part = (part.0.max(g.end), part.1 + g.w);
    }
    let (mut ends, mut at) = (vec![0.0], 0.0);
    let mut parts = parts.into_iter().peekable();
    // The letters of a part share its width.
    let mut now = (0, 0.0);
    for (i, _) in text.char_indices() {
        if let Some((from, (to, wide))) = parts.next_if(|p| p.0 <= i) {
            now = (to, wide / text[from..to].chars().count().max(1) as f32);
        }
        at += if i < now.0 { now.1 } else { 0.0 };
        ends.push(at);
    }
    ends
}

pub struct Text {
    masks: HashMap<(Font, i32, String), Mask>,
    /// How wide each is, and the frame it was last asked in: the same ones are asked for in every frame.
    wides: HashMap<Font, HashMap<String, (i32, u32)>>,
    frame: u32,
}

impl Text {
    pub fn new() -> Text {
        Text { masks: HashMap::new(), wides: HashMap::new(), frame: 0 }
    }

    pub fn width(&mut self, font: Font, text: &str) -> i32 {
        let known = self.wides.entry(font).or_default();
        if let Some((wide, used)) = known.get_mut(text) {
            *used = self.frame;
            return *wide;
        }
        let wide = FONTS.lock().unwrap_or_else(PoisonError::into_inner).lay(font, &clean(text)).wide.ceil() as i32;
        known.insert(text.into(), (wide, self.frame));
        wide
    }

    /// How far from the left each place between letters is, the one before the first and the one after the last too.
    pub fn stops(&mut self, font: Font, text: &str) -> Vec<f32> {
        let mut fonts = FONTS.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = clean(text);
        let mut ends = ends(&fonts.lay(font, &shown), &shown);
        // Nobody writes that much; but there has to be a place for each letter.
        let last = ends.last().copied().unwrap_or_default();
        ends.resize(text.chars().count() + 1, last);
        ends
    }

    /// The text, cut off with three dots if it is wider than `max`.
    pub fn mask(&mut self, font: Font, text: &str, max: i32) -> &Mask {
        let max = max.clamp(0, WIDTH);
        let frame = self.frame;
        let mask = self.masks.entry((font, max, text.to_string())).or_insert_with(|| draw(font, text, max));
        mask.used = frame;
        mask
    }

    /// After a frame: forget what wasn't on it, when there is a lot.
    pub fn frame_done(&mut self) {
        if self.masks.len() > KEPT {
            let frame = self.frame;
            self.masks.retain(|_, m| m.used == frame);
        }
        if self.wides.values().map(HashMap::len).sum::<usize>() > 4 * KEPT {
            let frame = self.frame;
            self.wides.values_mut().for_each(|w| w.retain(|_, (_, used)| *used == frame));
        }
        self.frame += 1;
    }
}

fn draw(font: Font, text: &str, max: i32) -> Mask {
    let mut fonts = FONTS.lock().unwrap_or_else(PoisonError::into_inner);
    let fonts = &mut *fonts;
    let mut text = clean(text);
    let mut line = fonts.lay(font, &text);
    if line.wide.ceil() as i32 > max {
        let room = max as f32 - fonts.lay(font, "…").wide;
        let fit = ends(&line, &text).iter().skip(1).take_while(|e| **e <= room).count();
        text = text.chars().take(fit).collect::<String>().trim_end().to_string() + "…";
        line = fonts.lay(font, &text);
    }
    let is_old = matches!(font.2, Face::Pixel | Face::Wide);
    // As high as Windows' own font would make it, and on the same line, so that everything stands where it was meant to.
    let (above, under) = if is_old { (0.905, 0.212) } else { (1.079, 0.251) };
    let size = font.0.max(1) as f32;
    let height = ((size * above).round() + (size * under).round()).clamp(1.0, HEIGHT as f32) as i32;
    // Slanted ends may reach out a little.
    let width = (line.wide.ceil() as i32 + 2).min(max);
    let mut cover = vec![[0u8; 3]; (width * height) as usize].into_boxed_slice();
    if fonts.letters.image_cache.len() > 6000 {
        fonts.letters = SwashCache::new();
    }
    for glyph in &line.glyphs {
        let at = glyph.physical((0.0, (size * above).round()), 1.0);
        let Some(image) = fonts.letters.get_image(&mut fonts.system, at.cache_key) else { continue };
        let (left, top, wide) = (at.x + image.placement.left, at.y - image.placement.top, image.placement.width as usize);
        let each = if image.content == SwashContent::Mask { 1 } else { 4 };
        for (i, pixel) in image.data.chunks_exact(each).enumerate() {
            let (x, y) = (left + (i % wide.max(1)) as i32, top + (i / wide.max(1)) as i32);
            if x < 0 || y < 0 || x >= width || y >= height {
                continue;
            }
            let how = match *pixel {
                [a] if is_old => if a > 110 { 255 } else { 0 },
                [a] => a as u32,
                // A small colored picture: here it is of one color, darker where it was darker.
                [r, g, b, a] => a as u32 * (90 + (r as u32 * 50 + g as u32 * 90 + b as u32 * 25) / 255) / 255,
                _ => 0,
            };
            let there = &mut cover[(y * width + x) as usize];
            let both = there[0] as u32 + (255 - there[0] as u32) * how / 255;
            *there = [both.min(255) as u8; 3];
        }
    }
    Mask { width: width.max(0) as usize, height: height as usize, cover, used: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Font = Font(15, Weight::Regular, Face::Plain);

    #[test]
    fn letters_have_places_and_pictures() {
        let mut text = Text::new();
        for word in ["Árvíztűrő tükörfúrógép", "office affair", "a\tb\nc", "東京 🎵 дом", ""] {
            let stops = text.stops(PLAIN, word);
            assert_eq!(stops.len(), word.chars().count() + 1, "{word:?}");
            assert!(stops[0] == 0.0 && stops.windows(2).all(|p| p[0] <= p[1]), "{word:?} {stops:?}");
            assert!((stops[stops.len() - 1].ceil() as i32 - text.width(PLAIN, word)).abs() <= 1, "{word:?}");
            let mask = text.mask(PLAIN, word, 900);
            assert_eq!((mask.height, mask.cover.len()), (20, mask.width * mask.height));
            assert_eq!(mask.cover.iter().any(|c| c[0] > 128), !word.is_empty(), "{word:?}");
        }
        // From right to left nothing is cut off, at any size: as much is drawn as in a wider picture.
        for size in 9..24 {
            let line = FONTS.lock().unwrap().lay(Font(size, Weight::Regular, Face::Plain), "שלום עולם");
            assert!(line.glyphs.iter().all(|g| g.x >= 0.0 && g.x + g.w <= line.wide), "{size}");
        }
        assert_eq!(text.stops(PLAIN, "a\tb"), text.stops(PLAIN, "a b"));
        assert_eq!(text.stops(PLAIN, &"x".repeat(1500)).len(), 1501);
    }

    #[test]
    fn what_is_too_long_ends_with_dots() {
        let mut text = Text::new();
        let long = "A very long title that doesn't fit";
        let all = text.width(PLAIN, long);
        assert!(text.mask(PLAIN, long, all).width as i32 <= all);
        for max in [0, 1, 8, 60, 120] {
            assert!(text.mask(PLAIN, long, max).width as i32 <= max.max(0));
        }
        // Heavier is wider, and without smoothing there is nothing between black and white.
        assert!(text.width(Font(15, Weight::Semibold, Face::Plain), long) > all);
        assert!(text.mask(Font(11, Weight::Regular, Face::Pixel), long, 900).cover.iter().all(|c| [0, 255].contains(&c[0])));
    }
}
