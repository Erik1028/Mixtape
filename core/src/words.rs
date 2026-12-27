//! What people read, in their language. The English text itself is the key: what has no translation stays English.
//! The table is the app's; the engine only asks here.

use std::fmt::Display;
use std::sync::OnceLock;

type Words = fn(&str) -> Option<&'static str>;
static WORDS: OnceLock<Words> = OnceLock::new();

/// From now on `words` is asked for each text.
pub fn ask(words: Words) {
    let _ = WORDS.set(words);
}

/// One English word may need two others: what comes after U+0004 only says where it stands.
pub fn t(en: &'static str) -> &'static str {
    WORDS.get().and_then(|w| w(en)).unwrap_or_else(|| en.split('\u{4}').next().unwrap_or(en))
}

/// A number with so many places, and with a comma where it belongs.
pub fn dec(value: f64, places: usize) -> String {
    format!("{value:.places$}").replace('.', t(".\u{4}number"))
}

/// `{}` is what comes next, `{1}` the second one, and `{1#}` only the number at its beginning: "12" of "12 songs".
pub fn fill(text: &str, with: &[&dyn Display]) -> String {
    let (mut out, mut rest, mut next) = (String::new(), text, 0);
    while let Some((before, after)) = rest.split_once('{') {
        out += before;
        let Some((which, behind)) = after.split_once('}') else {
            return out + "{" + after;
        };
        let (number, only) = which.strip_suffix('#').map_or((which, false), |w| (w, true));
        let i = number.parse().unwrap_or(next);
        next = i + 1;
        match with.get(i).map(|w| w.to_string()) {
            Some(said) if only => out.extend(said.chars().take_while(|c| c.is_ascii_digit() || *c == '\u{a0}')),
            Some(said) => out += &said,
            None => out = out + "{" + which + "}",
        }
        rest = behind;
    }
    out + rest
}

/// Like `format!`, in the language of the app. Only `{}` stands for something.
#[macro_export]
macro_rules! say {
    ($en:literal $(, $with:expr)* $(,)?) => {{
        // As many as there are places for: the compiler looks at that here.
        if false {
            let _ = format_args!($en $(, $with)*);
        }
        $crate::words::fill($crate::words::t($en), &[$(&$with),*])
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_filled() {
        let name = "a{b}";
        assert_eq!(say!("“{}” has {} songs", name, 3), "“a{b}” has 3 songs");
        assert_eq!(fill("{1}: „{0}”, {1#} dallal{", &[&"x", &"12 songs"]), "12 songs: „x”, 12 dallal{");
        assert_eq!(fill("{} {} {}", &[&1, &2]), "1 2 {}");
        assert_eq!((t("Stars\u{4}card"), t("Stars")), ("Stars", "Stars"));
    }
}
