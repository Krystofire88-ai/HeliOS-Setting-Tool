//! Colors such as `#F00D2B`, and the nearest of the nine accents GNOME knows.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

pub const WHITE: Color = Color(255, 255, 255);
pub const BLACK: Color = Color(0, 0, 0);

impl Color {
    /// Reads `#rgb` or `#rrggbb`. Anything else is `None`.
    pub fn parse(text: &str) -> Option<Color> {
        let digits = text.strip_prefix('#')?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let full = match digits.len() {
            3 => digits.chars().flat_map(|c| [c, c]).collect(),
            6 => digits.to_string(),
            _ => return None,
        };
        let part = |i: usize| u8::from_str_radix(&full[i..i + 2], 16).ok();
        Some(Color(part(0)?, part(2)?, part(4)?))
    }

    /// GNOME takes only these names, so it gets the one with the closest hue.
    /// Comparing hue and not brightness keeps a dark red "red".
    pub fn nearest_gnome_name(self) -> &'static str {
        // The hues of GNOME's own accents, in degrees around the color wheel.
        const HUES: [(&str, i32); 8] = [
            ("red", 353),
            ("orange", 23),
            ("yellow", 41),
            ("green", 131),
            ("teal", 189),
            ("blue", 213),
            ("purple", 285),
            ("pink", 331),
        ];
        let Some(hue) = self.hue() else { return "slate" };
        let apart = |other: i32| {
            let d = (hue - other).abs();
            d.min(360 - d)
        };
        HUES.iter().min_by_key(|(_, h)| apart(*h)).unwrap().0
    }

    /// What people call this color, for `helios find`.
    pub fn names(self) -> &'static [&'static str] {
        let most = self.0.max(self.1).max(self.2);
        // Below this it looks black, whatever its hue.
        if most < 0x20 {
            return &["black"];
        }
        match self.nearest_gnome_name() {
            "slate" if most < 0x40 => &["black"],
            "slate" if most > 0xd0 => &["white"],
            "slate" => &["gray", "grey", "slate"],
            "red" => &["red"],
            "orange" => &["orange"],
            "yellow" => &["yellow"],
            "green" => &["green"],
            "teal" => &["teal", "cyan", "turquoise"],
            "blue" => &["blue"],
            "purple" => &["purple", "violet", "magenta"],
            "pink" => &["pink"],
            _ => &[],
        }
    }

    /// `part` 0 is this color, 1 the other one.
    pub fn mix(self, other: Color, part: f64) -> Color {
        let one = |a: u8, b: u8| (a as f64 * (1.0 - part) + b as f64 * part).round() as u8;
        Color(one(self.0, other.0), one(self.1, other.1), one(self.2, other.2))
    }

    /// How bright it looks: 0 is black, 1 is white. Green counts most, because eyes see it best.
    pub fn brightness(self) -> f64 {
        let part = |part: u8| {
            let part = part as f64 / 255.0;
            if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(self.0) + 0.7152 * part(self.1) + 0.0722 * part(self.2)
    }

    /// From 1, which can't be told apart, to 21, black on white. The web's rules ask for 4.5 for text.
    pub fn contrast(self, other: Color) -> f64 {
        let (a, b) = (self.brightness(), other.brightness());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The text color that is easier to read on this one. If neither is good, white or black.
    /// The toolkit chooses the same way, see `best_on` in its `src/theme.rs`.
    pub fn best_text(self, one: Color, other: Color) -> Color {
        let best = if self.contrast(one) >= self.contrast(other) { one } else { other };
        match self.contrast(best) >= 4.5 {
            true => best,
            // The formula rates white too low on strong colors such as red.
            false if self.contrast(WHITE) >= 4.0 => WHITE,
            false => BLACK,
        }
    }

    /// 0 is red, 120 green, 240 blue. `None` for colors that look gray.
    fn hue(self) -> Option<i32> {
        let (r, g, b) = (self.0 as i32, self.1 as i32, self.2 as i32);
        let most = r.max(g).max(b);
        let range = most - r.min(g).min(b);
        if range * 10 <= most * 3 {
            return None;
        }
        let hue = if most == r {
            60 * (g - b) / range
        } else if most == g {
            120 + 60 * (b - r) / range
        } else {
            240 + 60 * (r - g) / range
        };
        Some(hue.rem_euclid(360))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_long_and_short_colors() {
        assert_eq!(Color::parse("#F00D2B").unwrap().to_string(), "#f00d2b");
        assert_eq!(Color::parse("#f80").unwrap().to_string(), "#ff8800");
    }

    #[test]
    fn refuses_what_is_no_color() {
        for text in ["F00D2B", "#AA010", "#ggg", "#", "", "#f00d2b80", "#é1"] {
            assert_eq!(Color::parse(text), None, "{text}");
        }
    }

    #[test]
    fn text_on_a_color_can_be_read() {
        let c = |text| Color::parse(text).unwrap();
        assert_eq!(WHITE.contrast(BLACK).round(), 21.0);
        // Neither of my_red's own colors is good enough on its accent.
        assert_eq!(c("#f00d2b").best_text(c("#040d12"), c("#cccddd")), WHITE);
        assert_eq!(c("#cba6f7").best_text(c("#1e1e2e"), c("#cdd6f4")), c("#1e1e2e"));
        assert_eq!(c("#8839ef").best_text(c("#eff1f5"), c("#4c4f69")), c("#eff1f5"));
        for text in ["#808080", "#777777", "#00ff00", "#ff00ff"] {
            assert!(c(text).contrast(c(text).best_text(c(text), c(text))) >= 4.0, "{text}");
        }
    }

    #[test]
    fn finds_the_nearest_gnome_accent() {
        for (color, name) in [
            ("#F00D2B", "red"),
            ("#3d0008", "red"),
            ("#3a8be0", "blue"),
            ("#001040", "blue"),
            ("#ff8800", "orange"),
            ("#111111", "slate"),
            ("#6f8396", "slate"),
        ] {
            assert_eq!(Color::parse(color).unwrap().nearest_gnome_name(), name, "{color}");
        }
    }

    #[test]
    fn knows_what_people_call_a_color() {
        for (color, name) in [
            ("#F00D2B", "red"),
            ("#3a8be0", "blue"),
            ("#00ffff", "cyan"),
            ("#ff00ff", "magenta"),
            ("#808080", "grey"),
            ("#ffffff", "white"),
            ("#040d12", "black"),
            ("#000000", "black"),
        ] {
            assert!(Color::parse(color).unwrap().names().contains(&name), "{color}");
        }
        // A new name in `nearest_gnome_name` needs one here too.
        for hue in ["#f00", "#f80", "#fc0", "#0f0", "#0cf", "#00f", "#a0f", "#f08"] {
            assert!(!Color::parse(hue).unwrap().names().is_empty(), "{hue}");
        }
    }
}
