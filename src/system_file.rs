//! Reads the settings file: `[SECTION]`, `key: value`, `$name` and `//` comments.
//! In a list such as [STARTUP] every line is one entry.
//! A line with a mistake is reported and skipped; all others still count.

use crate::problem::{Problem, problem};
use crate::settings::{ALL, Setting};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

pub struct Found {
    pub setting: &'static Setting,
    pub value: String,
    /// Where the value stands in the text, so only that is replaced.
    at: Range<usize>,
    /// `red` if the line says `$red`.
    variable: Option<String>,
    /// The file and line, for errors.
    place: String,
}

#[derive(Default)]
pub struct SystemFile {
    pub found: Vec<Found>,
    pub problems: Vec<Problem>,
}

impl SystemFile {
    pub fn value(&self, setting: &Setting) -> Option<&str> {
        self.found.iter().find(|f| f.setting.name == setting.name).map(|f| f.value.as_str())
    }

    /// The name of the variable this setting gets its value from.
    pub fn variable(&self, setting: &Setting) -> Option<&str> {
        self.found.iter().find(|f| f.setting.name == setting.name)?.variable.as_deref()
    }
}

/// The very first settings file, from what the programs have now.
pub fn first_file(values: &[(&'static Setting, String)]) -> String {
    let start =
        "// HeliOS settings. Change a value and save, or use: helios set accent '#F00D2B'\n";
    values.iter().fold(start.to_string(), |text, (setting, value)| with(&text, setting, value))
}

pub fn parse(text: &str, place: &str, home: &Path) -> SystemFile {
    let mut out = scan(text, place);
    let mut problems = vec![];
    out.found.retain_mut(|f| match (f.setting.check)(&f.value, home) {
        Ok(value) => {
            f.value = value;
            true
        }
        Err(e) => {
            problems.push(Problem { place: f.place.clone(), ..e });
            false
        }
    });
    out.problems.extend(problems);
    out
}

/// Finds the lines, without judging their values.
fn scan(text: &str, place: &str) -> SystemFile {
    let mut out = SystemFile::default();
    let mut section = String::new();
    let mut variables: HashMap<&str, &str> = HashMap::new();
    let mut start = 0;

    for (number, line) in text.split_inclusive('\n').enumerate() {
        let line_start = start;
        start += line.len();
        let here = format!("{place}, line {}", number + 1);
        let code = without_comment(line).trim();
        if code.is_empty() {
            continue;
        }

        if let Some(name) = code.strip_prefix('[') {
            section = name.trim_end_matches(']').trim().to_string();
            let mut sections = vec!["VARIABLES"];
            sections.extend(ALL.iter().map(|s| s.section));
            sections.dedup();
            if !code.ends_with(']') {
                out.problems.push(problem(
                    format!("`{code}` isn't closed"),
                    here,
                    "a section name stands between [ and ]",
                    format!("write [{section}]"),
                ));
            } else if !sections.contains(&section.as_str()) {
                let fix = suggest(&section, &sections);
                out.problems.push(problem(
                    format!("there is no section [{section}]"),
                    here,
                    "only known sections are used, so that a typo doesn't go unnoticed",
                    fix,
                ));
            }
            continue;
        }

        if let Some(list) = ALL.iter().find(|s| s.is_list() && s.section == section) {
            let from = line_start + line.find(code).unwrap();
            let entry = code.replace('\t', " "); // a tab separates the entries
            let good = |value: &str| (list.check)(value, Path::new("")).is_ok();
            match out.found.iter_mut().find(|f| f.setting.name == list.name) {
                Some(found) => {
                    if good(&found.value) && !good(&entry) {
                        found.place = here; // the first mistake, not the first line
                    }
                    found.value = format!("{}\t{entry}", found.value);
                    found.at.end = from + code.len();
                }
                None => out.found.push(Found {
                    setting: list,
                    value: entry,
                    at: from..from + code.len(),
                    variable: None,
                    place: here,
                }),
            }
            continue;
        }

        let Some((key, value)) = code.split_once(':') else {
            out.problems.push(problem(
                format!("`{code}` isn't a setting"),
                here,
                "a setting is a name, a colon and a value",
                "write it like this: accent: #F00D2B",
            ));
            continue;
        };
        let (key, written) = (key.trim(), value.trim());

        if section == "VARIABLES" {
            variables.insert(key, written);
            continue;
        }
        let Some(setting) = ALL.iter().find(|s| s.section == section && s.name == key) else {
            // In an unknown section the section itself was already reported.
            let keys: Vec<&str> =
                ALL.iter().filter(|s| s.section == section).map(|s| s.name).collect();
            if !keys.is_empty() || section.is_empty() {
                let (why, fix) = if section.is_empty() {
                    ("it stands before the first section".into(), "put it below [LOOK]".into())
                } else {
                    (format!("[{section}] has no setting with this name"), suggest(key, &keys))
                };
                out.problems.push(problem(format!("`{key}` isn't known"), here, why, fix));
            }
            continue;
        };

        let value = match written.strip_prefix('$') {
            None => written,
            Some(name) => match variables.get(name) {
                Some(value) => value,
                None => {
                    let names: Vec<&str> = variables.keys().copied().collect();
                    out.problems.push(problem(
                        format!("`${name}` isn't known"),
                        here,
                        "no line above it in [VARIABLES] gives it a value",
                        suggest(name, &names),
                    ));
                    continue;
                }
            },
        };
        let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value);
        let from = line_start + line.find(':').unwrap() + 1;
        let from = from + text[from..].find(written).unwrap();
        out.found.retain(|f| f.setting.name != setting.name); // the last line counts
        out.found.push(Found {
            setting,
            value: value.into(),
            at: from..from + written.len(),
            variable: written.strip_prefix('$').map(str::to_string),
            place: here,
        });
    }
    out
}

/// The same text with another value for one setting. Everything else stays as it is.
pub fn with(text: &str, setting: &'static Setting, value: &str) -> String {
    let written = match setting {
        s if s.is_list() => value.replace('\t', "\n"),
        _ if value.contains(' ') => format!("\"{value}\""),
        _ => value.to_string(),
    };
    let lines = scan(text, "");
    if let Some(found) = lines.found.iter().find(|f| f.setting.name == setting.name) {
        return format!("{}{written}{}", &text[..found.at.start], &text[found.at.end..]);
    }
    // No line for it yet: add one at the end of its section, or a section at the end.
    let header = format!("[{}]", setting.section);
    let line = match setting.is_list() {
        true => written,
        false => format!("{}: {written}", setting.name),
    };
    let mut end = None;
    let mut inside = false;
    let mut start = 0;
    for old in text.split_inclusive('\n') {
        start += old.len();
        let code = without_comment(old).trim();
        if code.starts_with('[') {
            inside = code == header;
        }
        if inside && !old.trim().is_empty() {
            end = Some(start);
        }
    }
    let break_after = |text: &str| if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
    match end {
        Some(end) => {
            let (above, below) = text.split_at(end);
            format!("{above}{}{line}\n{below}", break_after(above))
        }
        None => format!("{text}{}\n{header}\n{line}\n", break_after(text)),
    }
}

/// `//` starts a comment at the start of a line or after a space, so `https://` stays whole.
pub fn without_comment(line: &str) -> &str {
    let mut before = ' ';
    for (i, c) in line.char_indices() {
        if line[i..].starts_with("//") && before.is_whitespace() {
            return &line[..i];
        }
        before = c;
    }
    line
}

/// "did you mean ...?" if something is close, otherwise the full list.
pub fn suggest(word: &str, known: &[&str]) -> String {
    let near = known
        .iter()
        .map(|k| (distance(&word.to_lowercase(), &k.to_lowercase()), k))
        .min()
        .filter(|(d, k)| *d <= k.len().div_ceil(3));
    match near {
        Some((_, k)) => format!("did you mean `{k}`?"),
        None if known.is_empty() => "remove it, or define it first".into(),
        None => format!("these exist: {}", known.join(", ")),
    }
}

/// How many letters have to be added, removed or changed to turn `a` into `b`.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ACCENT;

    fn parsed(text: &str) -> SystemFile {
        parse(text, "system", Path::new("/nowhere"))
    }

    fn accent(text: &str) -> Option<String> {
        parsed(text).value(&ACCENT).map(str::to_string)
    }

    fn setting(name: &str) -> &'static Setting {
        Setting::find(name).unwrap()
    }

    #[test]
    fn reads_values_variables_and_comments() {
        assert_eq!(accent("[LOOK]\naccent: #F00D2B").unwrap(), "#f00d2b");
        assert_eq!(accent("[LOOK]\n  accent:#f80 // orange\n").unwrap(), "#ff8800");
        assert_eq!(accent("[VARIABLES]\nred: #F00D2B\n[LOOK]\naccent: $red\n").unwrap(), "#f00d2b");
        assert_eq!(accent("// accent: #111111\n[LOOK]\n"), None);
        let file = parsed("[VARIABLES]\nred: #F00D2B\n[LOOK]\naccent: $red\nfont_size: 10\n");
        assert_eq!(file.variable(&ACCENT), Some("red"));
        assert_eq!(file.variable(setting("font_size")), None);
        let size = parsed("[LOOK]\nfont_size: \"10\"\n");
        assert_eq!(size.value(setting("font_size")).unwrap(), "10");
    }

    #[test]
    fn a_list_has_one_entry_on_each_line() {
        let text = "[STARTUP]\nkitty // terminal\n\n// no\nsteam -silent steam://run/1\n[LOOK]\naccent: #111111\n";
        let startup = setting("startup");
        assert_eq!(parsed(text).value(startup).unwrap(), "kitty\tsteam -silent steam://run/1");
        assert!(accent(text).is_some());
        // An empty section doesn't mean "start nothing". It is easy to write one by accident.
        assert_eq!(parsed("[STARTUP]\n").value(startup), None);
        assert_eq!(with("[STARTUP]\na\nb\n[LOOK]\n", startup, "c\ta"), "[STARTUP]\nc\na\n[LOOK]\n");
    }

    #[test]
    fn one_bad_line_does_not_stop_the_others() {
        let s = parsed("[LOOK]\naccnet: #111111\nwhat\naccent: #F00D2B\n");
        assert!(s.value(&ACCENT).is_some());
        assert_eq!(s.problems.len(), 2);
        assert_eq!(s.problems[0].place, "system, line 2");
        assert_eq!(s.problems[0].fix, "did you mean `accent`?");
    }

    #[test]
    fn explains_every_kind_of_mistake() {
        for (text, what) in [
            ("[LOOK\n", "isn't closed"),
            ("[LOKO]\naccent: #111111\n", "no section [LOKO]"),
            ("accent: #111111\n", "isn't known"),
            ("[LOOK]\naccent: red\n", "isn't a color"),
            ("[LOOK]\naccent: #AA010\n", "isn't a color"),
            ("[LOOK]\naccent:\n", "isn't a color"),
            ("[LOOK]\naccent: $rde\n", "isn't known"),
            ("[LOOK]\nfont_size: big\n", "isn't a font size"),
            ("[LOOK]\ncursor: no-such-theme\n", "no cursor theme"),
            ("[DEFAULTS]\nfile_picker: no-such-picker\n", "no file picker"),
        ] {
            let s = parsed(text);
            assert_eq!(s.problems.len(), 1, "{text}");
            assert!(s.problems[0].what.contains(what), "{text}: {}", s.problems[0].what);
            assert!(s.problems[0].place.starts_with("system, line"), "{text}");
        }
    }

    #[test]
    fn replaces_only_the_value() {
        let new = |text| with(text, &ACCENT, "#010203");
        assert_eq!(
            new("// mine\n[LOOK]\n accent :  #F00D2B  // red\nx\n"),
            "// mine\n[LOOK]\n accent :  #010203  // red\nx\n"
        );
        assert_eq!(new("[LOOK]\naccent: red\n"), "[LOOK]\naccent: #010203\n");
        assert_eq!(new("[LOOK]"), "[LOOK]\naccent: #010203\n");
        assert_eq!(new(""), "\n[LOOK]\naccent: #010203\n");
        let font = with("[LOOK]\naccent: #111111\n\n[STARTUP]\na\n", setting("font"), "A B");
        assert_eq!(font, "[LOOK]\naccent: #111111\nfont: \"A B\"\n\n[STARTUP]\na\n");
    }
}
