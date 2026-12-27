//! The computer's own media buttons. They work whatever window is in front.

#[cfg_attr(windows, path = "media/windows.rs")]
#[cfg_attr(not(windows), path = "media/desktop.rs")]
mod buttons;
pub use buttons::Media;

/// Two wishes, not one switch: a "play" that comes while it plays must not pause it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Playing(bool),
    Step(bool),
}
