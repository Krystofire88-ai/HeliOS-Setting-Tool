//! Which window opens when an app asks the system for a file.
//! Apps with a picker of their own don't ask, so they keep it.

use super::Setting;
use crate::files;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Place, Program, Shape, Spot};
use crate::system_file::suggest;
use std::path::{Path, PathBuf};

pub const FILE_PICKER: Setting = Setting {
    name: "file_picker",
    section: "DEFAULTS",
    example: "gtk",
    words: &[
        "dialog", "open", "save", "upload", "download", "attach", "choose", "browse", "folder",
        "portal",
    ],
    check,
    programs,
};

fn check(value: &str, home: &Path) -> Result<String> {
    let folder = "share/xdg-desktop-portal/portals";
    let places = [home.join(".local").join(folder), PathBuf::from("/usr").join(folder)];
    let mut pickers: Vec<String> = places
        .iter()
        .filter_map(|place| std::fs::read_dir(place).ok())
        .flat_map(|entries| entries.flatten())
        .filter(|e| files::read(&e.path()).is_ok_and(|text| text.contains("portal.FileChooser")))
        .filter_map(|e| Some(e.path().file_stem()?.to_str()?.to_string()))
        .collect();
    pickers.sort();
    if pickers.iter().any(|p| p == value) {
        return Ok(value.into());
    }
    Err(problem(
        format!("there is no file picker `{value}`"),
        "",
        "only these programs offer one to other apps",
        suggest(value, &pickers.iter().map(String::as_str).collect::<Vec<_>>()),
    ))
}

fn programs(home: &Path) -> Vec<Program> {
    vec![Program {
        name: "apps that ask the system",
        kind: Kind::File {
            place: Place::Spot(Spot {
                path: home.join(".config/xdg-desktop-portal/portals.conf"),
                steps: vec!["org.freedesktop.impl.portal.FileChooser"],
                shape: Shape::Text,
                pass: 0,
                comment: "#",
            }),
            // It only reads its file when it starts.
            reload: &["systemctl", "--user", "try-restart", "xdg-desktop-portal.service"],
            add: "",
        },
        note: "",
    }]
}
