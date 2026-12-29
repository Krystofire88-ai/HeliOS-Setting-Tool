//! The mouse cursor's theme.

use super::{Setting, folders_with};
use crate::problem::{Result, problem};
use crate::programs::{Kind, Part, Place, Program, Shape, Spot};
use crate::system_file::suggest;
use std::path::Path;

pub const CURSOR: Setting = Setting {
    name: "cursor",
    section: "LOOK",
    example: "capitaine-cursors",
    words: &["mouse", "pointer", "arrow", "theme", "gtk"],
    check,
    programs,
};

fn check(value: &str, home: &Path) -> Result<String> {
    let places = [home.join(".local/share/icons"), home.join(".icons"), "/usr/share/icons".into()];
    let themes = folders_with(&places, "cursors");
    if themes.iter().any(|t| t == value) {
        return Ok(value.into());
    }
    Err(problem(
        format!("there is no cursor theme `{value}`"),
        "",
        "no folder with this name in ~/.local/share/icons, ~/.icons or /usr/share/icons has cursors in it",
        suggest(value, &themes.iter().map(String::as_str).collect::<Vec<_>>()),
    ))
}

fn programs(home: &Path) -> Vec<Program> {
    vec![
        Program {
            name: "GNOME",
            kind: Kind::Gnome { key: "cursor-theme", part: Part::All, translate: str::to_string },
            note: "GTK apps",
        },
        Program {
            name: "niri",
            kind: Kind::File {
                place: Place::Spot(Spot {
                    path: home.join(".config/niri/config.kdl"),
                    steps: vec!["xcursor-theme"],
                    shape: Shape::Text,
                    pass: 0,
                    comment: "//",
                }),
                reload: &[], // niri notices by itself
                add: "\n// Written by helios. The cursor comes from ~/Settings/system\n\
                      cursor {\n    xcursor-theme \"{value}\"\n}\n",
            },
            note: "the desktop, and apps you start from now on",
        },
    ]
}
