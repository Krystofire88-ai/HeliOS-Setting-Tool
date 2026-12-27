//! What the commands do: set, apply, undo, why, history, check.

use crate::color::Color;
use crate::files;
use crate::history::{self, Change};
use crate::problem::{Result, problem};
use crate::programs::{self, Kind, Program};
use crate::settings;
use std::fs::{self, File};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Helios {
    home: PathBuf,
    /// The file you edit: ~/Settings/system
    pub file: PathBuf,
    /// Our own notes: ~/.local/state/helios
    state: PathBuf,
    /// Change programs that don't have the expected color, without asking.
    pub yes: bool,
}

/// What happened to one program.
enum Outcome {
    Changed,
    Already,
    Skipped(String),
}

impl Helios {
    /// Opens the settings. On the very first start it writes them from what Noctalia has now.
    pub fn open(home: &Path, yes: bool) -> Result<Helios> {
        let h = Helios {
            home: home.into(),
            file: home.join("Settings/system"),
            state: home.join(".local/state/helios"),
            yes,
        };
        fs::create_dir_all(&h.state).map_err(|e| {
            problem(
                "helios can't keep its history",
                h.state.display().to_string(),
                e.to_string(),
                "check that this folder belongs to you",
            )
        })?;
        if !h.file.exists() {
            let _lock = h.lock()?;
            let accent = h.accent_now()?;
            files::write(&h.file, &settings::first_file(accent))?;
            h.remember(accent)?;
            println!("Wrote {} with the accent you have now, {accent}.\n", h.file.display());
        }
        Ok(h)
    }

    /// The first program that has a real color. GNOME only has a name.
    fn accent_now(&self) -> Result<Color> {
        programs::all(&self.home)
            .iter()
            .filter_map(|p| p.current().ok().and_then(|c| Color::parse(&c)))
            .next()
            .ok_or_else(|| {
                problem(
                    "helios doesn't know your accent yet",
                    self.file.display().to_string(),
                    "no program it knows has a color to start from",
                    "write that file yourself:  [LOOK]  and below it  accent: #F00D2B",
                )
            })
    }

    /// Only one helios changes things at a time. Released when the value is dropped.
    fn lock(&self) -> Result<File> {
        let path = self.state.join("lock");
        File::create(&path).and_then(|f| f.lock().map(|_| f)).map_err(|e| {
            problem(
                "helios can't lock its history",
                path.display().to_string(),
                e.to_string(),
                "check that this folder belongs to you",
            )
        })
    }

    /// The accent helios set last, and the settings file as it was then.
    fn remember(&self, accent: Color) -> Result<()> {
        files::write(&self.state.join("settings.last"), &files::read(&self.file)?)?;
        files::write(&self.state.join("applied"), &accent.to_string())
    }

    fn applied(&self) -> Result<Color> {
        let path = self.state.join("applied");
        match path.exists() {
            true => Color::parse(files::read(&path)?.trim()).ok_or_else(|| {
                problem(
                    "helios forgot which accent it set last",
                    path.display().to_string(),
                    "the file holds no color",
                    "write your current accent into it, such as #f00d2b",
                )
            }),
            // The settings file came from somewhere else, for example another computer.
            false => self.accent_now(),
        }
    }

    /// The accent in the settings file. Mistakes in other lines are printed and skipped.
    pub fn accent(&self) -> Result<Color> {
        let place = self.file.display().to_string();
        let found = settings::parse(&files::read(&self.file)?, &place);
        for p in &found.problems {
            eprintln!("{p}\n");
        }
        found.accent.ok_or_else(|| {
            problem(
                "the settings have no usable accent",
                place,
                "[LOOK] needs a line with it. The old accent stays",
                "helios set accent #F00D2B",
            )
        })
    }

    pub fn set(&self, new: Color) -> Result<bool> {
        let _lock = self.lock()?;
        let before = files::read(&self.file)?;
        self.change(new, "helios set", &before, &settings::with_accent(&before, new))
    }

    /// Brings all programs in line with the settings file, after you edited it.
    pub fn apply(&self) -> Result<bool> {
        let _lock = self.lock()?;
        let new = self.accent()?;
        let now = files::read(&self.file)?;
        let last = fs::read_to_string(self.state.join("settings.last"));
        self.change(new, "the settings file", &last.unwrap_or(now.clone()), &now)
    }

