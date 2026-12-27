//! Signing a database for the iPod it goes to.

use crate::words;
use crate::chunk::get_u32;
use crate::{Error, Result, hash58};

/// What an iPod wants on its database before it believes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// Up to the iPod video, mini, nano 1-2: nothing.
    None,
    /// Classic 1-3, nano 3-4: see [`hash58`].
    Hash58,
    /// nano 5, touch and iPhone: can't be made.
    Hash72,
    /// nano 6-7: not done.
    HashAb,
    Unknown,
}

const SIGNATURE: std::ops::Range<usize> = 0x58..0x6C;

/// Sign a database in place. Refused where we can't: the iPod would show no songs, or ask to be restored.
pub fn sign(database: &mut [u8], scheme: Scheme, guid: Option<&str>) -> Result<()> {
    match scheme {
        Scheme::None => Ok(()),
        Scheme::Hash58 => {
            let guid = guid.and_then(parse_guid).ok_or(Error::CantSign(words::t("This iPod wants a signature, but its FireWire GUID isn't known.")))?;
            // It must fit in the header: in a shorter one it would overwrite what comes next.
            let header = get_u32(database, 4).unwrap_or(0) as usize;
            if header.min(database.len()) < SIGNATURE.end {
                return Err(Error::Damaged(words::t("The iTunesDB's header has no room for a signature.").into()));
            }
            // These are in the file but count as zero in the signature.
            let id: [u8; 8] = database[0x18..0x20].try_into().expect("8 bytes");
            let other: [u8; 20] = database[0x32..0x46].try_into().expect("20 bytes");
            database[0x30..0x32].copy_from_slice(&[1, 0]); // "signed with hash58"
            database[0x18..0x20].fill(0);
            database[0x32..0x46].fill(0);
            database[SIGNATURE].fill(0);
            let signature = hash58::compute(guid, database);
            database[SIGNATURE].copy_from_slice(&signature);
            database[0x18..0x20].copy_from_slice(&id);
            database[0x32..0x46].copy_from_slice(&other);
            Ok(())
        }
        Scheme::Hash72 | Scheme::HashAb | Scheme::Unknown => Err(Error::CantSign(words::t("This iPod's signature can't be made, so its database isn't written."))),
    }
}

/// Would we sign this iPod's own database as it is signed? None when there is nothing to compare: no signature, no GUID.
pub fn matches(database: &[u8], guid: &str) -> Option<bool> {
    let there = database.get(SIGNATURE).filter(|s| s.iter().any(|b| *b != 0))?;
    let mut ours = database.to_vec();
    sign(&mut ours, Scheme::Hash58, Some(guid)).ok()?;
    Some(&ours[SIGNATURE] == there)
}

/// How a database says it is signed; None when it isn't one or says something new.
pub fn scheme_of(database: &[u8]) -> Option<Scheme> {
    let number = database.get(0x30..0x32).filter(|_| database.starts_with(b"mhbd"))?;
    Some(match u16::from_le_bytes([number[0], number[1]]) {
        0 => Scheme::None,
        1 => Scheme::Hash58,
        2 => Scheme::Hash72,
        3 => Scheme::HashAb,
        _ => return None,
    })
}

/// 16 hex digits, with or without 0x.
fn parse_guid(text: &str) -> Option<[u8; 8]> {
    let text = text.trim();
    let text = text.strip_prefix("0x").or(text.strip_prefix("0X")).unwrap_or(text);
    if text.len() != 16 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(u64::from_str_radix(text, 16).ok()?.to_be_bytes())
}
