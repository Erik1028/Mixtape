//! Reading and building the pieces ("chunks") a database is made of. Each starts with a 4-letter tag, the length of
//! its header and, at 8, its whole length - except in the lists (mhlt, mhlp), where that is the NUMBER of children.

use crate::words;
use crate::{Error, Result};

/// A database's bytes, read at absolute offsets. Every read is checked. Offsets are i32 and wrap like the C# app's, so
/// that a damaged file reads (or is refused) the same in both.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

/// A chunk found where one was expected.
pub(crate) struct Found {
    pub header: u32,
    pub total: u32,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self> {
        if i32::try_from(data.len()).is_err() {
            return Err(Error::Damaged(words::t("The iTunesDB is over 2 GB.").into()));
        }
        Ok(Self { data })
    }

    pub fn len(&self) -> i32 {
        self.data.len() as i32
    }

    pub fn slice(&self, at: i32, len: i32) -> Result<&'a [u8]> {
        let part = usize::try_from(at).ok().zip(usize::try_from(len).ok()).and_then(|(a, n)| self.data.get(a..a + n));
        part.ok_or_else(|| Error::Damaged(crate::say!("iTunesDB read out of range at {} (+{}); file is {} bytes.", format!("{at:X}"), len, self.data.len())))
    }

    fn array<const N: usize>(&self, at: i32) -> Result<[u8; N]> {
        Ok(self.slice(at, N as i32)?.try_into().expect("the slice has this length"))
    }

    pub fn u8(&self, at: i32) -> Result<u8> {
        Ok(self.array::<1>(at)?[0])
    }

    pub fn u16(&self, at: i32) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array(at)?))
    }

    pub fn u32(&self, at: i32) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array(at)?))
    }

    pub fn u64(&self, at: i32) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array(at)?))
    }

    pub fn is(&self, at: i32, tag: &[u8; 4]) -> Result<bool> {
        Ok(&self.array::<4>(at)? == tag)
    }

    /// The chunk with this tag at `at`, when it is one that ends by `end`; None ends the list it was looked for in.
    /// One without any length is None too: nothing after it could ever be reached.
    pub fn chunk(&self, at: i32, tag: &[u8; 4], end: i32) -> Result<Option<Found>> {
        if at.wrapping_add(16) > end || !self.is(at, tag)? {
            return Ok(None);
        }
        let (header, total) = (self.u32(at + 4)?, self.u32(at + 8)?);
        Ok((total >= header && total != 0 && total <= end.wrapping_sub(at) as u32).then_some(Found { header, total }))
    }

    /// The text of a string mhod: UTF-16, its length in bytes at 0x1C, from 0x28 on.
    pub fn text(&self, mhod: i32) -> Result<String> {
        let total = self.u32(mhod + 8)?.min((self.len() - mhod) as u32) as i32;
        let len = i64::from(self.u32(mhod + 0x1C)?).clamp(0, i64::from((total - 0x28).max(0))) as i32 & !1;
        if len == 0 {
            return Ok(String::new());
        }
        let units = self.slice(mhod + 0x28, len)?.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b));
        Ok(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect())
    }
}

pub(crate) fn add(at: i32, by: u32) -> i32 {
    at.wrapping_add(by as i32)
}

/// A field of a chunk kept as bytes; None past its end.
pub(crate) fn get_u32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
}

pub(crate) fn get_u64(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes")))
}

/// Overwrite a field; refused past the end of the chunk.
pub(crate) fn put(b: &mut [u8], at: usize, value: &[u8]) -> Result<()> {
    match b.get_mut(at..at + value.len()) {
        Some(field) => {
            field.copy_from_slice(value);
            Ok(())
        }
        None => Err(Error::Damaged(crate::say!("A chunk of {} bytes has no field at {}.", b.len(), format!("{at:X}")))),
    }
}

pub(crate) fn put_u32(b: &mut [u8], at: usize, value: u32) -> Result<()> {
    put(b, at, &value.to_le_bytes())
}

/// A new chunk of only a header, with its tag and header length in place.
pub(crate) fn header(tag: &[u8; 4], len: usize) -> Vec<u8> {
    let mut b = vec![0; len];
    b[..4].copy_from_slice(tag);
    b[4..8].copy_from_slice(&(len as u32).to_le_bytes());
    b
}

/// A new string mhod.
pub(crate) fn text_mhod(kind: u32, text: &str) -> Vec<u8> {
    let mut b = header(b"mhod", 0x18);
    b.resize(0x28, 0);
    b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    let total = b.len() as u32;
    for (at, value) in [(0x08, total), (0x0C, kind), (0x18, 1), (0x1C, total - 0x28), (0x20, 1)] {
        b[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    b
}
