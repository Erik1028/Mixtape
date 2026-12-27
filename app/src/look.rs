//! The window's colors: a background and an accent, and all that is made of these two.

use crate::draw::{Color, mix, rgb};

const WHITE: Color = rgb(255, 255, 255);
const BLACK: Color = rgb(0, 0, 0);

/// By name: the cards, the rail, panels on a card, what the mouse is on, lines, and lines around something.
pub const BACKGROUNDS: [(&str, [Color; 6]); 6] = [
    ("Graphite", [rgb(29, 30, 34), rgb(22, 23, 26), rgb(40, 43, 48), rgb(38, 42, 46), rgb(44, 46, 51), rgb(44, 47, 49)]),
    ("Midnight", [rgb(19, 24, 43), rgb(13, 16, 32), rgb(32, 40, 64), rgb(28, 35, 58), rgb(30, 37, 60), rgb(38, 47, 76)]),
    ("Carbon", [rgb(12, 12, 14), rgb(3, 3, 4), rgb(26, 26, 30), rgb(24, 24, 28), rgb(26, 27, 31), rgb(34, 35, 40)]),
    ("Mocha", [rgb(36, 29, 25), rgb(27, 20, 17), rgb(54, 43, 37), rgb(50, 40, 34), rgb(50, 41, 35), rgb(62, 50, 43)]),
    ("Forest", [rgb(20, 34, 28), rgb(13, 24, 19), rgb(31, 49, 40), rgb(27, 43, 35), rgb(29, 45, 37), rgb(39, 58, 48)]),
    ("Plum", [rgb(33, 26, 42), rgb(24, 18, 32), rgb(48, 39, 60), rgb(43, 35, 54), rgb(45, 37, 56), rgb(57, 47, 71)]),
];

pub const ACCENTS: [(&str, Color); 8] = [
    ("Teal", rgb(0, 200, 170)),
    ("Blue", rgb(42, 130, 246)),
    ("Indigo", rgb(120, 110, 245)),
    ("Purple", rgb(176, 92, 246)),
    ("Pink", rgb(245, 92, 138)),
    ("Red", rgb(240, 82, 76)),
    ("Orange", rgb(255, 149, 56)),
    ("Green", rgb(54, 200, 110)),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Behind the cards: at the window's top, and at its bottom.
    pub top: Color,
    pub bottom: Color,
    pub rail: Color,
    pub card: Color,
    /// Under the song on the strip.
    pub deck: Color,
    pub panel: Color,
    pub hover: Color,
    pub line: Color,
    pub border: Color,
    pub accent: Color,
    /// For words and signs, and for words on something that has a little of the accent.
    pub bright: Color,
    pub glow: Color,
    /// For what is on the accent itself.
    pub on_accent: Color,
    pub text: Color,
    pub subtle: Color,
    pub faint: Color,
    pub warn: Color,
    pub bad: Color,
    /// Over the window while something is asked.
    pub veil: Color,
    pub menu: Color,
    /// Around menus, buttons and fields, and what is switched off.
    pub edge: Color,
    /// Fields, tips, and what a bar runs in; that of a slider; what can be pushed in it; an empty box.
    pub field: Color,
    pub groove: Color,
    pub thumb: Color,
    pub empty: Color,
    /// The bar of the chosen songs.
    pub bar: Color,
    /// The bars over the cover and the line of the playing song. With a cover it has a little of that one's color.
    pub tint: Color,
}

/// How bright it seems, 0 to 255.
fn light(c: Color) -> f32 {
    0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32
}

