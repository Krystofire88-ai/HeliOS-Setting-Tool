//! What a theme in ~/Settings/themes says: its colors, its wallpaper, and the 16 terminal colors
//! worked out from them. What it leaves out is worked out like in the toolkit's `src/theme.rs`.
//! Mistakes in it are skipped here: the HeliOS apps show them, because they use the whole file.

use crate::color::{BLACK, Color, WHITE};
use crate::files;
use crate::problem::{Result, problem};
use crate::system_file::without_comment;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Theme {
    values: HashMap<String, String>,
}

impl Theme {
    /// The theme's own file and the ones it inherits from. The nearer one wins.
    pub fn read(name: &str, home: &Path) -> Theme {
        let mut theme = Theme::default();
        let mut name = name.to_string();
        // Two themes that inherit each other would never end. The apps report that mistake.
        for _ in 0..10 {
            let Ok(text) = files::read(&home.join("Settings/themes").join(&name)) else { break };
            let mut variables = HashMap::new();
            let mut values = HashMap::new();
            // Only these two: a part such as `button` has values with the same names.
            let mut section = "";
            for line in text.lines().map(|line| without_comment(line).trim()) {
                if line.starts_with('[') {
                    section = line;
                } else if let Some((key, value)) = line.split_once(':') {
                    let (key, value) = (key.trim(), value.trim().trim_matches('"'));
                    match section {
                        "[VARIABLES]" => variables.insert(key, value),
                        "[THEME]" => values.insert(key, value),
                        _ => None,
                    };
                }
            }
            for (key, mut value) in values.iter().map(|(key, value)| (*key, *value)) {
                // `accent: $red`, and `red` may lead further.
                for _ in 0..=variables.len() {
                    let next = value.strip_prefix('$').and_then(|name| variables.get(name));
                    value = next.copied().unwrap_or(value);
                }
                theme.values.entry(key.into()).or_insert(value.into());
            }
            let next = values.get("inherit").and_then(|name| name.strip_prefix("system/"));
            let Some(next) = next else { break };
            name = next.into();
        }
        theme
    }

    /// The color as the theme says it. `None` if it doesn't.
    pub fn own(&self, key: &str) -> Option<Color> {
        let mut value = self.values.get(key)?;
        // `link: $accent` means another value of the finished theme.
        for _ in 0..self.values.len() {
            let Some(next) = value.strip_prefix('$') else { break };
            value = self.values.get(next)?;
        }
        Color::parse(value)
    }

    pub fn color(&self, key: &str) -> Color {
        self.own(key).unwrap_or_else(|| self.worked_out(key))
    }

    fn worked_out(&self, key: &str) -> Color {
        let between = |part| self.color("background").mix(self.color("text"), part);
        // Green, yellow, red and blue have a meaning, so they don't come from the other colors.
        let by_background = |on_dark, on_light| if self.is_dark() { on_dark } else { on_light };
        match key {
            "background" => Color(0x1e, 0x1e, 0x2e),
            "text" => Color(0xcd, 0xd6, 0xf4),
            "accent" => Color(0xcb, 0xa6, 0xf7),
            "surface" => between(0.1),
            "selection" => between(0.3),
            // Its own name, because the terminal changes the text on it too, and the apps don't.
            "terminal_selection" => self.color("selection"),
            "border_color" => between(0.2),
            "text_dim" => between(0.75),
            "success" => by_background(Color(0xa6, 0xe3, 0xa1), Color(0x40, 0xa0, 0x2b)),
            "warning" => by_background(Color(0xf9, 0xe2, 0xaf), Color(0xdf, 0x8e, 0x1d)),
            "error" => by_background(Color(0xf3, 0x8b, 0xa8), Color(0xd2, 0x0f, 0x39)),
            "info" => by_background(Color(0x89, 0xdc, 0xeb), Color(0x04, 0xa5, 0xe5)),
            _ => self.color("accent"), // `link`
        }
    }

    pub fn is_dark(&self) -> bool {
        self.color("background").brightness() < 0.2
    }

    /// The text that is easier to read on this color: the theme's background or its text.
    pub fn text_on(&self, color: Color) -> Color {
        color.best_text(self.color("background"), self.color("text"))
    }

