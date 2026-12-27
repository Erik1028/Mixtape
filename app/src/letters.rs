//! Text of older programs, which write each letter as one byte. Which letter that is depends on the country.
#![allow(unsafe_code)]

use windows::Win32::Globalization::{GetACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

/// The middle of Europe.
const CENTRAL: u32 = 1250;

/// It doesn't say how it was written: as this computer does it, unless it is Hungarian the other way.
pub fn read(bytes: &[u8]) -> String {
    let is_hungarian = |c: char| c.is_ascii() || !c.is_alphabetic() || "áéíóöőúüűÁÉÍÓÖŐÚÜŰ".contains(c);
    let central = of(bytes, CENTRAL);
    // SAFETY: it only returns a number.
    let own = unsafe { GetACP() };
    // The others have several bytes for a letter.
    if central.chars().all(is_hungarian) || !(1250..=1258).contains(&own) { central } else { of(bytes, own) }
}

fn of(bytes: &[u8], page: u32) -> String {
    let mut wide = vec![0; bytes.len()];
    // SAFETY: each byte is one letter at most, so there is room for all of them.
    let n = if bytes.is_empty() { 0 } else { unsafe { MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide)) } };
    String::from_utf16_lossy(&wide[..n.max(0) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_byte_for_each_letter() {
        assert_eq!(read(b"\xC1rv\xEDzt\xFBr\xF5 \x84t\xFCk\xF6r\x94 \x96 1 \x80"), "Árvíztűrő „tükör” – 1 €");
        assert_eq!((of(b"\x8Akoda \xE8e\x9A", 1250).as_str(), of(b"\xE8 \x9C\xF5", 1252).as_str(), of(b"", 1250).as_str()), ("Škoda češ", "è œõ", ""));
    }
}