/// "#2A82F6".
pub fn hex(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

/// One of the names, or a color of one's own.
pub fn accent(name: &str) -> Option<Color> {
    let digits = name.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
    let own = digits.and_then(|d| u32::from_str_radix(d, 16).ok()).map(|n| rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
    own.or_else(|| ACCENTS.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map(|a| a.1))
}

impl Look {
    /// By their names. One that isn't known is the first one, as in the other Mixtape.
    pub fn new(background: &str, accent_name: &str) -> Look {
        let [card, rail, panel, hover, line, border] = BACKGROUNDS.iter().find(|b| b.0.eq_ignore_ascii_case(background)).unwrap_or(&BACKGROUNDS[0]).1;
        let accent = accent(accent_name).unwrap_or(ACCENTS[0].1);
        let bright = mix(accent, WHITE, 0.28);
        let lighter = |k: f32| mix(border, WHITE, k);
        let dark = mix(rail, BLACK, 0.38);
        Look {
            top: mix(dark, accent, 0.04),
            bottom: mix(mix(rail, BLACK, 0.3), accent, 0.13),
            rail,
            card,
            deck: mix(card, panel, 0.3),
            panel,
            hover,
            line,
            border,
            accent,
            bright,
            glow: mix(bright, WHITE, 0.3),
            on_accent: if light(accent) > 130.0 { rgb(12, 16, 18) } else { WHITE },
            text: rgb(242, 242, 243),
            subtle: rgb(168, 172, 176),
            faint: rgb(138, 143, 152),
            warn: rgb(240, 160, 90),
            bad: rgb(244, 122, 122),
            veil: mix(rail, BLACK, 0.5),
            menu: mix(border, BLACK, 0.33),
            edge: lighter(0.09),
            field: lighter(0.04),
            groove: lighter(0.12),
            thumb: lighter(0.19),
            empty: lighter(0.3),
            bar: mix(panel, WHITE, 0.07),
            tint: accent,
        }
    }

    /// The song that plays has this cover, or none.
    pub fn tinted(self, cover: Option<&image::RgbaImage>) -> Look {
        let middle = cover.map(|c| image::imageops::resize(c, 1, 1, image::imageops::FilterType::Triangle).get_pixel(0, 0).0);
        // Gray, black and white say nothing.
        let color = middle.map(|[r, g, b, _]| rgb(r, g, b)).filter(|c| {
            let (most, least) = (c.0.max(c.1).max(c.2) as f32, c.0.min(c.1).min(c.2) as f32);
            most - least >= 0.22 * most && (0.12..=0.9).contains(&(light(*c) / 255.0))
        });
        Look { tint: color.map_or(self.accent, |c| mix(c, self.bright, 0.42)), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_that_can_be_read() {
        let part = |v: u8| if v < 11 { v as f32 / 255.0 / 12.92 } else { ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4) };
        let shine = |c: Color| 0.2126 * part(c.0) + 0.7152 * part(c.1) + 0.0722 * part(c.2);
        let contrast = |a: Color, b: Color| (shine(a).max(shine(b)) + 0.05) / (shine(a).min(shine(b)) + 0.05);
        for (background, _) in BACKGROUNDS {
            for (name, _) in ACCENTS {
                let l = Look::new(background, name);
                for ground in [l.card, l.rail, l.panel, l.menu, l.deck, l.hover, l.field, l.bar] {
                    assert!(contrast(l.text, ground) > 7.0 && contrast(l.subtle, ground) > 4.0, "{background}");
                }
                assert!(contrast(l.on_accent, l.accent) > 3.4 && contrast(l.bright, l.card) > 4.4, "{background} {name}: {} {}", contrast(l.on_accent, l.accent), contrast(l.bright, l.card));
            }
        }
    }

    #[test]
    fn names_and_own_colors() {
        // As it was before there was a choice.
        let l = Look::new("Midnight", "Blue");
        assert_eq!([l.card, l.rail, l.accent, l.on_accent], [rgb(19, 24, 43), rgb(13, 16, 32), rgb(42, 130, 246), WHITE]);
        assert_eq!(accent("#ff8000"), Some(rgb(255, 128, 0)));
        assert_eq!(hex(rgb(255, 128, 0)), "#FF8000");
        assert!(["", "#ff80", "#gg8000", "#+12345", "Mauve"].iter().all(|n| accent(n).is_none()));
        assert_eq!(Look::new("?", "?"), Look::new("Graphite", "Teal"));
    }
}
