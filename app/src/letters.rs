//! Text of older programs, which write each letter as one byte. Which letter that is depends on the country.
#![allow(unsafe_code)]

#[cfg(windows)]
use windows::Win32::Globalization::{GetACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};

/// The middle of Europe.
const CENTRAL: u32 = 1250;

/// It doesn't say how it was written: as this computer does it, unless it is Hungarian the other way.
pub fn read(bytes: &[u8]) -> String {
    let is_hungarian = |c: char| c.is_ascii() || !c.is_alphabetic() || "áéíóöőúüűÁÉÍÓÖŐÚÜŰ".contains(c);
    let central = of(bytes, CENTRAL);
    let own = own();
    // The others have several bytes for a letter.
    if central.chars().all(is_hungarian) || !(1250..=1258).contains(&own) { central } else { of(bytes, own) }
}

#[cfg(windows)]
fn own() -> u32 {
    // SAFETY: it only returns a number.
    unsafe { GetACP() }
}

/// What a Windows in this computer's language would have.
#[cfg(not(windows))]
fn own() -> u32 {
    let language = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|l| !l.is_empty())).unwrap_or_default();
    match language.split(['_', '.']).next().unwrap_or_default() {
        "hu" | "cs" | "sk" | "pl" | "sl" | "hr" | "bs" | "ro" | "sq" => CENTRAL,
        "ru" | "uk" | "be" | "bg" | "mk" | "sr" => 1251,
        "el" => 1253,
        "tr" | "az" => 1254,
        "he" => 1255,
        "ar" | "fa" | "ur" => 1256,
        "lt" | "lv" | "et" => 1257,
        "vi" => 1258,
        _ => 1252,
    }
}

#[cfg(not(windows))]
fn of(bytes: &[u8], page: u32) -> String {
    let known = encoding_rs::Encoding::for_label(format!("windows-{page}").as_bytes()).unwrap_or(encoding_rs::WINDOWS_1252);
    known.decode_without_bom_handling(bytes).0.into_owned()
}

#[cfg(windows)]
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
