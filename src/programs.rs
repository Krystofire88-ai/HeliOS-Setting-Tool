//! What a program is, and how its value is read and written.
//! Which programs follow a setting stands in that setting's own file, in `settings/`.

use crate::color::Color;
use crate::files;
use crate::problem::{Problem, Result, problem};
use crate::settings::startup;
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
    /// The value stands in a file we may change.
    File {
        place: Place,
        reload: &'static [&'static str],
        /// Written at the end of the file if it has no value yet, with the value
        /// in place of `{value}`. Empty if one must already be there.
        add: &'static str,
    },
    /// Another program writes this file. We only look whether it followed.
    Follower {
        place: Place,
        /// A file to write again unchanged, for apps that only notice when this one is new.
        nudge: Option<PathBuf>,
    },
    /// One of GNOME's own settings, which GTK apps read.
    Gnome {
        key: &'static str,
        part: Part,
        /// GNOME's word for our value.
        translate: fn(&str) -> String,
    },
    /// Something Noctalia is told to do. It writes that into `file`, its own settings.
    Noctalia {
        file: PathBuf,
        now: fn(&Path) -> Result<String>,
        set: fn(&str) -> Result<()>,
        /// `None` if the theme says nothing about it, so it is left alone.
        wanted: Option<Result<String>>,
    },
    /// It reads our settings file itself, so writing that file is all it takes.
    ReadsSettings { file: PathBuf, now: fn(&Path) -> Result<String> },
    /// It is installed, but can't be changed right now.
    Blocked(Problem),
}

/// GNOME keeps the font and its size in one text: 'Adwaita Sans 11'.
pub enum Part {
    All,
    Name,
    Size,
}

pub enum Place {
    Spot(Spot),
    /// The lines in niri's file that start programs.
    Startup(PathBuf),
    /// Several colors in one file. As a value they are `name #aabbcc`, with tabs between them.
    Colors(PathBuf, Vec<ThemeColor>),
    /// A whole file of our own, and what must stand in it. It may not exist yet.
    Ours(PathBuf, String),
}

/// One color of a theme, and where a program keeps it.
pub struct ThemeColor {
    pub name: &'static str,
    pub spot: Spot,
    pub color: Color,
}

/// The two values of `Place::Ours`, whose real content is too long to show.
const OURS: &str = "the colors of your theme";
const NOT_OURS: &str = "other colors";

pub enum Shape {
    /// The first `#abc` or `#aabbcc` after the last step.
    Color,
    /// What stands between quotes, or the rest of the line. A `=` or `:` before it is skipped.
    Text,
    /// Like `Text`, but the program has other words for our values, such as `yes` for `on`.
    Other {
        read: fn(&str) -> String,
        write: fn(&str) -> String,
        /// What the program does while it has no line for it, if that is one of our values.
        unset: Option<&'static str>,
    },
}

/// Where a value stands: go down the lines until every step was found in order.
/// The value comes after the last step, on the same line.
pub struct Spot {
    pub path: PathBuf,
    pub steps: Vec<&'static str>,
    pub shape: Shape,
    /// How many colors to pass over first. Only lists of colors need this.
    pub pass: usize,
    /// Lines starting with this are comments and are skipped.
    pub comment: &'static str,
}

/// What `current` says when a file has no value yet, but may get one.
pub const NONE_YET: &str = "nothing yet";

impl Place {
    pub fn path(&self) -> &Path {
        match self {
            Place::Spot(spot) => &spot.path,
            Place::Startup(path) | Place::Colors(path, _) | Place::Ours(path, _) => path,
        }
    }

    /// The value as it is written, but always in our words.
    pub fn get(&self, text: &str) -> Result<String> {
        match self {
            Place::Spot(spot) => Ok(spot.shape.read(&text[spot.find(text)?])),
            Place::Startup(path) => startup::read(text, path),
            Place::Colors(_, colors) => {
                let all: Result<Vec<_>> = colors
                    .iter()
                    .map(|c| Ok(format!("{} {}", c.name, &text[c.spot.find(text)?])))
                    .collect();
                Ok(all?.join("\t"))
            }
            Place::Ours(_, ours) => Ok(if text == ours { OURS } else { NOT_OURS }.into()),
        }
    }

    /// The value in the one way helios writes it, so that `#F00` and `#ff0000` are equal.
    fn value(&self, text: &str) -> Result<String> {
        match self {
            Place::Spot(spot) => spot.value(text),
            Place::Colors(_, colors) => {
                let all: Result<Vec<_>> = colors
                    .iter()
                    .map(|c| Ok(format!("{} {}", c.name, c.spot.value(text)?)))
                    .collect();
                Ok(all?.join("\t"))
            }
            Place::Startup(path) => (startup::STARTUP.check)(&self.get(text)?, path),
            Place::Ours(..) => self.get(text),
        }
    }

    /// What must stand there for the theme in the settings file. `None` if the setting's value is it.
    fn wanted(&self) -> Option<String> {
        match self {
            Place::Spot(_) | Place::Startup(_) => None,
            Place::Colors(_, colors) => {
                let all: Vec<_> =
                    colors.iter().map(|c| format!("{} {}", c.name, c.color)).collect();
                Some(all.join("\t"))
            }
            Place::Ours(..) => Some(OURS.into()),
        }
    }

