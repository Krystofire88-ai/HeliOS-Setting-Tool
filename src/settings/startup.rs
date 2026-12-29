//! The programs that start when you log in, in order. niri starts them.
//!
//! Inside helios the list is one text with a tab between the commands.

use super::Setting;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Place, Program};
use std::path::Path;

pub const STARTUP: Setting = Setting {
    name: "startup",
    section: "STARTUP",
    example: "kitty",
    words: &["autostart", "automatically", "boot", "login", "launch", "app", "program"],
    check,
    programs,
};

fn check(value: &str, _: &Path) -> Result<String> {
    Ok(value.into())
}

fn programs(home: &Path) -> Vec<Program> {
    vec![Program {
        name: "niri",
        kind: Kind::File {
            place: Place::Startup(home.join(".config/niri/config.kdl")),
            reload: &[],
            add: "",
        },
        note: "from your next login",
    }]
}

/// The command in a line of niri's file. `None` if the line doesn't start a program.
fn command(line: &str) -> Option<std::result::Result<String, ()>> {
    let line = line.trim();
    let (shell, rest) = match line.strip_prefix("spawn-sh-at-startup") {
        Some(rest) => (true, rest),
        None => (false, line.strip_prefix("spawn-at-startup")?),
    };
    let words = quoted(rest);
    Some(match words.as_deref() {
        Some([one]) if shell => Ok(one.clone()),
        Some(words) if !shell && !words.is_empty() => {
            let simple = |w: &String| !w.is_empty() && !w.contains(needs_shell);
            if words.iter().all(simple) { Ok(words.join(" ")) } else { Err(()) }
        }
        _ => Err(()),
    })
}

/// Characters that mean something to a shell, so the command has to go through one.
fn needs_shell(c: char) -> bool {
    c.is_whitespace() || "\"'\\$&|;<>()*?~`#{}[]!".contains(c)
}

/// The texts of a line that consists only of texts in quotes.
fn quoted(rest: &str) -> Option<Vec<String>> {
    let mut words = vec![];
    let mut chars = rest.trim().chars();
    loop {
        match chars.find(|c| !c.is_whitespace()) {
            None => return Some(words),
            Some('"') => {}
            Some(_) => return None,
        }
        let mut word = String::new();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => match chars.next()? {
                    c @ ('"' | '\\') => word.push(c),
                    _ => return None,
                },
                c => word.push(c),
            }
        }
        words.push(word);
    }
}

pub fn read(text: &str, path: &Path) -> Result<String> {
    let mut all = vec![];
    for (number, line) in text.lines().enumerate() {
        match command(line) {
            None => {}
            Some(Ok(command)) => all.push(command),
            Some(Err(())) => {
                return Err(problem(
                    "helios can't read one of the startup lines",
                    format!("{}, line {}", path.display(), number + 1),
                    "it only knows words in plain quotes, and nothing after them",
                    "write it as one text: spawn-sh-at-startup \"the whole command\"",
                ));
            }
        }
    }
    Ok(all.join("\t"))
}

/// Puts the list where the old one was. A command that stays keeps its line.
pub fn write(text: &str, list: &str) -> String {
    let is_old = |line: &&str| matches!(command(line), Some(Ok(_)));
    let old: Vec<&str> = text.split_inclusive('\n').filter(is_old).collect();
    let mut new = list.split('\t').filter(|c| !c.is_empty()).map(|wanted| {
        let same = old.iter().find(|line| command(line) == Some(Ok(wanted.into())));
        let mut line = same.map(|l| l.to_string()).unwrap_or_else(|| {
            if wanted.split(' ').any(|w| w.is_empty() || w.contains(needs_shell)) {
                let text = wanted.replace('\\', "\\\\").replace('"', "\\\"");
                format!("spawn-sh-at-startup \"{text}\"")
            } else {
                format!("spawn-at-startup \"{}\"", wanted.replace(' ', "\" \""))
            }
        });
        if !line.ends_with('\n') {
            line.push('\n');
        }
        line
    });

    let mut out = String::new();
    let mut left = old.len();
    for line in text.split_inclusive('\n') {
        if !is_old(&line) {
            out.push_str(line);
            continue;
        }
        out.extend(new.next());
        left -= 1;
        if left == 0 {
            out.extend(new.by_ref());
        }
    }
    if old.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.extend(new);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIRI: &str = "a\nspawn-at-startup \"bar\"\n// mine\nspawn-at-startup \"helios\" \"watch\"\n  \
                        spawn-sh-at-startup \"game -x \\\"a b\\\" && y\"\nz\n";

    #[test]
    fn reads_both_kinds_of_lines() {
        let list = read(NIRI, Path::new("x")).unwrap();
        assert_eq!(list, "bar\thelios watch\tgame -x \"a b\" && y");
        assert_eq!(write(NIRI, &list), NIRI);
        assert!(read("spawn-at-startup r#\"x\"#\n", Path::new("x")).is_err());
        assert!(read("spawn-at-startup \"a\" // why\n", Path::new("x")).is_err());
        assert_eq!(read("// spawn-at-startup \"a\"\n", Path::new("x")).unwrap(), "");
    }

    #[test]
    fn what_was_written_reads_back_the_same() {
        for list in [
            "bar",
            "new\tbar",
            "helios watch\tbar\tgame -x \"a b\" && y\tone more\tsteam -silent steam://run/1",
            "echo $HOME \\ 'x'\tbar",
        ] {
            let text = write(NIRI, list);
            assert_eq!(read(&text, Path::new("x")).unwrap(), list, "{text}");
            assert!(text.starts_with("a\n") && text.contains("// mine\n") && text.ends_with("z\n"));
            assert_eq!(read(&write("a", list), Path::new("x")).unwrap(), list);
        }
    }
}
