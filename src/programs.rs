//! Which programs follow the accent, and where each one keeps it.
//!
//! To add a program that keeps its color in a text file, add one `Program` to `all`.

use crate::color::Color;
use crate::problem::{Problem, Result, problem};
use crate::files;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Program {
    pub name: &'static str,
    pub kind: Kind,
    /// Shown after a change, for example what has to be reopened.
    pub note: &'static str,
}

pub enum Kind {
    /// The color stands in a file we may change.
    File { spot: Spot, reload: &'static [&'static str] },
    /// Another program writes this file. We only look whether it followed.
    Follower { spot: Spot },
    /// GNOME's own setting, which only takes a color name.
    Gnome,
    /// It is installed, but can't be changed right now.
    Blocked(Problem),
}

/// Where a color stands: go down the lines until every step was found in order.
/// The color is the first one after the last step, on the same line.
pub struct Spot {
    pub path: PathBuf,
    pub steps: Vec<&'static str>,
    /// Lines starting with this are comments and are skipped.
    pub comment: &'static str,
}

/// Programs that don't follow yet. `helios` says so instead of keeping quiet.
pub const NOT_YET: &str = "Zen, Qt apps";

pub fn all(home: &Path) -> Vec<Program> {
    let config = home.join(".config");
    let spot = |path: &str, steps: &[&'static str], comment| Spot {
        path: config.join(path),
        steps: steps.to_vec(),
        comment,
    };

    let mut programs = vec![];
    programs.extend(noctalia(&config));
    programs.extend([
        Program {
            name: "GTK 4",
            kind: Kind::Follower {
                spot: spot("gtk-4.0/noctalia.css", &["@define-color accent_color"], "/*"),
            },
            note: "through Noctalia, open windows after reopening them",
        },
        Program {
            name: "niri",
            kind: Kind::File {
                spot: spot("niri/config.kdl", &["focus-ring", "active-color"], "//"),
                reload: &[], // niri notices by itself
            },
            note: "",
        },
        Program {
            name: "kitty",
            kind: Kind::File {
                spot: spot("kitty/current-theme.conf", &["cursor"], "#"),
                // This signal is kitty's own way to say "read your settings again".
                reload: &["pkill", "-USR1", "-x", "kitty"],
            },
            note: "the cursor",
        },
        Program {
            name: "anyrun",
            kind: Kind::File {
                spot: spot("anyrun/style.css", &["@define-color accent"], "/*"),
                reload: &[], // it starts fresh every time
            },
            note: "",
        },
        Program { name: "GNOME", kind: Kind::Gnome, note: "" },
    ]);
    programs.retain(|p| match &p.kind {
        Kind::File { spot, .. } | Kind::Follower { spot } => spot.path.exists(),
        Kind::Gnome => gnome_accent().is_ok(),
        Kind::Blocked(_) => true,
    });
    programs
}

/// Noctalia keeps its colors in a palette, once for dark and once for light mode.
fn noctalia(config: &Path) -> Option<Program> {
    let scheme = run(&["noctalia", "msg", "color-scheme-get"]).ok()?;
    let kind = match scheme.split_once(' ') {
        Some(("custom", name)) => {
            let light = run(&["noctalia", "msg", "theme-mode-get"]).is_ok_and(|m| m == "light");
            Kind::File {
                spot: Spot {
                    path: config.join(format!("noctalia/palettes/{name}.json")),
                    steps: vec![if light { "\"light\"" } else { "\"dark\"" }, "\"mPrimary\""],
                    comment: "//",
                },
                reload: &["noctalia", "msg", "config-reload"],
            }
        }
        _ => Kind::Blocked(problem(
            "Noctalia's accent can't be changed",
            format!("Noctalia uses the color scheme \"{scheme}\""),
            "only a palette of your own has a file that can be changed",
            "choose a custom palette in Noctalia's settings",
        )),
    };
    Some(Program { name: "Noctalia", kind, note: "" })
}