    /// Whether the settings file asks for something that isn't applied yet.
    pub fn is_behind(&self) -> Result<bool> {
        let _lock = self.lock()?;
        Ok(self.accent()? != self.applied()?)
    }

    /// Gives back whether every program followed.
    fn change(&self, new: Color, by: &str, before: &str, after: &str) -> Result<bool> {
        let old = self.applied()?;
        let programs = programs::all(&self.home);
        println!("accent: {old} -> {new}");
        let change = Change::start(&self.state, by, old, new)?;

        change.keep("settings", "before", before)?;
        change.keep("settings", "after", after)?;
        if files::read(&self.file)? != after {
            files::write(&self.file, after)?;
        }

        let mut complete = true;
        for p in programs.iter().filter(|p| !matches!(p.kind, Kind::Follower { .. })) {
            complete &= report(p, self.change_one(p, &change));
        }
        for p in programs.iter().filter(|p| matches!(p.kind, Kind::Follower { .. })) {
            complete &= report(p, wait_for(p, &new.to_string()));
        }
        if let Some(names) = programs::not_set_up(&self.home) {
            println!("  not set up   {names}");
        }
        self.remember(new)?;
        Ok(complete)
    }

    fn change_one(&self, p: &Program, change: &Change) -> Result<Outcome> {
        let current = p.current()?;
        let wanted = p.wanted(change.new);
        if current == wanted {
            return Ok(Outcome::Already);
        }
        let expected = p.wanted(change.old);
        let chosen = current != expected && current != programs::NONE_YET;
        if chosen && !self.yes && !ask(p.name, &current, &expected, &wanted) {
            return Ok(Outcome::Skipped(format!("has {current}, helios expected {expected}")));
        }
        match &p.kind {
            Kind::File { spot, reload, add } => {
                let before = files::read(&spot.path)?;
                let after = if current == programs::NONE_YET {
                    before.clone() + &add.replace("{accent}", &wanted)
                } else {
                    let at = spot.find(&before)?;
                    format!("{}{wanted}{}", &before[..at.start], &before[at.end..])
                };
                change.keep(p.name, "before", &before)?;
                change.keep(p.name, "after", &after)?;
                files::write(&spot.path, &after)?;
                tell(reload)?;
            }
            Kind::Gnome => {
                change.keep(p.name, "before", &current)?;
                change.keep(p.name, "after", &wanted)?;
                programs::set_gnome_accent(&wanted)?;
            }
            Kind::Follower { .. } | Kind::Blocked(_) => {}
        }
        Ok(Outcome::Changed)
    }

    pub fn undo(&self) -> Result<bool> {
        let _lock = self.lock()?;
        let changes = history::all(&self.state)?;
        let Some(change) = changes.iter().rev().find(|c| !c.is_undone()) else {
            println!("There is nothing to undo.");
            return Ok(true);
        };
        println!("undo: {} -> {}   (from {})", change.new, change.old, change.time);

        // The settings file is put back the same way as the programs' files.
        if let (Some(before), Some(after)) =
            (change.kept("settings", "before"), change.kept("settings", "after"))
        {
            let now = files::read(&self.file)?;
            let back = if now == after { before } else { settings::with_accent(&now, change.old) };
            files::write(&self.file, &back)?;
        }

        let mut complete = true;
        let programs = programs::all(&self.home);
        for p in &programs {
            let kept = change.kept(p.name, "before").zip(change.kept(p.name, "after"));
            if let Some((before, after)) = kept {
                complete &= report(p, undo_one(p, &before, &after));
            }
        }
        for p in programs.iter().filter(|p| matches!(p.kind, Kind::Follower { .. })) {
            complete &= report(p, wait_for(p, &change.old.to_string()));
        }
        change.mark_undone()?;
        self.remember(change.old)?;
        Ok(complete)
    }

    pub fn why(&self) -> Result<bool> {
        let accent = self.accent()?;
        println!("accent: {accent}");
        println!("  written in  {}", self.file.display());
        match history::all(&self.state)?.iter().rev().find(|c| !c.is_undone()) {
            Some(c) => println!("  set by      {}, {}, before it was {}", c.by, c.time, c.old),
            None => println!("  set by      nobody yet, helios found it when it first started"),
        }
        self.check()
    }

