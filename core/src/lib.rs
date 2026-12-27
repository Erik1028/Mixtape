//! Mixtape's engine: which iPod a drive is ([`device`]), and its own database (`iPod_Control/iTunes/iTunesDB`): read it, edit it
//! without disturbing what isn't understood, sign it, and put it on the iPod without ever leaving a broken one there.
//!
//! It answers byte for byte like the C# app's `Mixtape.Core`; `compare/` is the proof.

pub mod artwork;
mod chunk;
mod covers;
pub mod device;
pub mod edit;
pub mod film;
pub mod hash58;
mod order;
pub mod pictures;
pub mod play_counts;
pub mod put;
pub mod read;
pub mod safe_write;
#[cfg(any(test, feature = "sample"))]
pub mod sample;
pub mod sign;
pub mod sysinfo;
#[cfg(test)]
mod tests;
pub mod words;

use std::fmt;

/// Why a database could not be read, edited or written.
#[derive(Debug)]
pub enum Error {
    /// It isn't a database, or it is damaged beyond what can be read around.
    Damaged(String),
    /// This iPod's database can't be signed by us, so it is never written.
    CantSign(&'static str),
    /// What was written didn't read back as it should. The one from before is back in place.
    NotVerified(String),
    /// As above, and putting the earlier one back failed too: the text says where the good copy is.
    NotRestored(String),
    /// It could be done, but it is better not to; why.
    Refused(String),
    Io(std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Damaged(s) | Error::NotVerified(s) | Error::NotRestored(s) | Error::Refused(s) => f.write_str(s),
            Error::CantSign(s) => f.write_str(s),
            Error::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// iPod times are seconds since 1904, UTC, with 0 for "never".
pub mod mac_time {
    const TO_1970: i64 = 2_082_844_800;

    pub fn to_unix(mac: u32) -> Option<i64> {
        (mac != 0).then(|| mac as i64 - TO_1970)
    }

    /// 0 when it doesn't fit.
    pub fn from_unix(unix: i64) -> u32 {
        u32::try_from(unix.saturating_add(TO_1970)).unwrap_or(0)
    }
}
