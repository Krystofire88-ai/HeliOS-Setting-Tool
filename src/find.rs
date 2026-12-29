//! `helios find`: which settings have to do with a word such as "red" or "mouse".
//! It only looks. So it doesn't open `Helios`, which writes the settings file on the first start.

use crate::color::Color;
use crate::files;
use crate::helios::with_note;
use crate::problem::{Result, problem};
use crate::programs::Kind;
use crate::settings::{ACCENT, ALL, Setting, not_set_up};
use crate::system_file::{self, SystemFile};
use std::path::Path;

/// "the text is too small" is a search for text and small.
const FILLERS: [&str; 16] = [
    "a", "an", "the", "my", "is", "are", "it", "that", "in", "on", "at", "of", "to", "for", "and",
    "too",
];

/// Something a setting can be found by, and the line that is shown if it was.
struct Clue {
    text: String,
    line: String,
}

fn clue(label: &str, text: &str) -> Clue {
    Clue { text: text.into(), line: format!("  {label:<11}  {text}") }
}

pub fn find(home: &Path, words: &[&str]) -> Result<bool> {
    let typed = words.join(" ");
    let words = wanted(&typed);
    if words.is_empty() {
        return Err(problem(
            "there is nothing to look for",
            format!("helios find {typed}").trim_end(),
            "no word came after it. Some shells drop a word that starts with #",
            "write what it is about: helios find mouse",
        ));
    }

    let path = home.join("Settings/system");
    // Without a settings file there is still what the programs have.
    let text = match path.exists() {
        true => files::read(&path).unwrap_or_else(|e| {
            eprintln!("{e}\n");
            String::new()
        }),
        false => String::new(),
    };
    let file = system_file::parse(&text, &path.display().to_string(), home);
    for p in &file.problems {
        eprintln!("{p}\n");
    }

    let mut found = vec![];
    for setting in ALL {
        let value = file.value(setting).map(str::to_string).or_else(|| setting.now(home));
        let value = value.filter(|v| !v.is_empty());
        let clues = clues(setting, value.as_deref(), &file, home);
        let fitting = words.iter().filter(|w| clues.iter().any(|c| fits(w, &c.text))).count();
        found.push((fitting, setting, value, clues));
    }
    // "font size" means font_size, not everything with one of the two words.
    let most = found.iter().map(|(fitting, ..)| *fitting).max().unwrap_or(0);
    if most == 0 {
        return Err(problem(
            format!("no setting has to do with `{typed}`"),
            format!("helios find {typed}"),
            "it fits no setting's name, value, variable or color, and no program that follows one",
            system_file::suggest(&typed, &ALL.map(|s| s.name)),
        ));
    }

    for (_, setting, value, clues) in found.iter().filter(|(fitting, ..)| *fitting == most) {
        let shown = value.as_deref().unwrap_or("unknown").replace('\t', ", ");
        println!("{}: {shown}", setting.name);
        for c in clues.iter().filter(|c| words.iter().any(|w| fits(w, &c.text))) {
            println!("{}", c.line);
        }
        if file.value(setting).is_none() {
            let programs = match value {
                Some(_) => "your programs have this now",
                None => "no program says what it has",
            };
            println!("  not set yet  ~/Settings/system has no usable line for it, {programs}");
        }
    }
    Ok(true)
}

/// Everything this setting can be found by.
fn clues(setting: &Setting, value: Option<&str>, file: &SystemFile, home: &Path) -> Vec<Clue> {
    let mut clues = vec![clue("named", setting.name)];
    clues.extend(value.into_iter().flat_map(|v| v.split('\t')).map(|v| clue("is set to", v)));
    if let Some(name) = file.variable(setting) {
        clues.push(clue("uses", &format!("${name}")));
    }
    if let Some(color) = value.and_then(Color::parse) {
        clues.extend(color.names().iter().map(|name| clue("looks", name)));
    }
    for p in setting.programs(home) {
        let line = match p.kind {
            Kind::Blocked(_) => {
                format!("  not set up   {} (see helios why {})", p.name, setting.name)
            }
            _ => format!("  followed by  {}", with_note(&p)),
        };
        clues.push(Clue { text: p.name.into(), line });
    }
    if setting.name == ACCENT.name {
        clues.extend(not_set_up(home).into_iter().map(|name| Clue {
            // Without "(see README)", which nobody searches for.
            text: name.split(" (").next().unwrap_or(name).into(),
            line: format!("  not set up   {name}"),
        }));
    }
    clues.extend(setting.words.iter().map(|word| clue("about", word)));
    clues
}

/// The words to look for. `#F00` becomes `ff0000`, the way helios writes colors.
fn wanted(typed: &str) -> Vec<String> {
    let mut words: Vec<String> = typed
        .split_whitespace()
        .flat_map(|w| match Color::parse(w) {
            Some(color) => split(&color.to_string()),
            None => split(w),
        })
        .filter(|w| !FILLERS.contains(&w.as_str()))
        .collect();
    words.sort();
    words.dedup();
    words
}

/// `file_picker` and `File-Picker` are both the words file and picker.
fn split(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect()
}

/// Whether `text` has this word. The beginning is enough from four letters on: `curs` finds
/// `cursor`, but `red` doesn't find `reduce`. `colors` finds `color`, and `qt6` finds `Qt 6`.
fn fits(word: &str, text: &str) -> bool {
    let one = |w: &str| w.strip_suffix('s').unwrap_or(w).to_string();
    let parts = split(text);
    let together = parts.concat();
    parts
        .iter()
        .chain([&together])
        .any(|part| one(part) == one(word) || (word.chars().count() >= 4 && part.starts_with(word)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_whole_words_beginnings_and_plurals() {
        for (word, text) in [
            ("zen", "zen-browser"),
            ("curs", "cursor"),
            ("colors", "color"),
            ("obs", "OBS"),
            ("qt", "Qt 6"),
            ("qt6", "Qt 6"),
            ("filepicker", "file_picker"),
            ("noctalia", "Noctalia's bar"),
        ] {
            assert!(fits(word, text), "{word} in {text}");
        }
        for (word, text) in [("red", "reduce"), ("a", "accent"), ("size", "resize")] {
            assert!(!fits(word, text), "{word} in {text}");
        }
    }

    #[test]
    fn reads_what_was_typed() {
        assert_eq!(wanted("The text is too small"), ["small", "text"]);
        assert_eq!(wanted("File-Picker"), ["file", "picker"]);
        assert_eq!(wanted("#F80"), ["ff8800"]);
        assert!(wanted(" # the ").is_empty());
    }

    #[test]
    fn everyday_words_can_be_typed_the_way_they_are_written() {
        for setting in ALL {
            assert!(!setting.words.is_empty(), "{}", setting.name);
            for word in setting.words {
                assert_eq!(wanted(word), [*word], "{}", setting.name);
            }
        }
    }
}
