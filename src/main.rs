//! helios: change a setting once, and every program follows.

/// Like Rust's own, but without its crash when nobody reads on, as in `helios check | head`.
/// The program goes on, so a change is never left half done.
macro_rules! println {
    ($($text:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($text)*);
    }};
}
macro_rules! eprintln {
    ($($text:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($text)*);
    }};
}

mod color;
mod files;
mod find;
mod helios;
mod history;
mod problem;
mod programs;
mod settings;
mod system_file;
mod theme_file;
mod workspaces;

use helios::Helios;
use problem::{Problem, Result, problem};
use settings::{ALL, Setting};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "\
helios: change a setting once, and every program follows

  helios set accent '#F00D2B'  change it everywhere
  helios get accent            show it
  helios why accent            who set it, and which programs follow
  helios undo                  take back the last change
  helios history               all changes
  helios check                 which programs don't have it
  helios find red              settings that have to do with a word
  helios apply                 use the settings file now
  helios watch                 keep running, and apply the file whenever you save it

  accent       a color
  font         a font you have installed, and font_size for its size
  cursor       the theme of the mouse cursor
  sounds       on or off: notifications, volume keys, the terminal's bell
  sound_volume how loud they are, from 0 to 100
  theme        the colors of everything, and the wallpaper if the theme has one. The files in ~/Settings/themes
  file_picker  which window opens when an app asks for a file
  startup      what starts when you log in. Only in the file, one line for each,
               or for a workspace: workspace 1 { kitty, zen-browser }

  --yes   also change programs that have an unexpected value, without asking

You can also edit ~/Settings/system.";

fn main() -> ExitCode {
    let mut words: Vec<String> = std::env::args().skip(1).collect();
    let yes = words.iter().any(|w| w == "--yes");
    words.retain(|w| w != "--yes");
    match run(&words.iter().map(String::as_str).collect::<Vec<_>>(), yes) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2), // it worked, but a program didn't follow or a line was skipped
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str], yes: bool) -> Result<bool> {
    if matches!(words, [] | ["help" | "--help" | "-h"]) {
        println!("{HELP}");
        return Ok(true);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| {
        problem(
            "your home folder is unknown",
            "$HOME",
            "it isn't set",
            "start helios from a normal login",
        )
    })?;
    let open = || Helios::open(&home, yes);

    match words {
        ["set", name, value @ ..] => {
            let setting = setting(words, name)?;
            let wrong = |what, why, fix| Err(problem(what, format!("helios set {name}"), why, fix));
            if setting.is_list() {
                return wrong(
                    format!("`{name}` is a list"),
                    "a command can only set one value",
                    format!("edit [{}] in ~/Settings/system, one line for each", setting.section),
                );
            }
            if value.is_empty() {
                return wrong(
                    "the value is missing".into(),
                    "nothing came after the name. Some shells drop a word that starts with #",
                    format!("put it in quotes: helios set {name} '{}'", setting.example),
                );
            }
            // A font name with spaces works without quotes too.
            let value = (setting.check)(&value.join(" "), &home)
                .map_err(|e| Problem { place: format!("helios set {name}"), ..e })?;
            open()?.set(setting, &value)
        }
        ["get", name] => {
            println!("{}", open()?.get(setting(words, name)?)?.replace('\t', "\n"));
            Ok(true)
        }
        ["why", name] => {
            let setting = setting(words, name)?;
            open()?.why(setting)
        }
        ["set" | "get" | "why", ..] => setting(words, "").map(|_| true),
        ["find", words @ ..] => find::find(&home, words),
        ["undo"] => open()?.undo(),
        ["history"] => open()?.history(),
        ["check"] => open()?.check(),
        ["apply"] => open()?.apply(false),
        ["watch"] => watch(&open()?),
        // Only niri runs this, with the lines from its own file.
        ["startup", entries @ ..] => workspaces::start(entries),
        _ => Err(problem(
            format!("there is no command `{}`", words[0]),
            format!("helios {}", words.join(" ")),
            "it isn't one of the commands in `helios help`",
            system_file::suggest(
                words[0],
                &["set", "get", "why", "undo", "history", "check", "find", "apply", "watch"],
            ),
        )),
    }
}

fn setting(words: &[&str], name: &str) -> Result<&'static Setting> {
    Setting::find(name).ok_or_else(|| {
        problem(
            format!("there is no setting `{name}`"),
            format!("helios {}", words.join(" ")),
            "it isn't one of the settings helios knows",
            system_file::suggest(name, &ALL.map(|s| s.name)),
        )
    })
}

/// Looks at the settings file twice a second. That costs next to nothing and needs no library.
fn watch(helios: &Helios) -> Result<bool> {
    println!("Watching {}. Ctrl+C stops it.", helios.file.display());
    let saved = || std::fs::metadata(&helios.file).and_then(|m| m.modified()).ok();
    let mut last = None;
    loop {
        let now = saved();
        if now.is_some() && now != last {
            last = now;
            // Nobody sees this program's output, so problems become a notification.
            let message = match helios.apply(true) {
                Ok(true) => None,
                Ok(false) => Some("Not everything was applied. See: helios check".to_string()),
                Err(e) => Some(e.to_string()),
            };
            if let Some(text) = message {
                eprintln!("{text}");
                let _ = programs::run(&["notify-send", "HeliOS settings", &text]);
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
