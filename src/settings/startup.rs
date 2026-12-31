//! The programs that start when you log in, in order. niri starts them.
//!
//! Inside helios the list is one text with a tab between the entries. An entry is a command, or
//! `workspace 1 { kitty, steam }`. All entries of the second kind share one line in niri's file,
//! which starts `helios startup` with them, see `workspaces.rs`.

use super::Setting;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Place, Program, run};
use std::path::Path;

pub const STARTUP: Setting = Setting {
    name: "startup",
    section: "STARTUP",
    example: "kitty",
    words: &["autostart", "automatically", "boot", "login", "launch", "app", "program"],
    check,
    programs,
};

/// An app that belongs on a workspace.
pub struct App {
    pub workspace: usize,
    pub command: String,
}

impl App {
    /// `steam` for `A=1 /usr/bin/steam -silent`.
    pub fn program(&self) -> &str {
        let mut words = self.command.split_whitespace().skip_while(|word| word.contains('='));
        let first = words.next().unwrap_or_default();
        first.rsplit('/').next().unwrap_or(first)
    }
}

/// The apps in entries like `workspace 1 { kitty, steam }`.
/// shortcut: a command can't contain a comma. Until one needs it, a script does the job.
pub fn apps(entries: &[&str]) -> Result<Vec<App>> {
    let mut all = vec![];
    for entry in entries {
        let parts = || {
            let (number, list) = entry.strip_prefix("workspace ")?.split_once('{')?;
            let workspace: usize = number.trim().parse().ok().filter(|n| *n > 0)?;
            let list = list.strip_suffix('}')?.split(',').map(str::trim);
            let apps = list.filter(|command| !command.is_empty());
            let apps: Vec<App> =
                apps.map(|command| App { workspace, command: command.into() }).collect();
            (!apps.is_empty()).then_some(apps)
        };
        all.extend(parts().ok_or_else(|| {
            problem(
                format!("`{entry}` can't be read"),
                "helios startup",
                "a workspace needs its number, counted from 1, and its apps between { and }",
                "write it on one line: workspace 1 { kitty, zen-browser }",
            )
        })?);
    }
    Ok(all)
}

fn has_workspace(entry: &str) -> bool {
    entry.starts_with("workspace ")
}

/// Commands first, because in niri's file all workspaces share one line.
fn check(value: &str, _: &Path) -> Result<String> {
    let (with, mut all): (Vec<&str>, Vec<&str>) = value.split('\t').partition(|e| has_workspace(e));
    let mut tidy: Vec<String> = vec![];
    for entry in with {
        let apps = apps(&[entry])?;
        let commands: Vec<&str> = apps.iter().map(|a| a.command.as_str()).collect();
        tidy.push(format!("workspace {} {{ {} }}", apps[0].workspace, commands.join(", ")));
    }
    all.extend(tidy.iter().map(String::as_str));
    Ok(all.join("\t"))
}

/// The programs in the list that aren't on this computer.
pub fn not_installed(list: &str) -> Vec<String> {
    let commands = list.split('\t').flat_map(|entry| match apps(&[entry]) {
        Ok(apps) => apps.into_iter().map(|a| a.command).collect(),
        Err(_) => vec![entry.to_string()],
    });
    let mut missing = vec![];
    for command in commands {
        let program = command.split_whitespace().next().unwrap_or_default();
        // Only the shell knows what `$HOME/x` or `A=1 x` starts.
        if program.is_empty() || program.contains(needs_shell) || program.contains('=') {
            continue;
        }
        // The shell also knows its own words, such as `cd` and `exec`.
        if run(&["/bin/sh", "-c", "command -v -- \"$1\"", "sh", program]).is_err() {
            missing.push(program.to_string());
        }
    }
    missing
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
        Some([helios, startup, entries @ ..])
            if !shell && helios == "helios" && startup == "startup" =>
        {
            Ok(entries.join("\t"))
        }
        // niri would run this as a command. The space keeps it from looking like a real workspace.
        Some([one]) if shell && has_workspace(one) => Ok(format!(" {one}")),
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
    let (with, mut lines): (Vec<&str>, Vec<&str>) =
        list.split('\t').filter(|e| !e.is_empty()).partition(|e| has_workspace(e));
    let with = with.join("\t");
    if !with.is_empty() {
        lines.push(&with);
    }
    let mut new = lines.into_iter().map(|wanted| {
        let same = old.iter().find(|line| command(line) == Some(Ok(wanted.into())));
        let mut line = same.map(|l| l.to_string()).unwrap_or_else(|| {
            let escaped = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
            if has_workspace(wanted) {
                let entries = escaped(wanted).replace('\t', "\" \"");
                format!("spawn-at-startup \"helios\" \"startup\" \"{entries}\"")
            } else if wanted.split(' ').any(|w| w.is_empty() || w.contains(needs_shell)) {
                format!("spawn-sh-at-startup \"{}\"", escaped(wanted))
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
    fn a_workspace_that_niri_would_run_as_a_command_is_replaced() {
        // The helios from before 2026-12-31 wrote this.
        let old = "spawn-sh-at-startup \"workspace 1 { kitty }\"\n";
        assert_ne!(read(old, Path::new("x")).unwrap(), "workspace 1 { kitty }");
        let new = write(old, "workspace 1 { kitty }");
        assert_eq!(new, "spawn-at-startup \"helios\" \"startup\" \"workspace 1 { kitty }\"\n");
    }

    #[test]
    fn what_was_written_reads_back_the_same() {
        for list in [
            "bar",
            "new\tbar",
            "helios watch\tbar\tgame -x \"a b\" && y\tone more\tsteam -silent steam://run/1",
            "echo $HOME \\ 'x'\tbar",
            "bar\tworkspace 1 { kitty, game -x \"a b\" \\ }\tworkspace 2 { amp }",
        ] {
            let text = write(NIRI, list);
            assert_eq!(read(&text, Path::new("x")).unwrap(), list, "{text}");
            assert!(text.starts_with("a\n") && text.contains("// mine\n") && text.ends_with("z\n"));
            assert_eq!(read(&write("a", list), Path::new("x")).unwrap(), list);
        }
    }
}