    /// Reads every program's own files and says who follows.
    pub fn check(&self) -> Result<bool> {
        let accent = self.accent()?;
        let mut complete = true;
        for p in programs::all(&self.home) {
            let wanted = p.wanted(accent);
            match p.current() {
                Ok(now) if now == wanted => println!("  follows      {}", with_note(&p)),
                Ok(now) => {
                    println!("  has its own  {}: {now} instead of {wanted}", p.name);
                    complete = false;
                }
                Err(e) => {
                    println!("  unclear      {}\n{e}", p.name);
                    complete = false;
                }
            }
        }
        if let Some(names) = programs::not_set_up(&self.home) {
            println!("  not set up   {names}");
        }
        if !complete {
            println!("\nBring them in line with:  helios apply");
        }
        Ok(complete)
    }

    pub fn history(&self) -> Result<bool> {
        let changes = history::all(&self.state)?;
        if changes.is_empty() {
            println!("Nothing was changed yet.");
        }
        for c in changes {
            let undone = if c.is_undone() { "   (undone)" } else { "" };
            println!("{}   accent  {} -> {}   by {}{undone}", c.time, c.old, c.new, c.by);
        }
        Ok(true)
    }
}

/// Puts back the exact old file. If it was edited since, only our color goes back,
/// so the newer edits aren't lost.
fn undo_one(p: &Program, before: &str, after: &str) -> Result<Outcome> {
    match &p.kind {
        Kind::File { spot, reload, .. } => {
            let now = files::read(&spot.path)?;
            let back = if now == after {
                before.to_string()
            } else {
                let at = spot.find(&now)?;
                if now[at.clone()] != after[spot.find(after)?] {
                    let has = &now[at];
                    return Ok(Outcome::Skipped(format!("was changed to {has} since, that stays")));
                }
                match after.strip_prefix(before) {
                    // We only added lines at the end, so only those go.
                    Some(added) => now.replacen(added, "", 1),
                    None => {
                        let old = &before[spot.find(before)?];
                        format!("{}{old}{}", &now[..at.start], &now[at.end..])
                    }
                }
            };
            files::write(&spot.path, &back)?;
            tell(reload)?;
        }
        Kind::Gnome => {
            let now = p.current()?;
            if now != after {
                return Ok(Outcome::Skipped(format!("was changed to {now} since, that stays")));
            }
            programs::set_gnome_accent(before)?;
        }
        Kind::Follower { .. } | Kind::Blocked(_) => {}
    }
    Ok(Outcome::Changed)
}

/// Tells a running program to read its settings again.
fn tell(reload: &[&str]) -> Result<()> {
    match reload {
        [] => Ok(()),
        // pkill also "fails" when the program just isn't running. That is fine.
        ["pkill", ..] => {
            let _ = programs::run(reload);
            Ok(())
        }
        _ => programs::run(reload).map(|_| ()),
    }
}

/// Another program writes this file, so give it up to a second.
fn wait_for(p: &Program, wanted: &str) -> Result<Outcome> {
    let start = Instant::now();
    loop {
        let now = p.current()?;
        if now == wanted {
            if let Kind::Follower { nudge: Some(path), .. } = &p.kind {
                files::write(path, &files::read(path)?)?;
            }
            return Ok(Outcome::Changed);
        }
        if start.elapsed() > Duration::from_secs(1) {
            return Ok(Outcome::Skipped(format!("still has {now}")));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Without a person at the keyboard the answer is no: somebody chose that color on purpose.
fn ask(name: &str, current: &str, expected: &str, wanted: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("  {name} has {current}, helios expected {expected}. Change it to {wanted}? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok() && answer.trim().eq_ignore_ascii_case("y")
}

fn with_note(p: &Program) -> String {
    if p.note.is_empty() { p.name.into() } else { format!("{} ({})", p.name, p.note) }
}

/// Prints one line about a program. Gives back whether it follows now.
fn report(p: &Program, outcome: Result<Outcome>) -> bool {
    match outcome {
        Ok(Outcome::Changed) => println!("  changed      {}", with_note(p)),
        Ok(Outcome::Already) => println!("  had it       {}", with_note(p)),
        Ok(Outcome::Skipped(why)) => {
            println!("  left alone   {}: {why}", p.name);
            return false;
        }
        Err(e) => {
            println!("  FAILED       {}\n{e}", p.name);
            return false;
        }
    }
    true
}
