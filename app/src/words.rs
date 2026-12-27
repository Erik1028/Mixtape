//! The language of the app: English, or Hungarian from the table. Nothing else has to know which one it is, except
//! numbers and dates.

mod hu;

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub use mixtape_core::say;
pub use mixtape_core::words::{dec, t};

static HUNGARIAN: AtomicBool = AtomicBool::new(false);

/// "hu" or "en".
pub fn speak(language: &str) {
    HUNGARIAN.store(language == "hu", Relaxed);
    mixtape_core::words::ask(|en| if is_hungarian() { hungarian(en) } else { None });
}

pub fn is_hungarian() -> bool {
    HUNGARIAN.load(Relaxed)
}

/// What a word needs more room for in Hungarian.
pub fn either<T>(english: T, hungarian: T) -> T {
    if is_hungarian() { hungarian } else { english }
}

/// What the table has for a text.
pub fn hungarian(en: &str) -> Option<&'static str> {
    static ALL: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    ALL.get_or_init(|| hu::WORDS.iter().copied().collect()).get(en).copied()
}

/// A text that was put together elsewhere, if it is one of the table.
pub fn known(text: String) -> String {
    if is_hungarian() && let Some(there) = hungarian(&text) { there.into() } else { text }
}

/// The language that is chosen, or else that of Windows.
pub fn language(chosen: Option<&str>) -> &'static str {
    #[cfg(windows)]
    #[allow(unsafe_code)]
    // SAFETY: it only answers with a number.
    let windows = || unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 0x0e;
    #[cfg(not(windows))]
    let windows = || std::env::var("LANG").is_ok_and(|l| l.starts_with("hu"));
    match chosen {
        Some("hu") => "hu",
        Some("en") => "en",
        _ if windows() => "hu",
        _ => "en",
    }
}

/// How many of something there are: "1 song", "2 songs".
pub fn count(n: usize, one: &'static str) -> String {
    match (is_hungarian(), n) {
        // Behind a number everything stays one.
        (true, _) => format!("{n} {}", hungarian(&format!("{one}\u{4}count")).unwrap_or(one)),
        (_, 1) => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mixtape_core::words::fill;
    use std::path::Path;

    /// The numbers of the places, in order.
    fn places(text: &str) -> Vec<usize> {
        let mut all: Vec<usize> = text.split('{').skip(1).enumerate().map(|(i, p)| p.split('}').next().unwrap().trim_end_matches('#').parse().unwrap_or(i)).collect();
        all.sort();
        all.dedup();
        all
    }

    /// Alt with its letter opens a menu, so each needs its own.
    #[test]
    fn menus_have_letters_of_their_own() {
        let letter = |name: &str| name.split_once('&').and_then(|n| n.1.to_lowercase().chars().next());
        let names = crate::ui::old::NAMES;
        for texts in [names.to_vec(), names.iter().map(|n| hu::WORDS.iter().find(|w| w.0 == *n).unwrap().1).collect()] {
            let letters: std::collections::HashSet<_> = texts.iter().map(|n| letter(n).unwrap()).collect();
            assert_eq!(letters.len(), names.len(), "{texts:?}");
        }
    }

    #[test]
    fn the_table_is_right() {
        let mut seen = std::collections::HashSet::new();
        for (en, hu) in hu::WORDS {
            assert!(seen.insert(en), "twice: {en}");
            // How many there are stands above that button.
            assert!(places(en) == places(hu) || *en == "Copy all {}", "{en} | {hu}");
            assert!(!hu.contains("{}") && !hu.contains(['“', '\u{4}']), "{hu}");
            assert_eq!(hu.matches('„').count(), hu.matches('”').count(), "{hu}");
            for word in ["a(z)", "Ön ", "érjük", "zámítógép", "onvertál", "  (", " ,"] {
                assert!(!hu.contains(word) || *en == "Leave out “{}” in {}", "{hu}");
            }
            let end = |t: &str| t.chars().last().filter(|c| "….?,: ".contains(*c));
            let is_end_kept = end(en) == end(hu) || en.contains('\u{4}');
            assert!(is_end_kept, "{en} | {hu}");
            assert_eq!(en.starts_with(' '), hu.starts_with(' '), "{en} | {hu}");
        }
    }

    /// What stands in the sources between `t(` or `say!(` and `)`, without the tests.
    fn asked_for(folder: &Path, all: &mut Vec<(String, String)>) {
        for file in std::fs::read_dir(folder).unwrap().flatten().map(|f| f.path()) {
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            if file.is_dir() {
                asked_for(&file, all);
            } else if name.ends_with(".rs") && !["tests.rs", "words.rs", "hu.rs"].contains(&name.as_str()) {
                let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
                let text = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
                assert!(!text.contains("join(t(") && !text.contains("join(words::t("), "{name}: no folder has another name in Hungarian");
                for (at, open) in text.match_indices("t(").chain(text.match_indices("say!(")) {
                    let before = text[..at].chars().last().unwrap_or(' ');
                    let Some(rest) = text[at + open.len()..].trim_start().strip_prefix('"').filter(|_| !before.is_alphanumeric() && before != '_' && before != '.') else { continue };
                    let end = rest.char_indices().scan(false, |escaped, (i, c)| {
                        let is_end = c == '"' && !*escaped;
                        *escaped = c == '\\' && !*escaped;
                        Some((i, is_end))
                    });
                    let end = end.filter(|e| e.1).map(|e| e.0).next().unwrap();
                    all.push((name.clone(), rest[..end].replace("\\u{4}", "\u{4}").replace("\\\"", "\"").replace("\\\\", "\\")));
                }
            }
        }
    }

    #[test]
    fn every_text_is_in_the_table() {
        let mut all = vec![];
        asked_for(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        asked_for(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/src"), &mut all);
        assert!(all.len() > 600, "{}", all.len());
        let missing: Vec<_> = all.iter().filter(|(_, text)| hungarian(text).is_none()).collect();
        assert!(missing.is_empty(), "{missing:#?}");
        for what in ["song", "album", "artist", "playlist", "folder", "file", "video", "other"] {
            assert!(hungarian(&format!("{what}\u{4}count")).is_some(), "{what}");
        }
    }

    #[test]
    fn sentences_are_whole() {
        let hu = |en: &str, with: &[&dyn std::fmt::Display]| fill(hungarian(en).unwrap(), with);
        assert_eq!(hu("“{}” was made, with {}", &[&"Nyár", &"12 dal"]), "„Nyár” lejátszási lista létrehozva 12 dallal");
        assert_eq!(hu("{} of {}", &[&25, &"140 dal"]), "140 dalból 25");
        assert_eq!(hu("{} selected  ·  {}  ·  {}", &[&4, &"9 p", &"31 MB"]), "4 kijelölve  ·  9 p  ·  31 MB");
        assert_eq!(hu("{} and the playlist “{}”", &[&"3 dal", &"Őszi"]), "3 dal és egy lejátszási lista („Őszi”)");
        assert_eq!(hu("Copying to “{}”, {} of {}", &[&"iPod", &5, &12]), "Másolás ide: „iPod”, 5/12");
        assert_eq!(hu("{} more copies of {}.", &[&3, &"2 dal"]), "3 további másolat 2 dalból.");
        assert_eq!(hu("{} of {}, not {}", &[&112, &120, &"5 MP3"]), "112 / 120, kimarad: 5 MP3");
    }
}
