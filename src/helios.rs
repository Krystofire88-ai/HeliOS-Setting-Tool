//! What the commands do: set, apply, undo, why, history, check.

use crate::files;
use crate::history::{self, Change, Step};
use crate::problem::{Result, problem};
use crate::programs::{self, Kind, Place, Program};
use crate::settings::{ACCENT, ALL, PALETTE, Setting, THEME, not_set_up, sound, startup};
use crate::system_file::{self, SystemFile};
use crate::theme_file::Theme;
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
    /// Change programs that don't have the expected value, without asking.
    pub yes: bool,
}

/// What happened to one program.
enum Outcome {
    Changed,
    Already,
    Skipped(String),
}

impl Helios {
    /// Opens the settings. On the very first start it writes them from what the programs have now.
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
            let values: Vec<_> =
                ALL.iter().filter_map(|s| Some((*s, which(s, s.all_now(&h.home), yes)?))).collect();
            if !values.iter().any(|(s, _)| s.name == ACCENT.name) {
                return Err(h.unknown(&ACCENT));
            }
            files::write(&h.file, &system_file::first_file(&values))?;
            h.remember(&values)?;
            println!("Wrote {} with what you have now.\n", h.file.display());
        }
        Ok(h)
    }

    fn unknown(&self, setting: &Setting) -> crate::problem::Problem {
        problem(
            format!("helios doesn't know your {} yet", setting.name),
            self.file.display().to_string(),
            "no program it knows has a value to start from",
            format!(
                "write it there yourself:  [{}]  and below it  {}: {}",
                setting.section, setting.name, setting.example
            ),
        )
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

    /// The values helios set last, and the settings file as it was then.
    fn remember(&self, values: &[(&Setting, String)]) -> Result<()> {
        files::write(&self.state.join("settings.last"), &files::read(&self.file)?)?;
        for (setting, value) in values {
            files::write(&self.applied_file(setting), value)?;
        }
        Ok(())
    }

    fn applied_file(&self, setting: &Setting) -> PathBuf {
        // The accent was the first setting and had this file for itself.
        let name = match setting.name == ACCENT.name {
            true => "applied".into(),
            false => format!("applied-{}", setting.name),
        };
        self.state.join(name)
    }

    /// What helios set last. Before the first time, what the programs have now.
    fn applied(&self, setting: &Setting) -> Result<String> {
        let path = self.applied_file(setting);
        match path.exists() {
            true => Ok(files::read(&path)?.trim_end_matches('\n').into()),
            false => setting.now(&self.home).ok_or_else(|| self.unknown(setting)),
        }
    }

    /// The settings file. Mistakes in it are printed, and those lines are skipped.
    fn wanted(&self) -> Result<SystemFile> {
        let place = self.file.display().to_string();
        let file = system_file::parse(&files::read(&self.file)?, &place, &self.home);
        for p in &file.problems {
            eprintln!("{p}\n");
        }
        Ok(file)
    }

    pub fn get(&self, setting: &Setting) -> Result<String> {
        self.wanted()?.value(setting).map(str::to_string).ok_or_else(|| {
            let now = setting.now(&self.home).unwrap_or(setting.example.into());
            problem(
                format!("the settings have no usable {}", setting.name),
                self.file.display().to_string(),
                format!(
                    "[{}] has no line for it, so every program keeps what it has",
                    setting.section
                ),
                match setting.is_list() {
                    true => format!(
                        "add [{}] and one line for each: {}",
                        setting.section,
                        now.replace('\t', ", ")
                    ),
                    false => format!("helios set {} '{now}'", setting.name),
                },
            )
        })
    }

    pub fn set(&self, setting: &'static Setting, value: &str) -> Result<bool> {
        let _lock = self.lock()?;
        let before = files::read(&self.file)?;
        let mut after = system_file::with(&before, setting, value);
        let mut steps = vec![Step { setting, old: self.applied(setting)?, new: value.into() }];
        if setting.name == THEME.name {
            after = self.with_its_accent(value, &mut steps, after)?;
        }
        self.change(steps, "helios set", &before, &after)
    }

    /// A theme brings its accent along, for all programs. Gives back the settings file with it.
    fn with_its_accent(&self, theme: &str, steps: &mut Vec<Step>, file: String) -> Result<String> {
        let Some(accent) = Theme::read(theme, &self.home).own("accent") else { return Ok(file) };
        let accent = accent.to_string();
        steps.retain(|s| s.setting.name != ACCENT.name);
        steps.push(Step { setting: &ACCENT, old: self.applied(&ACCENT)?, new: accent.clone() });
        Ok(system_file::with(&file, &ACCENT, &accent))
    }

    /// Brings the programs in line with the settings file, after you edited it.
    /// `only_new` leaves out the settings that didn't change since the last time.
    pub fn apply(&self, only_new: bool) -> Result<bool> {
        let _lock = self.lock()?;
        let mut now = files::read(&self.file)?;
        let file = self.wanted()?;
        // A skipped line means its setting wasn't applied.
        let mut complete = file.problems.is_empty();
        let mut steps = vec![];
        for found in file.found {
            match self.applied(found.setting) {
                Ok(old) if only_new && old == found.value => {}
                Ok(old) => steps.push(Step { setting: found.setting, old, new: found.value }),
                Err(e) => {
                    println!("{e}\n");
                    complete = false;
                }
            }
        }
        if steps.is_empty() {
            return Ok(complete);
        }
        let last = fs::read_to_string(self.state.join("settings.last")).unwrap_or(now.clone());
        // Another theme brings its accent, unless you wrote a new accent in the same save.
        let is_new = |setting: &Setting| {
            steps.iter().find(|s| s.setting.name == setting.name && s.old != s.new)
        };
        if let (Some(theme), None) = (is_new(&THEME).map(|s| s.new.clone()), is_new(&ACCENT)) {
            now = self.with_its_accent(&theme, &mut steps, now)?;
        }
        Ok(self.change(steps, "the settings file", &last, &now)? && complete)
    }

    /// Gives back whether every program followed.
    fn change(&self, mut steps: Vec<Step>, by: &str, before: &str, after: &str) -> Result<bool> {
        // The theme first: it moves Noctalia to our own palette, and the accent then goes there
        // and not into yours.
        steps.sort_by_key(|s| s.setting.name != THEME.name);
        let change = Change::start(&self.state, by, steps)?;
        change.keep("settings", "before", before)?;
        change.keep("settings", "after", after)?;
        if files::read(&self.file)? != after {
            files::write(&self.file, after)?;
        }

        // Undo waits for a theme's followers to have this again.
        for step in change.steps.iter().filter(|s| s.setting.name == THEME.name) {
            for p in step.setting.programs(&self.home) {
                if let (Kind::Follower { .. }, Ok(now)) = (&p.kind, p.current()) {
                    change.keep(&kept_name(step.setting, &p), "before", &now)?;
                }
            }
        }

        let mut patience = PATIENCE;
        let has_theme = change.steps.iter().any(|s| s.setting.name == THEME.name);
        let mut complete = true;
        for step in &change.steps {
            println!("{}", step.describe());
            let programs = step.setting.programs(&self.home);
            if programs.is_empty() {
                println!("  nothing on this computer follows it");
                complete = false;
            }
            for p in programs.iter().filter(|p| !matches!(p.kind, Kind::Follower { .. })) {
                // If Noctalia didn't move to our palette, this would be yours.
                let is_yours =
                    step.setting.name == ACCENT.name && p.name == "Noctalia" && !p.is_ours();
                complete &= match has_theme && is_yours {
                    true => report(p, Ok(Outcome::Skipped("uses a palette of its own".into()))),
                    false => report(p, self.change_one(p, step, &change)),
                };
            }
            for p in programs.iter().filter(|p| matches!(p.kind, Kind::Follower { .. })) {
                complete &= report(p, wait_for(p, &p.wanted(&step.new), &mut patience));
            }
            if step.setting.name == ACCENT.name {
                for name in not_set_up(&self.home) {
                    println!("  not set up   {name}");
                }
            }
        }
        let new: Vec<_> = change.steps.iter().map(|s| (s.setting, s.new.clone())).collect();
        self.remember(&new)?;
        Ok(complete)
    }

    fn change_one(&self, p: &Program, step: &Step, change: &Change) -> Result<Outcome> {
        let current = p.current()?;
        let wanted = p.wanted(&step.new);
        if current == wanted {
            return Ok(match p.kind {
                // The settings file was written just before this.
                Kind::ReadsSettings { .. } => Outcome::Changed,
                _ => Outcome::Already,
            });
        }
        let name = kept_name(step.setting, p);
        let expected = match step.setting.name == THEME.name {
            // The old theme's file may have changed since, so only what was written then counts.
            // The first time nothing was, and then the copy is enough.
            true => self.last_written(&name)?.unwrap_or(current.clone()),
            false => p.wanted(&step.old),
        };
        let chosen = current != expected && current != programs::NONE_YET && !p.is_ours();
        if chosen && !self.yes {
            let (has, expected) = differences(&current, &expected);
            if !ask(p.name, &has, &expected, &differences(&current, &wanted).1) {
                return Ok(Outcome::Skipped(format!("has {has}, helios expected {expected}")));
            }
        }
        match &p.kind {
            Kind::File { place, reload, add } => {
                let before = match p.is_ours() && !place.path().exists() {
                    true => String::new(),
                    false => files::read(place.path())?,
                };
                let after = match !add.is_empty() && place.get(&before).is_err() {
                    true => place.add(&before, add, &wanted),
                    false => place.put(&before, &wanted)?,
                };
                // First its file, so that kitty is never told to play one that isn't there.
                if step.setting.name == sound::SOUND_VOLUME.name && p.name == "kitty" {
                    sound::make_bell(place.path(), &wanted)?;
                }
                change.keep(&name, "path", &place.path().display().to_string())?;
                change.keep(&name, "before", &before)?;
                change.keep(&name, "after", &after)?;
                write_and_tell(place.path(), &after, reload)?;
            }
            Kind::Noctalia { file, set, .. } => {
                change.keep(&name, "before", &files::read(file)?)?;
                change.keep(&name, "old", &current)?;
                change.keep(&name, "new", &wanted)?;
                let done = set(&wanted);
                // Also if it failed halfway, so that undo takes back the half.
                change.keep(&name, "after", &files::read(file)?)?;
                done?;
            }
            Kind::Gnome { key, part, .. } => {
                change.keep(&name, "before", &current)?;
                change.keep(&name, "after", &wanted)?;
                programs::set_gnome(key, part, &wanted)?;
            }
            Kind::Follower { .. } | Kind::ReadsSettings { .. } | Kind::Blocked(_) => {}
        }
        // Only now, because a value that was never written would look like your choice next time.
        if step.setting.name == THEME.name {
            change.keep(&name, "value", &wanted)?;
        }
        Ok(Outcome::Changed)
    }

    /// What helios last gave this program for a theme. `None` if it never did.
    fn last_written(&self, name: &str) -> Result<Option<String>> {
        let changes = history::all(&self.state)?;
        Ok(changes.iter().rev().filter(|c| !c.is_undone()).find_map(|c| c.kept(name, "value")))
    }

    pub fn undo(&self) -> Result<bool> {
        let _lock = self.lock()?;
        let changes = history::all(&self.state)?;
        let Some(change) = changes.iter().rev().find(|c| !c.is_undone()) else {
            println!("There is nothing to undo.");
            return Ok(true);
        };
        println!("taking back what {} changed, {}", change.by, change.time);

        // The settings file is put back the same way as the programs' files.
        if let (Some(before), Some(after)) =
            (change.kept("settings", "before"), change.kept("settings", "after"))
        {
            let now = files::read(&self.file)?;
            let back = match now == after {
                true => before,
                false => change
                    .steps
                    .iter()
                    .fold(now, |text, s| system_file::with(&text, s.setting, &s.old)),
            };
            files::write(&self.file, &back)?;
        }

        let mut complete = true;
        // Backwards, because two settings can have changed the same file.
        for step in change.steps.iter().rev() {
            println!(
                "{}",
                Step { old: step.new.clone(), new: step.old.clone(), ..*step }.describe()
            );
            // Not only those that follow now: the old theme may leave the wallpaper alone.
            for p in (step.setting.programs)(&self.home).iter().rev() {
                let name = kept_name(step.setting, p);
                let kept = change.kept(&name, "before").zip(change.kept(&name, "after"));
                if let Some((before, after)) = kept {
                    let value = |when| change.kept(&name, when).unwrap_or_default();
                    let values = (&*value("old"), &*value("new"));
                    let done = match (&p.kind, change.kept(&name, "path")) {
                        // Noctalia uses another palette now, so this isn't the file we changed.
                        (Kind::File { place, reload, .. }, Some(path))
                            if Path::new(&path) != place.path() =>
                        {
                            undo_elsewhere(Path::new(&path), &before, &after, reload)
                        }
                        // Changes from before the themes didn't note the file. It wasn't ours.
                        (_, None) if p.is_ours() => {
                            Ok(Outcome::Skipped("uses another palette than it did then".into()))
                        }
                        _ => undo_one(p, &before, &after, values),
                    };
                    complete &= report(p, done);
                }
            }
        }
        // After all steps, because the accent's followers wait for what the theme's step puts back.
        let mut patience = PATIENCE;
        let mut said = vec![];
        for step in &change.steps {
            for p in step.setting.programs(&self.home) {
                // Under a theme and its accent stand the same programs. One line for each is enough.
                if matches!(p.kind, Kind::Follower { .. }) && !said.contains(&p.name) {
                    // A theme's followers compare with the old theme, which they may never have had.
                    let old = match step.setting.name == THEME.name {
                        true => change.kept(&kept_name(step.setting, &p), "before"),
                        false => Some(p.wanted(&step.old)),
                    };
                    let Some(old) = old else { continue };
                    said.push(p.name);
                    complete &= report(&p, wait_for(&p, &old, &mut patience));
                }
            }
        }
        change.mark_undone()?;
        let old: Vec<_> = change.steps.iter().map(|s| (s.setting, s.old.clone())).collect();
        self.remember(&old)?;
        Ok(complete)
    }

    pub fn why(&self, setting: &'static Setting) -> Result<bool> {
        let value = self.get(setting)?;
        println!("{}: {}", setting.name, value.replace('\t', ", "));
        println!("  written in  {}", self.file.display());
        let changes = history::all(&self.state)?;
        let last = changes.iter().rev().filter(|c| !c.is_undone()).find_map(|c| {
            c.steps.iter().find(|s| s.setting.name == setting.name).map(|step| (c, step))
        });
        match last {
            Some((c, step)) => {
                let old = step.old.replace('\t', ", ");
                println!("  set by      {}, {}, before it was {old}", c.by, c.time)
            }
            None => println!("  set by      nobody yet, helios found it when it first started"),
        }
        Ok(self.follows(setting, &value))
    }

    /// Reads every program's own files and says who follows.
    pub fn check(&self) -> Result<bool> {
        let file = self.wanted()?;
        let mut complete = true;
        let mut installed = true;
        for found in file.found {
            println!("{}: {}", found.setting.name, found.value.replace('\t', ", "));
            complete &= self.follows(found.setting, &found.value);
            if found.setting.is_list() {
                let missing = startup::not_installed(&found.value);
                if !missing.is_empty() {
                    println!("  not installed  {}", missing.join(", "));
                    installed = false;
                }
            }
        }
        if !complete {
            println!("\nBring them in line with:  helios apply");
        }
        // A skipped line means its setting wasn't checked at all.
        Ok(complete && installed && file.problems.is_empty())
    }

    fn follows(&self, setting: &Setting, value: &str) -> bool {
        let mut complete = true;
        for p in setting.programs(&self.home) {
            let wanted = p.wanted(value);
            match p.current() {
                Ok(now) if now == wanted => println!("  follows      {}", with_note(&p)),
                Ok(now) if now == programs::NONE_YET => {
                    println!("  not set yet  {}", p.name);
                    complete = false;
                }
                Ok(now) => {
                    let (now, wanted) = match setting.name == THEME.name {
                        true => differences(&now, &wanted),
                        false => (now.replace('\t', ", "), wanted.replace('\t', ", ")),
                    };
                    println!("  has its own  {}: {now} instead of {wanted}", p.name);
                    complete = false;
                }
                Err(e) => {
                    println!("  unclear      {}\n{e}", p.name);
                    complete = false;
                }
            }
        }
        if setting.name == ACCENT.name {
            for name in not_set_up(&self.home) {
                println!("  not set up   {name}");
            }
        }
        complete
    }

    pub fn history(&self) -> Result<bool> {
        let changes = history::all(&self.state)?;
        if changes.is_empty() {
            println!("Nothing was changed yet.");
        }
        for c in changes {
            let undone = if c.is_undone() { "   (undone)" } else { "" };
            for step in &c.steps {
                println!("{}   {}   by {}{undone}", c.time, step.describe(), c.by);
            }
        }
        Ok(true)
    }
}

