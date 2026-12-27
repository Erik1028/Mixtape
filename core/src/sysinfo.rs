//! What an iPod says about itself, in `iPod_Control/Device`: "SysInfo" is lines of text, "SysInfoExtended" a property
//! list of Apple's, as XML or binary. Both come from a device and may hold anything.

use std::collections::HashMap;

/// By their names in small letters.
pub type Values = HashMap<String, String>;

/// "Key: value" lines.
pub fn text(file: &[u8]) -> Values {
    let text = String::from_utf8_lossy(file.strip_prefix(b"\xef\xbb\xbf").unwrap_or(file));
    let pair = |line: &str| line.split_once(':').map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()));
    text.lines().filter_map(pair).filter(|(k, _)| !k.is_empty()).collect()
}

/// The single values of a property list's outermost dictionary; lists and dictionaries in it are left out.
pub fn plist(file: &[u8]) -> Option<Values> {
    if file.starts_with(b"bplist") { binary(file) } else { xml(&String::from_utf8_lossy(file)) }
}

fn xml(text: &str) -> Option<Values> {
    let mut rest = &text[text.find("<plist")?..];
    let mut values = Values::new();
    let (mut depth, mut key) = (0, None);
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = &comment[comment.find("-->")? + 3..];
            continue;
        }
        let end = rest.find('>')?;
        let (tag, after) = (&rest[..end], &rest[end + 1..]);
        rest = after;
        let name = tag.trim_end_matches('/').split_whitespace().next().unwrap_or("");
        match name {
            "dict" | "array" if tag.ends_with('/') => key = None,
            "dict" | "array" => {
                depth += 1;
                key = None;
            }
            "/dict" | "/array" => {
                depth -= 1;
                if depth == 0 {
                    return Some(values);
                }
            }
            _ if depth != 1 || name.starts_with('/') => {}
            "true" | "false" => {
                if let Some(key) = key.take() {
                    values.insert(key, if name == "true" { "1" } else { "0" }.into());
                }
            }
            "key" | "string" | "integer" | "real" | "data" | "date" => {
                let value = if tag.ends_with('/') { "" } else { &rest[..rest.find('<')?] };
                let value = value.trim().replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
                if name == "key" {
                    key = Some(value.to_ascii_lowercase());
                } else if let Some(key) = key.take() {
                    values.insert(key, value);
                }
            }
            _ => {}
        }
    }
    None // cut off in the middle
}

fn binary(file: &[u8]) -> Option<Values> {
    let number = |at: usize, len: usize| file.get(at..at.checked_add(len)?).filter(|b| b.len() <= 8).map(|b| b.iter().fold(0u64, |n, b| n << 8 | *b as u64));
    let end = file.len().checked_sub(32).filter(|_| file.starts_with(b"bplist00"))?;
    let (offset_size, ref_size) = (file[end + 6] as usize, file[end + 7] as usize);
    let index = |at: usize| number(at, 8).and_then(|n| usize::try_from(n).ok());
    let (objects, top, table) = (index(end + 8)?, index(end + 16)?, index(end + 24)?);
    if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) || top >= objects {
        return None;
    }
    let place = |object: usize| (object < objects).then(|| number(table.checked_add(object.checked_mul(offset_size)?)?, offset_size))?.and_then(|n| usize::try_from(n).ok());
    // A length follows the kind: in its lower half, or, too long for that, as a number of its own.
    let length = |at: usize| match file.get(at)? & 15 {
        15 => {
            let size = 1 << (file.get(at + 1)? & 3);
            Some((usize::try_from(number(at + 2, size)?).ok()?, at + 2 + size))
        }
        n => Some((n as usize, at + 1)),
    };
    let single = |at: usize| {
        let kind = *file.get(at)?;
        let bytes = |size: usize| length(at).and_then(|(n, from)| file.get(from..from.checked_add(n.checked_mul(size)?)?));
        match kind >> 4 {
            5 => Some(String::from_utf8_lossy(bytes(1)?).into_owned()),
            6 => Some(String::from_utf16_lossy(&bytes(2)?.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>())),
            4 => Some(bytes(1)?.iter().map(|b| format!("{b:02X}")).collect()),
            1 if kind & 15 <= 3 => Some((number(at + 1, 1 << (kind & 15))? as i64).to_string()),
            0 if kind == 8 || kind == 9 => Some((kind - 8).to_string()),
            _ => None,
        }
    };
    let at = place(top)?;
    if file.get(at)? >> 4 != 13 {
        return None;
    }
    let (count, first) = length(at)?;
    if count > objects {
        return None;
    }
    let object = |i: usize| number(first + i * ref_size, ref_size).and_then(|n| place(usize::try_from(n).ok()?));
    Some((0..count).filter_map(|i| Some((single(object(i)?)?.to_ascii_lowercase(), single(object(count + i)?)?))).collect())
}
