//! Letters, drawn by Windows itself (GDI) with the user's own font smoothing, so that they look as sharp as in any
//! other program. Every piece of text is drawn once, white on black, and kept as a mask to colour in.
#![allow(unsafe_code)]

use std::collections::HashMap;
use windows::Win32::Foundation::{RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Semibold,
}

/// What the letters look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Face {
    #[default]
    Plain,
    /// Of the look "Cyber": for text, for titles, and for the tags.
    Narrow,
    Title,
    Mono,
    /// Of the look "Windows 95": without smoothing.
    Pixel,
    /// The same, but made of lines: for big letters, and for a text with arrows.
    Wide,
}

/// Size (of the letters' box, in pixels), weight and face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font(pub i32, pub Weight, pub Face);

impl Font {
    /// The names to try, how heavy, and how smooth.
    fn names(self) -> (&'static [&'static str], i32, FONT_QUALITY) {
        let is_plain = self.1 == Weight::Regular;
        match self.2 {
            Face::Plain if is_plain => (&["Segoe UI"], 400, DEFAULT_QUALITY),
            Face::Plain => (&["Segoe UI Semibold"], 600, DEFAULT_QUALITY),
            Face::Narrow if is_plain => (&["Bahnschrift SemiCondensed", "Segoe UI"], 400, DEFAULT_QUALITY),
            Face::Narrow => (&["Bahnschrift SemiBold SemiConden", "Segoe UI Semibold"], 600, DEFAULT_QUALITY),
            Face::Title if is_plain => (&["Bahnschrift Condensed", "Segoe UI"], 400, DEFAULT_QUALITY),
            Face::Title => (&["Bahnschrift SemiBold Condensed", "Segoe UI Semibold"], 600, DEFAULT_QUALITY),
            Face::Mono => (&["Cascadia Mono SemiBold", "Cascadia Mono", "Consolas", "Courier New"], 600, DEFAULT_QUALITY),
            Face::Wide => (&["Microsoft Sans Serif", "Arial"], if is_plain { 400 } else { 700 }, NONANTIALIASED_QUALITY),
            Face::Pixel => (&["MS Sans Serif", "Microsoft Sans Serif", "Arial"], if is_plain { 400 } else { 700 }, NONANTIALIASED_QUALITY),
        }
    }
}

/// How much of each pixel's red, green and blue a text covers.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub cover: Box<[[u8; 3]]>,
    used: u32,
}

pub struct Text {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    fonts: HashMap<Font, HFONT>,
    masks: HashMap<(Font, i32, String), Mask>,
    frame: u32,
}

/// The biggest text there can be.
const WIDTH: i32 = 2048;
const HEIGHT: i32 = 256;
/// Masks kept; more are only there while they are on screen.
const KEPT: usize = 700;