/// What the copies of a program's file are called in the history.
fn kept_name(setting: &Setting, p: &Program) -> String {
    match setting.name == ACCENT.name {
        true => p.name.into(),
        false => format!("{} {}", setting.name, p.name),
    }
}

/// The two values without the parts that are equal, such as 18 of kitty's 20 colors.
fn differences(one: &str, other: &str) -> (String, String) {
    let (a, b): (Vec<_>, Vec<_>) = (one.split('\t').collect(), other.split('\t').collect());
    if a.len() != b.len() || one == other {
        return (a.join(", "), b.join(", "));
    }
    let (a, b): (Vec<_>, Vec<_>) = a.into_iter().zip(b).filter(|(a, b)| a != b).unzip();
    (a.join(", "), b.join(", "))
}

/// Puts back a file that the program doesn't use any more, but only if nobody changed it since.
fn undo_elsewhere(path: &Path, before: &str, after: &str, reload: &[&str]) -> Result<Outcome> {
    // Without an old version there is nothing to put back.
    if before.is_empty() || !path.exists() || files::read(path)? != after {
        let path = path.display();
        return Ok(Outcome::Skipped(format!("no longer uses {path}, so that file stays")));
    }
    write_and_tell(path, before, reload)?;
    Ok(Outcome::Changed)
}