    /// What the program does while nothing is written here, if we know it.
    fn unset(&self) -> Option<&'static str> {
        match self {
            Place::Spot(Spot { shape: Shape::Other { unset, .. }, .. }) => *unset,
            _ => None,
        }
    }

    /// The same text with the lines of `add`, which bring the first value.
    /// If its `[section]` is there already, they go into it: TOML allows each one only once.
    pub fn add(&self, text: &str, add: &str, value: &str) -> String {
        let value = match self {
            Place::Spot(spot) => spot.shape.write(value),
            _ => value.into(),
        };
        let add = add.replace("{value}", &value);
        if let Some((section, lines)) = add.trim_start().split_once('\n')
            && section.starts_with('[')
        {
            let mut end = 0;
            for line in text.split_inclusive('\n') {
                end += line.len();
                if line.trim() == section {
                    let gap = if line.ends_with('\n') { "" } else { "\n" };
                    return format!("{}{gap}{lines}{}", &text[..end], &text[end..]);
                }
            }
        }
        format!("{text}{add}")
    }

    /// The same text without the line of this value.
    pub fn remove(&self, text: &str) -> Result<String> {
        let Place::Spot(spot) = self else { return Ok(text.into()) };
        let at = spot.find(text)?;
        let from = text[..at.start].rfind('\n').map_or(0, |i| i + 1);
        let to = text[at.end..].find('\n').map_or(text.len(), |i| at.end + i + 1);
        Ok(format!("{}{}", &text[..from], &text[to..]))
    }

    /// The same text with another value. Everything else stays as it is.
    pub fn put(&self, text: &str, value: &str) -> Result<String> {
        match self {
            Place::Spot(spot) => {
                let at = spot.find(text)?;
                let value = spot.shape.write(value);
                Ok(format!("{}{value}{}", &text[..at.start], &text[at.end..]))
            }
            Place::Startup(_) => Ok(startup::write(text, value)),
            Place::Colors(_, colors) => {
                let mut text = text.to_string();
                for (color, new) in colors.iter().zip(value.split('\t')) {
                    let at = color.spot.find(&text)?;
                    text.replace_range(at, new.rsplit(' ').next().unwrap_or(new));
                }
                Ok(text)
            }
            Place::Ours(_, ours) => Ok(ours.clone()),
        }
    }
}

impl Shape {
    fn read(&self, written: &str) -> String {
        match self {
            Shape::Other { read, .. } => read(written),
            _ => written.into(),
        }
    }

    fn write(&self, value: &str) -> String {
        match self {
            Shape::Other { write, .. } => write(value),
            _ => value.into(),
        }
    }
}

impl Spot {
    pub fn find(&self, text: &str) -> Result<Range<usize>> {
        let mut steps = self.steps.iter().peekable();
        let mut start = 0;
        let mut in_section = false;
        for line in text.split_inclusive('\n') {
            let line_start = start;
            start += line.len();
            if line.trim_start().starts_with(self.comment) {
                continue;
            }
            // `[shell]` ends where the next `[...]` begins.
            if in_section && line.trim_start().starts_with('[') {
                break;
            }
            let mut at = 0;
            while let Some(step) = steps.peek() {
                match find_word(&line[at..], step) {
                    Some(end) => at += end,
                    None => break,
                }
                in_section |= step.starts_with('[');
                steps.next();
            }
            if steps.peek().is_none() {
                if !matches!(self.shape, Shape::Color) {
                    let Some(found) = text_value(&line[at..]) else { break };
                    return Ok(line_start + at + found.start..line_start + at + found.end);
                }
                let Some((hash, _)) = line[at..].match_indices('#').nth(self.pass) else { break };
                let from = at + hash;
                let digits = line[from + 1..].bytes().take_while(u8::is_ascii_alphanumeric).count();
                return Ok(line_start + from..line_start + from + 1 + digits);
            }
        }
        Err(problem(
            "a value isn't where it should be",
            self.path.display().to_string(),
            format!("nothing was found after `{}`", self.steps.join("`, then `")),
            "add that line again, or tell helios the new place in src/settings/",
        ))
    }

    fn value(&self, text: &str) -> Result<String> {
        let found = &text[self.find(text)?];
        if !matches!(self.shape, Shape::Color) {
            return Ok(self.shape.read(found));
        }
        Color::parse(found).map(|c| c.to_string()).ok_or_else(|| {
            problem(
                format!("`{found}` isn't a color"),
                self.path.display().to_string(),
                "a color is # and then 3 or 6 of the characters 0-9 and a-f",
                "correct it there",
            )
        })
    }
}

