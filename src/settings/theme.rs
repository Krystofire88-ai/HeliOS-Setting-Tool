//! The theme of the HeliOS apps. They read it from the settings file themselves, see
//! `src/themes.rs` in the toolkit.

use super::Setting;
use crate::color::Color;
use crate::files;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Program};
use crate::system_file::{self, suggest};
use std::path::Path;

pub const THEME: Setting = Setting {
    name: "theme",
    section: "THEME",
    example: "nord",
    words: &["color", "colour", "dark", "light", "look", "style", "background", "palette"],
    check,
    programs,
};

/// What the toolkit shows while no theme is chosen. It has this one inside, so it needs no file.
const USUAL: &str = "catppuccin_mocha";

fn check(value: &str, home: &Path) -> Result<String> {
    let folder = home.join("Settings/themes");
    let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    let mut themes: Vec<String> = entries
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    themes.push(USUAL.into());
    themes.sort();
    themes.dedup();
    if themes.iter().any(|t| t == value) {
        return Ok(value.into());
    }
    Err(problem(
        format!("there is no theme `{value}`"),
        "",
        format!("{} has no file with this name", folder.display()),
        suggest(value, &themes.iter().map(String::as_str).collect::<Vec<_>>()),
    ))
}

/// The accent in the theme's own file, or in the one it inherits from. `None` if they have none.
pub fn accent_of(theme: &str, home: &Path) -> Option<String> {
    let mut name = theme.to_string();
    // Two themes that inherit each other would never end. The apps report that mistake.
    for _ in 0..10 {
        let text = files::read(&home.join("Settings/themes").join(&name)).ok()?;
        // Only [VARIABLES] and [THEME]: a part such as `button` has values with the same names.
        let mut inside = false;
        let mut values = std::collections::HashMap::new();
        for line in text.lines().map(|line| system_file::without_comment(line).trim()) {
            if line.starts_with('[') {
                inside = matches!(line, "[VARIABLES]" | "[THEME]");
            } else if let Some((key, value)) = line.split_once(':').filter(|_| inside) {
                values.insert(key.trim(), value.trim().trim_matches('"'));
            }
        }
        if let Some(mut value) = values.get("accent").copied() {
            // `accent: $red`, and `red` may lead further.
            for _ in 0..values.len() {
                let Some(next) = value.strip_prefix('$') else { break };
                value = values.get(next)?;
            }
            return Color::parse(value).map(|color| color.to_string());
        }
        name = values.get("inherit")?.strip_prefix("system/")?.to_string();
    }
    None
}

fn programs(home: &Path) -> Vec<Program> {
    vec![Program {
        name: "HeliOS apps",
        kind: Kind::ReadsSettings { file: home.join("Settings/system"), now },
        note: "",
    }]
}

fn now(file: &Path) -> Result<String> {
    // The file is in ~/Settings, and themes are looked up from the home folder.
    let home = file.ancestors().nth(2).unwrap_or(file);
    let settings = system_file::parse(&files::read(file)?, "", home);
    Ok(settings.value(&THEME).unwrap_or(USUAL).into())
}