impl Text {
    pub fn new() -> Text {
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: WIDTH, biHeight: -HEIGHT, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        // SAFETY: plain GDI calls; `bits` belongs to the bitmap, which lives as long as `self`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("a bitmap for text");
            SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, windows::Win32::Foundation::COLORREF(0xffffff));
            Text { dc, bitmap, bits: bits.cast(), fonts: HashMap::new(), masks: HashMap::new(), frame: 0 }
        }
    }

    fn choose(&mut self, font: Font) {
        let dc = self.dc;
        let made = self.fonts.entry(font).or_insert_with(|| {
            let (names, weight, smooth) = font.names();
            let mut made = HFONT::default();
            // A name of more than 31 letters is asked for by its first ones.
            for (i, name) in names.iter().enumerate() {
                let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
                let mut got = [0u16; 64];
                // SAFETY: the name ends with a zero and outlives the call; a font that isn't the right one isn't chosen when it goes.
                unsafe {
                    made = CreateFontW(-font.0, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, if font.2 == Face::Pixel { OUT_TT_PRECIS } else { OUT_DEFAULT_PRECIS }, CLIP_DEFAULT_PRECIS, smooth, 0, PCWSTR(wide.as_ptr()));
                    let before = SelectObject(dc, made.into());
                    let n = GetTextFaceW(dc, Some(&mut got)).max(1) as usize - 1;
                    if i + 1 == names.len() || String::from_utf16_lossy(&got[..n.min(63)]).to_lowercase().starts_with(&name.to_lowercase()) {
                        break;
                    }
                    SelectObject(dc, before);
                    let _ = DeleteObject(made.into());
                }
            }
            made
        });
        // SAFETY: both handles are ours.
        unsafe { SelectObject(self.dc, (*made).into()) };
    }

    /// Of the chosen font. The old one has letters that it takes from others, and only the drawing knows how wide those are.
    fn size(&self, font: Font, wide: &mut [u16]) -> SIZE {
        let mut size = SIZE::default();
        // SAFETY: both numbers are written during the calls only, and the text isn't changed without DT_MODIFYSTRING.
        unsafe {
            let _ = GetTextExtentPoint32W(self.dc, wide, &mut size);
            if font.2 == Face::Pixel && !wide.is_empty() {
                let mut all = RECT::default();
                DrawTextW(self.dc, wide, &mut all, DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT);
                size.cx = all.right;
            }
        }
        size
    }

    pub fn width(&mut self, font: Font, text: &str) -> i32 {
        let font = faced(font, text);
        self.choose(font);
        self.size(font, &mut letters(font, text)).cx
    }

    /// How far from the left each place between letters is, the one before the first and the one after the last too.
    pub fn stops(&mut self, font: Font, text: &str) -> Vec<f32> {
        let font = faced(font, text);
        self.choose(font);
        if matches!(font.2, Face::Pixel | Face::Wide) {
            // It is drawn with other letters here and there, and letters from another font are counted wrong: one after
            // the other then.
            let (mut end, mut wides) = (0, HashMap::new());
            let after = |c: char| {
                let mut of = [0; 4];
                let one: &str = if c < ' ' { " " } else { c.encode_utf8(&mut of) };
                // Bold ones reach a pixel further at the end of a text: so two less one.
                end += *wides.entry(c).or_insert_with(|| self.size(font, &mut letters(font, &one.repeat(2))).cx - self.size(font, &mut letters(font, one)).cx);
                end as f32
            };
            return [0.0].into_iter().chain(text.chars().map(after)).collect();
        }
        // As it is drawn: a tab is a space.
        let wide: Vec<u16> = text.encode_utf16().map(|c| if c < 32 { 32 } else { c }).collect();
        let mut ends = vec![0i32; wide.len()];
        let mut size = SIZE::default();
        if !wide.is_empty() {
            // SAFETY: there is one number for each letter that is passed.
            let _ = unsafe { GetTextExtentExPointW(self.dc, PCWSTR(wide.as_ptr()), wide.len() as i32, 0, None, Some(ends.as_mut_ptr()), &mut size) };
        }
        let mut n = 0;
        let after = |c: char| {
            n += c.len_utf16();
            ends[n - 1] as f32
        };
        [0.0].into_iter().chain(text.chars().map(after)).collect()
    }

    /// The text, cut off with three dots if it is wider than `max`.
    pub fn mask(&mut self, font: Font, text: &str, max: i32) -> &Mask {
        let max = max.clamp(0, WIDTH);
        let key = (font, max, text.to_string());
        if !self.masks.contains_key(&key) {
            let mask = self.draw(font, text, max);
            self.masks.insert(key.clone(), mask);
        }
        let mask = self.masks.get_mut(&key).expect("just put there");
        mask.used = self.frame;
        mask
    }

    fn draw(&mut self, font: Font, text: &str, max: i32) -> Mask {
        let font = faced(font, text);
        self.choose(font);
        // Nothing longer fits; a line's end inside a title is a space.
        let mut wide = letters(font, text);
        let size = self.size(font, &mut wide);
        // SAFETY: GDI draws inside the bitmap, whose size the rectangle keeps to; it is read after GdiFlush.
        unsafe {
            // Slanted ends may reach out a little.
            let (width, height) = ((size.cx + 2).min(max), size.cy.min(HEIGHT));
            let mut all = RECT { left: 0, top: 0, right: width, bottom: height };
            FillRect(self.dc, &all, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            all.right = size.cx.min(max);
            if !wide.is_empty() {
                // DrawText may measure a pixel more: dots only for what really doesn't fit.
                DrawTextW(self.dc, &mut wide, &mut all, DT_SINGLELINE | DT_NOPREFIX | if size.cx <= max { DT_NOCLIP } else { DT_END_ELLIPSIS });
            }
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(self.bits, (WIDTH * HEIGHT) as usize);
            let rows = pixels.as_chunks::<{ WIDTH as usize }>().0.iter().take(height as usize);
            let cover = rows.flat_map(|r| &r[..width as usize]).map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
            Mask { width: width as usize, height: height as usize, cover, used: self.frame }
        }
    }

    /// After a frame: forget what wasn't on it, when there is a lot.
    pub fn frame_done(&mut self) {
        if self.masks.len() > KEPT {
            let frame = self.frame;
            self.masks.retain(|_, m| m.used == frame);
        }
        self.frame += 1;
    }
}

/// The old font has no arrows, and in bigger sizes no "ő": another one like it has them.
fn faced(font: Font, text: &str) -> Font {
    let is = font.2 == Face::Pixel && (font.0 > 16 || text.contains(['←', '↑', '→', '↓']));
    if is { Font(font.0, font.1, Face::Wide) } else { font }
}

/// What is drawn for a text. The old font has no "…", and no quotation marks but the plain ones.
fn letters(font: Font, text: &str) -> Vec<u16> {
    let all = text.encode_utf16().take(1000).map(|c| if c < 32 { 32 } else { c });
    if !matches!(font.2, Face::Pixel | Face::Wide) {
        return all.collect();
    }
    let plain = |c: u16| match c {
        0x2026 => (0x2E, 3),
        0x201C..=0x201E => (0x22, 1),
        0x2018 | 0x2019 => (0x27, 1),
        c => (c, 1),
    };
    all.flat_map(|c| std::iter::repeat_n(plain(c).0, plain(c).1)).collect()
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: all of these are ours, and nothing uses them after this.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
            for font in self.fonts.values() {
                let _ = DeleteObject((*font).into());
            }
        }
    }
}
