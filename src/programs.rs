//! Which programs follow the accent, and where each one keeps it.
//!
//! To add a program that keeps its color in a text file, add one `Program` to `all`.

use crate::color::Color;
use crate::files;
use crate::problem::{Problem, Result, problem};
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
    File {
        spot: Spot,
        reload: &'static [&'static str],
        /// Written at the end of the file if it has no accent yet, with the color
        /// in place of `{accent}`. Empty if the color must already be there.
        add: &'static str,
    },
    /// Another program writes this file. We only look whether it followed.
    Follower {
        spot: Spot,
        /// A file to write again unchanged, for apps that only notice when this one is new.
        nudge: Option<PathBuf>,
    },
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
    /// How many colors to pass over first. Only lists of colors need this.
    pub pass: usize,
    /// Lines starting with this are comments and are skipped.
    pub comment: &'static str,
}

/// What `current` says when a file has no accent yet, but may get one.
pub const NONE_YET: &str = "no accent yet";

const OBS_STYLE: &str = "obs-studio/themes/HeliOS.ovt";

const ZEN_LINES: &str = "
/* Written by helios. The accent comes from ~/Settings/system */
:root:not([zen-private-window='true']), zen-workspace { --zen-primary-color: {accent} !important; }
";

/// Programs that need a step from you first. `helios` says so instead of keeping quiet.
pub fn not_set_up(home: &Path) -> Vec<&'static str> {
    let has = |path: &str| home.join(".config").join(path).exists();
    let mut names = vec![];
    if !has("qt6ct/colors/noctalia.conf") {
        names.push("Qt apps (see README)");
    }
    if has("obs-studio") && !has(OBS_STYLE) {
        names.push("OBS (see README)");
    }
    names
}

pub fn all(home: &Path) -> Vec<Program> {
    let config = home.join(".config");
    let spot = |path: &str, steps: &[&'static str], comment| Spot {
        path: config.join(path),
        steps: steps.to_vec(),
        pass: 0,
        comment,
    };
    // Noctalia lists 22 colors in a row there. The accent is the last one.
    let qt = |name, folder: &str| Program {
        name,
        kind: Kind::Follower {
            spot: Spot {
                pass: 21,
                ..spot(&format!("{folder}/colors/noctalia.conf"), &["active_colors"], "#")
            },
            nudge: Some(config.join(format!("{folder}/{folder}.conf"))),
        },
        note: "through Noctalia, open windows after 3 seconds",
    };

    let mut programs = vec![];
    programs.extend(noctalia(&config));
    programs.extend([
        Program {
            name: "GTK 4",
            kind: Kind::Follower {
                spot: spot("gtk-4.0/noctalia.css", &["@define-color accent_color"], "/*"),
                nudge: None,
            },
            note: "through Noctalia, open windows after reopening them",
        },
        qt("Qt 6", "qt6ct"),
        qt("Qt 5", "qt5ct"),
        Program {
            name: "niri",
            kind: Kind::File {
                spot: spot("niri/config.kdl", &["focus-ring", "active-color"], "//"),
                reload: &[], // niri notices by itself
                add: "",
            },
            note: "",
        },
        Program {
            name: "kitty",
            kind: Kind::File {
                spot: spot("kitty/current-theme.conf", &["cursor"], "#"),
                // This signal is kitty's own way to say "read your settings again".
                reload: &["pkill", "-USR1", "-x", "kitty"],
                add: "",
            },
            note: "the cursor",
        },
        Program {
            name: "anyrun",
            kind: Kind::File {
                spot: spot("anyrun/style.css", &["@define-color accent"], "/*"),
                reload: &[], // it starts fresh every time
                add: "",
            },
            note: "",
        },
        Program {
            name: "OBS",
            kind: Kind::File { spot: spot(OBS_STYLE, &["--primary"], "/*"), reload: &[], add: "" },
            note: "after you restart it",
        },
        Program { name: "GNOME", kind: Kind::Gnome, note: "" },
    ]);
    programs.extend(zen(&config));
    programs.retain(|p| match &p.kind {
        Kind::File { spot, .. } | Kind::Follower { spot, .. } => spot.path.exists(),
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
                    pass: 0,
                    comment: "//",
                },
                reload: &["noctalia", "msg", "config-reload"],
                add: "",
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

/// Zen reads `userChrome.css` from your profile, once, when it starts.
fn zen(config: &Path) -> Option<Program> {
    let folder = config.join("zen");
    let profiles = files::read(&folder.join("profiles.ini")).ok()?;
    // A profile's own section says `Default=1`. The profile in use stands as a name.
    let profile =
        profiles.lines().filter_map(|l| l.strip_prefix("Default=")).find(|p| *p != "1")?;
    let profile = folder.join(profile);
    let path = profile.join("chrome/userChrome.css");
    let switch = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";
    let is_on = ["user.js", "prefs.js"]
        .iter()
        .any(|file| files::read(&profile.join(file)).is_ok_and(|text| text.contains(switch)));
    let kind = if !is_on {
        Kind::Blocked(problem(
            "Zen doesn't read its style file",
            profile.join("user.js").display().to_string(),
            "Zen ignores chrome/userChrome.css until a setting allows it",
            format!("add this line there, restart Zen and run `helios apply`:\n{switch}"),
        ))
    } else if path.exists() {
        let steps = vec!["--zen-primary-color"];
        Kind::File {
            spot: Spot { path, steps, pass: 0, comment: "/*" },
            reload: &[],
            add: ZEN_LINES,
        }
    } else {
        Kind::Blocked(problem(
            "Zen has no file for its look yet",
            path.display().to_string(),
            "helios only changes files that exist, so that undo can put them back",
            "create it, empty, and run `helios apply`",
        ))
    };
    Some(Program { name: "Zen", kind, note: "after you restart it" })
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
                let Some((hash, _)) = line[at..].match_indices('#').nth(self.pass) else { break };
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
            Kind::File { spot, add, .. } if !add.is_empty() => {
                let text = files::read(&spot.path)?;
                match spot.find(&text) {
                    Ok(_) => Ok(spot.color(&text)?.to_string()),
                    Err(_) => Ok(NONE_YET.into()),
                }
            }
            Kind::File { spot, .. } | Kind::Follower { spot, .. } => {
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
    let out =
        Command::new(command[0]).args(&command[1..]).output().map_err(|e| failed(e.to_string()))?;
    if !out.status.success() {
        return Err(failed(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, steps: &[&'static str], comment: &'static str) -> Option<String> {
        let spot = Spot { path: "x".into(), steps: steps.to_vec(), pass: 0, comment };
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
    fn passes_over_the_colors_before_it() {
        let text = "active_colors=#111111, #222222, #f00d2b\ndisabled_colors=#333333\n";
        let mut spot =
            Spot { path: "x".into(), steps: vec!["active_colors"], pass: 2, comment: "#" };
        assert_eq!(&text[spot.find(text).unwrap()], "#f00d2b");
        spot.pass = 3;
        assert!(spot.find(text).is_err());
    }

    #[test]
    fn never_takes_a_color_from_another_line() {
        assert_eq!(found("cursor none\nbackground #111111\n", &["cursor"], "#"), None);
    }
}