impl Spot {
    pub fn find(&self, text: &str) -> Result<Range<usize>> {
        let mut steps = self.steps.iter().peekable();
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            let line_start = start;
            start += line.len();
            if line.trim_start().starts_with(self.comment) {
                continue;
            }
            let mut at = 0;
            while let Some(step) = steps.peek() {
                match find_word(&line[at..], step) {
                    Some(end) => at += end,
                    None => break,
                }
                steps.next();
            }
            if steps.peek().is_none() {
                let Some(hash) = line[at..].find('#') else { break };
                let from = at + hash;
                let digits = line[from + 1..].bytes().take_while(u8::is_ascii_alphanumeric).count();
                return Ok(line_start + from..line_start + from + 1 + digits);
            }
        }
        Err(problem(
            "the accent isn't where it should be",
            self.path.display().to_string(),
            format!("no color was found after `{}`", self.steps.join("`, then `")),
            "add that line again, or tell helios the new place in src/programs.rs",
        ))
    }

    pub fn color(&self, text: &str) -> Result<Color> {
        let found = &text[self.find(text)?];
        Color::parse(found).ok_or_else(|| {
            problem(
                format!("`{found}` isn't a color"),
                self.path.display().to_string(),
                "a color is # and then 3 or 6 of the characters 0-9 and a-f",
                "correct it there",
            )
        })
    }
}

/// The end of `word` in `line`, but only as a whole word:
/// `cursor` isn't found in `cursor_trail`, nor `active-color` in `inactive-color`.
fn find_word(line: &str, word: &str) -> Option<usize> {
    let part_of_word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    line.match_indices(word).map(|(i, _)| (i, i + word.len())).find_map(|(from, to)| {
        let before = line[..from].chars().next_back().is_some_and(part_of_word);
        let after = line[to..].chars().next().is_some_and(part_of_word);
        (!before && !after).then_some(to)
    })
}

impl Program {
    /// What the program has now, as text: a color, or a name for GNOME.
    pub fn current(&self) -> Result<String> {
        match &self.kind {
            Kind::File { spot, .. } | Kind::Follower { spot } => {
                Ok(spot.color(&files::read(&spot.path)?)?.to_string())
            }
            Kind::Gnome => gnome_accent(),
            Kind::Blocked(problem) => Err(problem.clone()),
        }
    }

    /// What the program should have for this accent.
    pub fn wanted(&self, accent: Color) -> String {
        match self.kind {
            Kind::Gnome => accent.nearest_gnome_name().to_string(),
            _ => accent.to_string(),
        }
    }
}

fn gnome_accent() -> Result<String> {
    run(&["gsettings", "get", "org.gnome.desktop.interface", "accent-color"])
        .map(|v| v.trim_matches('\'').to_string())
}

pub fn set_gnome_accent(name: &str) -> Result<()> {
    run(&["gsettings", "set", "org.gnome.desktop.interface", "accent-color", name]).map(|_| ())
}

/// Runs a program and gives back what it printed, without the last line break.
pub fn run(command: &[&str]) -> Result<String> {
    let failed = |why: String| {
        problem(
            format!("`{}` failed", command[0]),
            command.join(" "),
            why,
            "run that line yourself to see more",
        )
    };
    let out = Command::new(command[0])
        .args(&command[1..])
        .output()
        .map_err(|e| failed(e.to_string()))?;
    if !out.status.success() {
        return Err(failed(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, steps: &[&'static str], comment: &'static str) -> Option<String> {
        let spot = Spot { path: "x".into(), steps: steps.to_vec(), comment };
        spot.find(text).ok().map(|at| text[at].to_string())
    }

    #[test]
    fn finds_the_right_color_and_no_other() {
        let niri = "border {\n active-color \"#111111\"\n}\n// focus-ring\nfocus-ring {\n \
                    inactive-color \"#222222\"\n active-color \"#f00d2b\"\n}\n";
        assert_eq!(found(niri, &["focus-ring", "active-color"], "//").unwrap(), "#f00d2b");

        let kitty = "#cursor #111111\ncursor_trail 3\ncursor #f00d2b\n";
        assert_eq!(found(kitty, &["cursor"], "#").unwrap(), "#f00d2b");

        let json = "{\"dark\": {\"mOnPrimary\": \"#111111\", \"mPrimary\": \"#f00d2b\"}}";
        assert_eq!(found(json, &["\"dark\"", "\"mPrimary\""], "//").unwrap(), "#f00d2b");
    }

    #[test]
    fn never_takes_a_color_from_another_line() {
        assert_eq!(found("cursor none\nbackground #111111\n", &["cursor"], "#"), None);
    }
}
