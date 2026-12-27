//! Every change is one numbered folder with what is needed to take it back:
//!
//!     ~/.local/state/helios/history/0007/
//!         info                    time, who, old and new accent
//!         niri.before  .after     the whole file, before and after the change
//!         undone                  only there once it was taken back

use crate::color::Color;
use crate::files;
use crate::problem::{Result, problem};
use crate::programs::run;
use std::fs;
use std::path::{Path, PathBuf};

const KEEP: usize = 100;

pub struct Change {
    folder: PathBuf,
    pub time: String,
    pub by: String,
    pub old: Color,
    pub new: Color,
}

impl Change {
    pub fn start(state: &Path, by: &str, old: Color, new: Color) -> Result<Change> {
        let last = numbers(state).last().copied().unwrap_or(0);
        let folder = state.join("history").join(format!("{:04}", last + 1));
        let time = run(&["date", "+%F %H:%M"])?;
        files::write(&folder.join("info"), &format!("{time}\n{by}\n{old}\n{new}\n"))?;
        for number in numbers(state).iter().rev().skip(KEEP) {
            // An old entry that can't be removed only costs a little space.
            let _ = fs::remove_dir_all(state.join("history").join(format!("{number:04}")));
        }
        Ok(Change { folder, time, by: by.into(), old, new })
    }

    pub fn keep(&self, name: &str, when: &str, text: &str) -> Result<()> {
        files::write(&self.folder.join(format!("{name}.{when}")), text)
    }

    /// `None` if this change didn't touch that program.
    pub fn kept(&self, name: &str, when: &str) -> Option<String> {
        fs::read_to_string(self.folder.join(format!("{name}.{when}"))).ok()
    }

    pub fn is_undone(&self) -> bool {
        self.folder.join("undone").exists()
    }

    pub fn mark_undone(&self) -> Result<()> {
        files::write(&self.folder.join("undone"), "")
    }
}

/// All changes, oldest first. A damaged entry is reported, not skipped.
pub fn all(state: &Path) -> Result<Vec<Change>> {
    let mut changes = vec![];
    for number in numbers(state) {
        let folder = state.join("history").join(format!("{number:04}"));
        let info = files::read(&folder.join("info"))?;
        let lines: Vec<&str> = info.lines().collect();
        let change = match lines[..] {
            [time, by, old, new] => Color::parse(old).zip(Color::parse(new)).map(|(old, new)| {
                Change { folder: folder.clone(), time: time.into(), by: by.into(), old, new }
            }),
            _ => None,
        };
        changes.push(change.ok_or_else(|| {
            problem(
                "one entry of the history is damaged",
                folder.display().to_string(),
                "its `info` file should have four lines: time, who, old and new color",
                "remove that folder. Only this one change can't be undone then",
            )
        })?);
    }
    Ok(changes)
}

fn numbers(state: &Path) -> Vec<u32> {
    let entries = fs::read_dir(state.join("history")).into_iter().flatten().flatten();
    let mut all: Vec<u32> =
        entries.filter_map(|e| e.file_name().to_str().and_then(|n| n.parse().ok())).collect();
    all.sort();
    all
}