/// Puts back the exact old file. If it was edited since, only our value goes back,
/// so the newer edits aren't lost.
/// `old` and `new` are the values themselves, for what Noctalia is told to do.
fn undo_one(p: &Program, before: &str, after: &str, (old, new): (&str, &str)) -> Result<Outcome> {
    match &p.kind {
        // Nobody else writes it, so the old one is right. Before the first theme there was none.
        Kind::File { place: Place::Ours(path, _), reload, .. } => {
            let used = programs::run(&["noctalia", "msg", "color-scheme-get"]);
            if before.is_empty() && used? == format!("custom {PALETTE}") {
                return Ok(Outcome::Skipped("Noctalia still uses it".into()));
            }
            match before.is_empty() {
                true => fs::remove_file(path).map_err(|e| {
                    problem(
                        "a file that helios wrote can't be removed",
                        path.display().to_string(),
                        e.to_string(),
                        "remove it yourself. No program uses it any more",
                    )
                })?,
                false => files::write(path, before)?,
            }
            tell(reload)?;
        }
        Kind::File { place, reload, .. } => {
            let now = files::read(place.path())?;
            let back = if now == after {
                before.to_string()
            } else {
                let has = place.get(&now)?;
                if has != place.get(after)? {
                    return Ok(Outcome::Skipped(format!("was changed to {has} since, that stays")));
                }
                match (after.strip_prefix(before), place.get(before)) {
                    // We only added lines at the end, so only those go.
                    (Some(added), _) if now.contains(added) => now.replacen(added, "", 1),
                    (_, Ok(old)) => place.put(&now, &old)?,
                    // It had no line before, and the program has rewritten its file since.
                    _ => place.remove(&now)?,
                }
            };
            write_and_tell(place.path(), &back, reload)?;
        }
        Kind::Noctalia { file, now, set, .. } => {
            if files::read(file)? == after {
                // Its settings go back byte for byte, and it reads them again.
                write_and_tell(file, before, &["noctalia", "msg", "config-reload"])?;
            } else {
                let has = now(file)?;
                // Of the palette only the name counts, not whether you switched to light since.
                let same = match new.split_once('\t') {
                    Some((palette, _)) => has.split('\t').next() == Some(palette),
                    None => has == new,
                };
                if !same {
                    let has = has.replace('\t', ", ");
                    return Ok(Outcome::Skipped(format!("was changed to {has} since, that stays")));
                }
            }
            // If somebody edited its settings since, it has to be told instead.
            let start = Instant::now();
            while now(file)? != old {
                if start.elapsed() > Duration::from_secs(1) {
                    set(old)?;
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        Kind::Gnome { key, part, .. } => {
            let now = p.current()?;
            if now != after {
                return Ok(Outcome::Skipped(format!("was changed to {now} since, that stays")));
            }
            programs::set_gnome(key, part, before)?;
        }
        Kind::Follower { .. } | Kind::ReadsSettings { .. } | Kind::Blocked(_) => {}
    }
    Ok(Outcome::Changed)
}

/// Noctalia ignores its settings if they are the same as what it wrote last itself, for example
/// after an undo. So it gets them with one more line break first, and then exactly as they must be.
fn write_and_tell(path: &Path, text: &str, reload: &[&str]) -> Result<()> {
    if path.ends_with("noctalia/settings.toml") {
        files::write(path, &format!("{text}\n"))?;
        tell(reload)?;
    }
    files::write(path, text)?;
    tell(reload)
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

/// How long all followers of one change get together. With a new wallpaper they need almost 3 seconds.
const PATIENCE: Duration = Duration::from_secs(5);

/// Another program writes this file, and that takes a moment. The time waited goes off `patience`,
/// so that ten followers of a program that failed don't take ten times as long.
fn wait_for(p: &Program, wanted: &str, patience: &mut Duration) -> Result<Outcome> {
    let start = Instant::now();
    let outcome = loop {
        let now = p.current()?;
        if now == wanted {
            if let Kind::Follower { nudge: Some(path), .. } = &p.kind {
                files::write(path, &files::read(path)?)?;
            }
            break Outcome::Changed;
        }
        if start.elapsed() > *patience {
            break Outcome::Skipped(format!("still has {}", differences(&now, wanted).0));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    *patience = patience.saturating_sub(start.elapsed());
    Ok(outcome)
}

/// On the first start: which value goes into the settings file. If the programs disagree, you say
/// which one is right. Without a person at the keyboard it is the most important program's.
fn which(setting: &Setting, values: Vec<(String, Vec<&str>)>, yes: bool) -> Option<String> {
    let first = values.first()?.0.clone();
    if values.len() == 1 {
        return Some(first);
    }
    println!("Your programs disagree about {}:", setting.name);
    for (i, (value, names)) in values.iter().enumerate() {
        println!("  {}  {}  {}", i + 1, value.replace('\t', ", "), names.join(", "));
    }
    if !yes && std::io::stdin().is_terminal() {
        loop {
            print!("Which one is right? Enter means 1: ");
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            let read = std::io::stdin().read_line(&mut answer).unwrap_or(0);
            if read == 0 {
                println!();
                break; // Ctrl+D instead of an answer
            }
            let number = if answer.trim().is_empty() { Ok(1) } else { answer.trim().parse() };
            match number.ok().and_then(|n: usize| values.get(n.checked_sub(1)?)) {
                Some((value, _)) => return Some(value.clone()),
                None => println!("Type a number from 1 to {}.", values.len()),
            }
        }
    }
    println!("helios took {first}. If that is wrong: helios set {} '...'", setting.name);
    Some(first)
}

/// Without a person at the keyboard the answer is no: somebody chose that value on purpose.
fn ask(name: &str, current: &str, expected: &str, wanted: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("  {name} has {current}, helios expected {expected}. Change it to {wanted}? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok() && answer.trim().eq_ignore_ascii_case("y")
}

pub fn with_note(p: &Program) -> String {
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
