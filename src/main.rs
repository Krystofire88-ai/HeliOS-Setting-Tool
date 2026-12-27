//! helios: change a setting once, and every program follows.

mod color;
mod files;
mod helios;
mod history;
mod problem;
mod programs;
mod settings;

use color::Color;
use helios::Helios;
use problem::{Result, problem};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "\
helios: change a setting once, and every program follows

  helios set accent #F00D2B   change it everywhere
  helios get accent           show it
  helios why accent           who set it, and which programs follow
  helios undo                 take back the last change
  helios history              all changes
  helios check                which programs don't have it
  helios apply                use the settings file now
  helios watch                keep running, and apply the file whenever you save it

  --yes   also change programs that have an unexpected color, without asking

You can also edit ~/Settings/system.";

fn main() -> ExitCode {
    let mut words: Vec<String> = std::env::args().skip(1).collect();
    let yes = words.iter().any(|w| w == "--yes");
    words.retain(|w| w != "--yes");
    match run(&words.iter().map(String::as_str).collect::<Vec<_>>(), yes) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2), // it worked, but not every program followed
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
        ["set", "accent", value] => {
            let color = Color::parse(value).ok_or_else(|| {
                problem(
                    format!("`{value}` isn't a color"),
                    "helios set accent",
                    "a color is # and then 3 or 6 of the characters 0-9 and a-f",
                    "helios set accent #F00D2B",
                )
            })?;
            open()?.set(color)
        }
        // fish and bash read `#` after a space as a comment, so the color never arrives.
        ["set", "accent"] => Err(problem(
            "the color is missing",
            "helios set accent",
            "nothing came after `accent`. Some shells drop a word that starts with #",
            "put it in quotes: helios set accent '#F00D2B'",
        )),
        ["get", "accent"] => {
            println!("{}", open()?.accent()?);
            Ok(true)
        }
        ["why", "accent"] => open()?.why(),
        ["set" | "get" | "why", rest @ ..] => {
            let name = rest.first().copied().unwrap_or("");
            Err(problem(
                format!("there is no setting `{name}`"),
                format!("helios {}", words.join(" ")),
                "helios only knows `accent` so far",
                settings::suggest(name, &["accent"]),
            ))
        }
        ["undo"] => open()?.undo(),
        ["history"] => open()?.history(),
        ["check"] => open()?.check(),
        ["apply"] => open()?.apply(),
        ["watch"] => watch(&open()?),
        _ => Err(problem(
            format!("there is no command `{}`", words[0]),
            format!("helios {}", words.join(" ")),
            "it isn't one of the commands in `helios help`",
            settings::suggest(
                words[0],
                &["set", "get", "why", "undo", "history", "check", "apply", "watch"],
            ),
        )),
    }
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
            let result = match helios.is_behind() {
                Ok(true) => helios.apply(),
                other => other.map(|_| true),
            };
            // Nobody sees this program's output, so problems become a notification.
            let message = match result {
                Ok(true) => None,
                Ok(false) => Some("Not every program followed. See: helios check".to_string()),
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