    /// Black, red, green, yellow, blue, magenta, cyan, white, and then the same eight brighter.
    pub fn terminal(&self) -> [Color; 16] {
        // A theme calls its colors by their use, so its blue may be the `link` or the `accent`.
        let called = |names: &[&str], keys: &[&str]| {
            let mut colors = keys.iter().map(|key| self.color(key));
            colors.find(|color| names.contains(&color.nearest_gnome_name()))
        };
        // Always reddish, so that an error in the terminal looks like one.
        let usual_red =
            if self.is_dark() { Color(0xf3, 0x8b, 0xa8) } else { Color(0xd2, 0x0f, 0x39) };
        let red = called(&["red"], &["accent", "error"]).unwrap_or(usual_red);
        let blue = called(&["blue"], &["link", "info", "accent"]).unwrap_or(self.color("link"));
        let cyan = called(&["teal"], &["info", "link", "accent"]).unwrap_or(self.color("info"));
        let magenta = self.own("purple");
        let magenta = magenta.or(called(&["purple", "pink"], &["accent", "link", "info"]));
        let magenta = magenta.unwrap_or(red.mix(blue, 0.5));
        let colors = [red, self.color("success"), self.color("warning"), blue, magenta, cyan];

        let between = |part| self.color("background").mix(self.color("text"), part);
        // On a light background "white" is a gray, or programs that write in it can't be read.
        let ([black, white, bright_black, bright_white], brighter) = match self.is_dark() {
            true => ([between(0.35), self.color("text_dim"), between(0.53), WHITE], WHITE),
            false => ([self.color("text"), between(0.65), between(0.75), between(0.55)], BLACK),
        };
        let mut all = [black; 16];
        for (i, color) in colors.into_iter().enumerate() {
            all[i + 1] = color;
            all[i + 9] = color.mix(brighter, 0.2);
        }
        (all[7], all[8], all[15]) = (white, bright_black, bright_white);
        all
    }

    /// The picture it brings along: the one it names, or the first by name in the folder it names.
    /// `None` if it has no line for it, and then the wallpaper stays.
    pub fn wallpaper(&self, home: &Path) -> Option<Result<PathBuf>> {
        let written = self.values.get("wallpaper")?;
        let path = match written.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(written),
        };
        let wrong = |why: &str, fix: &str| {
            Some(Err(problem(
                "the theme's wallpaper can't be shown",
                path.display().to_string(),
                why,
                fix,
            )))
        };
        if !path.is_absolute() {
            return wrong("it doesn't start with ~/ or /", "write the whole path in the theme");
        }
        if path.is_dir() {
            let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
            let first = entries.map(|e| e.path()).filter(|p| is_picture(p)).min();
            return match first {
                Some(picture) => Some(Ok(picture)),
                None => wrong("the folder has no picture in it", "put a PNG, JPEG or WebP there"),
            };
        }
        if !path.exists() {
            return wrong("it isn't there", "correct `wallpaper:` in the theme, or put it back");
        }
        match is_picture(&path) {
            true => Some(Ok(path)),
            false => wrong("it isn't a picture", "name a PNG, JPEG or WebP, or a folder"),
        }
    }
}

fn is_picture(path: &Path) -> bool {
    let ending = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    path.is_file() && ["png", "jpg", "jpeg", "webp"].contains(&ending.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(values: &[(&str, &str)]) -> Theme {
        let values = values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Theme { values }
    }

    #[test]
    fn an_error_in_the_terminal_is_always_reddish() {
        let red = |values| theme(values).terminal()[1].to_string();
        // A red accent is the theme's real red, and a pale error isn't.
        assert_eq!(red(&[("accent", "#f00d2b"), ("error", "#faaaac")]), "#f00d2b");
        assert_eq!(red(&[("accent", "#89b4fa"), ("error", "#e06c75")]), "#e06c75");
        assert_eq!(red(&[("accent", "#89b4fa"), ("error", "#0000ff")]), "#f38ba8");
    }

    #[test]
    fn a_theme_can_name_its_purple_and_the_terminals_selection() {
        let named =
            theme(&[("accent", "#cba6f7"), ("purple", "#bc8cff"), ("selection", "#111111")]);
        assert_eq!(named.terminal()[5].to_string(), "#bc8cff");
        assert_eq!(named.color("terminal_selection").to_string(), "#111111");
        let blue = theme(&[("selection", "#111111"), ("terminal_selection", "#58a6ff")]);
        assert_eq!(blue.color("terminal_selection").to_string(), "#58a6ff");
    }

    #[test]
    fn terminal_text_can_be_read_on_dark_and_light() {
        for (background, text) in [("#1e1e2e", "#cdd6f4"), ("#eff1f5", "#4c4f69")] {
            let theme = theme(&[("background", background), ("text", text)]);
            let colors = theme.terminal();
            // Black on a dark background is meant to be faint. Gray hints and white are not.
            for i in [7, 8, 15] {
                let contrast = colors[i].contrast(theme.color("background"));
                assert!(contrast >= 2.5, "{background}: color{i} has {contrast}");
            }
        }
    }

    #[test]
    fn blue_and_cyan_are_found_by_how_they_look() {
        // One Dark: its link is a cyan, and its blue is the accent.
        let colors = theme(&[("link", "#56b6c2"), ("info", "#56b6c2"), ("accent", "#61afef")]);
        let colors = colors.terminal();
        assert_eq!([colors[4], colors[6]].map(|c| c.to_string()), ["#61afef", "#56b6c2"]);
    }
}
