//! Every change is one numbered folder with what is needed to take it back:
//!
//!     ~/.local/state/helios/history/0007/
//!         info                    time, who, then setting, old and new value, a line each
//!         niri.before  .after     the whole file, before and after the change
//!         undone                  only there once it was taken back

use crate::files;
use crate::problem::{Result, problem};
use crate::programs::run;
use crate::settings::{ACCENT, Setting};
use std::fs;
use std::path::{Path, PathBuf};

const KEEP: usize = 100;

pub struct Change {
    folder: PathBuf,
    pub time: String,
    pub by: String,
    /// More than one if you changed several lines of the settings file at once.
    pub steps: Vec<Step>,
}

#[derive(Clone)]
pub struct Step {
    pub setting: &'static Setting,
    pub old: String,
    pub new: String,
}

impl Step {
    pub fn describe(&self) -> String {
        let show = |value: &str| value.replace('\t', ", ");
        format!("{}: {} -> {}", self.setting.name, show(&self.old), show(&self.new))
    }
}

impl Change {
    pub fn start(state: &Path, by: &str, steps: Vec<Step>) -> Result<Change> {
        let last = numbers(state).last().copied().unwrap_or(0);
        let folder = state.join("history").join(format!("{:04}", last + 1));
        let time = run(&["date", "+%F %H:%M"])?;
        let mut info = format!("{time}\n{by}\n");
        for step in &steps {
            info += &format!("{}\n{}\n{}\n", step.setting.name, step.old, step.new);
        }
        files::write(&folder.join("info"), &info)?;
        for number in numbers(state).iter().rev().skip(KEEP) {
            // An old entry that can't be removed only costs a little space.
            let _ = fs::remove_dir_all(state.join("history").join(format!("{number:04}")));
        }
        Ok(Change { folder, time, by: by.into(), steps })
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
        let steps = match lines[..] {
            // Written before there was anything else than the accent.
            [_, _, old, new] => {
                Some(vec![Step { setting: &ACCENT, old: old.into(), new: new.into() }])
            }
            [_, _, ref rest @ ..] if !rest.is_empty() && rest.len() % 3 == 0 => rest
                .chunks(3)
                .map(|s| {
                    let setting = Setting::find(s[0])?;
                    Some(Step { setting, old: s[1].into(), new: s[2].into() })
                })
                .collect(),
            _ => None,
        };
        let change = steps.map(|steps| Change {
            folder: folder.clone(),
            time: lines[0].into(),
            by: lines[1].into(),
            steps,
        });
        changes.push(change.ok_or_else(|| {
            problem(
                "one entry of the history is damaged",
                folder.display().to_string(),
                "its `info` file should have the time, who, and then setting, old and new value",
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
