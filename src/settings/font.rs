//! The font of windows and the bar, and its size.
//!
//! kitty isn't here on purpose: a terminal needs a font whose letters are all equally wide.

use super::Setting;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Part, Place, Program, Shape, Spot, run};
use crate::system_file::suggest;
use std::path::Path;

pub const FONT: Setting = Setting {
    name: "font",
    section: "LOOK",
    example: "Adwaita Sans",
    words: &["text", "letter", "typeface", "readable", "gtk"],
    check,
    programs,
};

pub const FONT_SIZE: Setting = Setting {
    name: "font_size",
    section: "LOOK",
    example: "10",
    words: &[
        "text", "letter", "small", "smaller", "tiny", "big", "bigger", "large", "larger", "zoom",
        "readable", "gtk",
    ],
    check: check_size,
    programs: programs_size,
};

fn check(value: &str, _: &Path) -> Result<String> {
    // One line for each font file. A font with several names has commas between them.
    let list = run(&["fc-list", ":", "family"])?;
    let mut fonts: Vec<&str> = list.lines().flat_map(|l| l.split(',')).map(str::trim).collect();
    fonts.sort();
    fonts.dedup();
    if fonts.contains(&value) {
        return Ok(value.into());
    }
    let near = suggest(value, &fonts);
    Err(problem(
        format!("the font `{value}` isn't installed"),
        "",
        "`fc-list` doesn't know it",
        // The full list would be hundreds of names.
        if near.starts_with("did you") { near } else { "see all with: fc-list : family".into() },
    ))
}

fn check_size(value: &str, _: &Path) -> Result<String> {
    match value.parse::<f32>() {
        Ok(size) if (4.0..=72.0).contains(&size) => Ok(value.into()),
        _ => Err(problem(
            format!("`{value}` isn't a font size"),
            "",
            "a size is a number from 4 to 72",
            "write it like this: 10",
        )),
    }
}

fn gnome(part: Part) -> Program {
    Program {
        name: "GNOME",
        kind: Kind::Gnome { key: "font-name", part, translate: str::to_string },
        note: "GTK apps",
    }
}

fn programs(home: &Path) -> Vec<Program> {
    let noctalia = |name, section| Program {
        name,
        kind: Kind::File {
            place: Place::Spot(Spot {
                path: home.join(".local/state/noctalia/settings.toml"),
                steps: vec![section, "font_family"],
                shape: Shape::Text,
                pass: 0,
                comment: "#",
            }),
            reload: &["noctalia", "msg", "config-reload"],
            add: "",
        },
        note: "",
    };
    vec![
        gnome(Part::Name),
        noctalia("Noctalia", "[shell]"),
        noctalia("Noctalia's bar", "[bar.default]"),
    ]
}

fn programs_size(_: &Path) -> Vec<Program> {
    vec![gnome(Part::Size)]
}
