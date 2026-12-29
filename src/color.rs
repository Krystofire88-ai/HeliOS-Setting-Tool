//! Colors such as `#F00D2B`, and the nearest of the nine accents GNOME knows.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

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