fn text_value(rest: &str) -> Option<Range<usize>> {
    let from = rest.find(|c: char| !c.is_whitespace() && c != '=' && c != ':')?;
    let value = &rest[from..];
    let (from, length) = match value.strip_prefix('"') {
        Some(quoted) => (from + 1, quoted.find('"')?),
        None => (from, value.trim_end().len()),
    };
    Some(from..from + length)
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
    /// What the program has now, as text.
    pub fn current(&self) -> Result<String> {
        match &self.kind {
            Kind::File { place: Place::Ours(path, _), .. } if !path.exists() => Ok(NOT_OURS.into()),
            Kind::File { place, add, .. } => {
                let text = files::read(place.path())?;
                if !add.is_empty() && place.get(&text).is_err() {
                    return Ok(place.unset().unwrap_or(NONE_YET).into());
                }
                place.value(&text)
            }
            Kind::Follower { place, .. } => place.value(&files::read(place.path())?),
            Kind::Noctalia { wanted: Some(Err(problem)), .. } => Err(problem.clone()),
            Kind::Noctalia { file, now, .. } => now(file),
            Kind::Gnome { key, part, .. } => {
                let all = gnome(key)?;
                Ok(match (part, name_and_size(&all)) {
                    (Part::Name, (name, _)) => name.into(),
                    (Part::Size, (_, size)) => size.into(),
                    (Part::All, _) => all,
                })
            }
            Kind::ReadsSettings { file, now } => now(file),
            Kind::Blocked(problem) => Err(problem.clone()),
        }
    }

    /// What the program should have for this value.
    pub fn wanted(&self, value: &str) -> String {
        match &self.kind {
            Kind::Gnome { translate, .. } => translate(value),
            Kind::File { place, .. } | Kind::Follower { place, .. } => {
                place.wanted().unwrap_or(value.into())
            }
            Kind::Noctalia { wanted: Some(Ok(wanted)), .. } => wanted.clone(),
            _ => value.to_string(),
        }
    }

    /// Whether this is a file only helios writes, so nobody else's choice is lost in it.
    pub fn is_ours(&self) -> bool {
        matches!(self.kind, Kind::File { place: Place::Ours(..), .. })
    }

    /// False if the program isn't on this computer, or the theme leaves it alone.
    pub fn exists(&self) -> bool {
        match &self.kind {
            Kind::File { place: Place::Ours(..), .. } => true,
            Kind::File { place, .. } | Kind::Follower { place, .. } => place.path().exists(),
            Kind::Noctalia { wanted, .. } => wanted.is_some(),
            Kind::Gnome { key, .. } => gnome(key).is_ok(),
            Kind::ReadsSettings { file, .. } => file.exists(),
            Kind::Blocked(_) => true,
        }
    }
}

fn gnome(key: &str) -> Result<String> {
    run(&["gsettings", "get", "org.gnome.desktop.interface", key])
        .map(|v| v.trim_matches('\'').to_string())
}

pub fn set_gnome(key: &str, part: &Part, value: &str) -> Result<()> {
    let now = gnome(key)?;
    let new = match (part, name_and_size(&now)) {
        (Part::All, _) => value.to_string(),
        (Part::Name, (_, size)) => format!("{value} {size}"),
        (Part::Size, (name, _)) => format!("{name} {value}"),
    };
    run(&["gsettings", "set", "org.gnome.desktop.interface", key, new.trim_end()]).map(|_| ())
}

fn name_and_size(font: &str) -> (&str, &str) {
    match font.rsplit_once(' ') {
        Some((name, size)) if size.parse::<f32>().is_ok() => (name, size),
        _ => (font, ""),
    }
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
        let spot =
            Spot { path: "x".into(), steps: steps.to_vec(), shape: Shape::Color, pass: 0, comment };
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
        let mut spot = Spot {
            path: "x".into(),
            steps: vec!["active_colors"],
            shape: Shape::Color,
            pass: 2,
            comment: "#",
        };
        assert_eq!(&text[spot.find(text).unwrap()], "#f00d2b");
        spot.pass = 3;
        assert!(spot.find(text).is_err());
    }

    #[test]
    fn never_takes_a_color_from_another_line() {
        assert_eq!(found("cursor none\nbackground #111111\n", &["cursor"], "#"), None);
    }

    #[test]
    fn finds_texts_with_and_without_quotes_and_stays_in_the_section() {
        let text = |text: &str, steps: &[&'static str]| {
            let steps = steps.to_vec();
            let spot = Spot { path: "x".into(), steps, shape: Shape::Text, pass: 0, comment: "#" };
            spot.find(text).ok().map(|at| text[at].to_string())
        };
        let toml = "[bar]\nfont = \"a b\"\n[shell]\nx = 1\n[more]\nfont = \"c\"\n";
        assert_eq!(text(toml, &["[bar]", "font"]).unwrap(), "a b");
        assert_eq!(text(toml, &["[shell]", "font"]), None);
        assert_eq!(text("a.b.FileChooser=gtk\n", &["a.b.FileChooser"]).unwrap(), "gtk");
        assert_eq!(text("font =\n", &["font"]), None);
    }

    #[test]
    fn takes_a_font_and_its_size_apart() {
        assert_eq!(name_and_size("Adwaita Sans 11"), ("Adwaita Sans", "11"));
        assert_eq!(name_and_size("BionicReadingF3 10.5"), ("BionicReadingF3", "10.5"));
        assert_eq!(name_and_size("Sans"), ("Sans", ""));
    }
}
