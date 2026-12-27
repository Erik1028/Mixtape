//! Letters. Every piece of text is drawn once, white on black, and kept as a mask to color in.

#[cfg(not(windows))]
mod fonts;
#[cfg(windows)]
mod gdi;
#[cfg(not(windows))]
pub use fonts::Text;
#[cfg(windows)]
pub use gdi::Text;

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
    #[cfg_attr(not(windows), allow(dead_code))]
    Wide,
}

/// Size (of the letters' box, in pixels), weight and face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font(pub i32, pub Weight, pub Face);

/// How much of each pixel's red, green and blue a text covers.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub cover: Box<[[u8; 3]]>,
    /// The frame it was on last.
    used: u32,
}

/// The biggest text there can be.
const WIDTH: i32 = 2048;
const HEIGHT: i32 = 256;
/// Masks kept; more are only there while they are on screen.
const KEPT: usize = 700;
