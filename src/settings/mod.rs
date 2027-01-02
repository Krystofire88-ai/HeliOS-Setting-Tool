//! Every setting is one file here with four parts: its name and place in the settings
//! file, words to find it by, a check of the value, and the programs that follow it.
//!
//! To add a setting, copy `cursor.rs`, change it, and add it to `ALL`.

mod accent;
mod cursor;
mod file_picker;
mod font;
pub mod sound;
pub mod startup;
mod theme;

pub use accent::{ACCENT, not_set_up};
pub use theme::{PALETTE, THEME};

use crate::problem::Result;
use crate::programs::Program;
use std::path::Path;

pub struct Setting {
    pub name: &'static str,
    pub section: &'static str,
    /// Shown in help and errors.
    pub example: &'static str,
    /// Everyday words for `helios find`, small letters, for people who don't know the name.
    /// Its programs and its value are found without standing here.
    pub words: &'static [&'static str],
    /// Gives the value back the way helios writes it, or says what is wrong with it.
    pub check: fn(&str, &Path) -> Result<String>,
    /// Which programs follow, the most important one first.
    pub programs: fn(&Path) -> Vec<Program>,
}

pub const ALL: [&Setting; 9] = [
    &ACCENT,
    &font::FONT,
    &font::FONT_SIZE,
    &cursor::CURSOR,
    &sound::SOUNDS,
    &sound::SOUND_VOLUME,
    &file_picker::FILE_PICKER,
    &startup::STARTUP,
    &THEME,
];

impl Setting {
    pub fn find(name: &str) -> Option<&'static Setting> {
        ALL.into_iter().find(|s| s.name == name)
    }

    /// A list has one line for each entry, not `name: value`.
    pub fn is_list(&self) -> bool {
        self.name == startup::STARTUP.name
    }

    /// The programs on this computer that follow.
    pub fn programs(&self, home: &Path) -> Vec<Program> {
        let mut programs = (self.programs)(home);
        programs.retain(Program::exists);
        programs
    }

    /// What the first program has that has a value.
    pub fn now(&self, home: &Path) -> Option<String> {
        self.programs(home)
            .iter()
            .filter_map(|p| p.current().ok())
            .find_map(|value| (self.check)(&value, home).ok())
    }

    /// Every value the programs have now, each with the names of the programs that have it.
    pub fn all_now(&self, home: &Path) -> Vec<(String, Vec<&'static str>)> {
        let mut values: Vec<(String, Vec<_>)> = vec![];
        for p in self.programs(home) {
            let checked = p.current().and_then(|value| (self.check)(&value, home));
            let Some(value) = checked.ok().filter(|v| !v.is_empty()) else { continue };
            match values.iter_mut().find(|(v, _)| *v == value) {
                Some((_, names)) => names.push(p.name),
                None => values.push((value, vec![p.name])),
            }
        }
        values
    }
}

/// The names of all folders in these places that contain `inside`.
fn folders_with(places: &[std::path::PathBuf], inside: &str) -> Vec<String> {
    let mut names: Vec<String> = places
        .iter()
        .filter_map(|place| std::fs::read_dir(place).ok())
        .flat_map(|entries| entries.flatten())
        .filter(|e| e.path().join(inside).exists())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    names.dedup();
    names
}
