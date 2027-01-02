//! System sounds: on or off, and how loud. Noctalia's sounds and kitty's bell, the "bubble pop".
//! Apps such as a browser or a game have a volume of their own, which stays.

use super::Setting;
use crate::problem::{Problem, Result, problem};
use crate::programs::{Kind, Place, Program, Shape, Spot, run};
use std::path::Path;

pub const SOUNDS: Setting = Setting {
    name: "sounds",
    section: "SOUND",
    example: "off",
    words: &["bell", "beep", "pop", "noise", "mute", "silent", "silence", "notification"],
    check,
    programs,
};

pub const SOUND_VOLUME: Setting = Setting {
    name: "sound_volume",
    section: "SOUND",
    example: "50",
    words: &["bell", "beep", "pop", "noise", "loud", "louder", "quiet", "quieter", "notification"],
    check: check_volume,
    programs: programs_volume,
};

fn check(value: &str, _: &Path) -> Result<String> {
    match value {
        "on" | "off" => Ok(value.into()),
        _ => Err(problem(
            format!("`{value}` isn't on or off"),
            "",
            "sounds are either on or off. How loud they are is `sound_volume`",
            "write it like this: off",
        )),
    }
}

fn check_volume(value: &str, _: &Path) -> Result<String> {
    match value.parse::<u8>() {
        Ok(volume) if volume <= 100 => Ok(volume.to_string()),
        _ => Err(problem(
            format!("`{value}` isn't a volume"),
            "",
            "a volume is a whole number from 0 to 100",
            "write it like this: 50",
        )),
    }
}

fn noctalia(home: &Path, key: &'static str, shape: Shape, add: &'static str) -> Program {
    Program {
        name: "Noctalia",
        kind: Kind::File {
            place: Place::Spot(Spot {
                path: home.join(".local/state/noctalia/settings.toml"),
                steps: vec!["[audio]", key],
                shape,
                pass: 0,
                comment: "#",
            }),
            reload: &["noctalia", "msg", "config-reload"],
            add,
        },
        note: "notifications, volume keys, screenshots, charger",
    }
}

fn kitty(home: &Path, key: &'static str, shape: Shape, add: &'static str) -> Program {
    Program {
        name: "kitty",
        kind: Kind::File {
            place: Place::Spot(Spot {
                path: home.join(".config/kitty/kitty.conf"),
                steps: vec![key],
                shape,
                pass: 0,
                comment: "#",
            }),
            reload: &["pkill", "-USR1", "-x", "kitty"],
            add,
        },
        note: "the bell",
    }
}

fn programs(home: &Path) -> Vec<Program> {
    vec![
        noctalia(
            home,
            "enable_sounds",
            Shape::Other { read: on_or_off, write: true_or_false, unset: Some("on") },
            "\n[audio]\nenable_sounds = {value}\n",
        ),
        kitty(
            home,
            "enable_audio_bell",
            Shape::Other { read: on_or_off, write: yes_or_no, unset: Some("on") },
            "\n# Written by helios. It comes from ~/Settings/system\nenable_audio_bell {value}\n",
        ),
    ]
}

fn programs_volume(home: &Path) -> Vec<Program> {
    vec![
        noctalia(
            home,
            "sound_volume",
            Shape::Other { read: percent, write: part_of_one, unset: Some("50") },
            "\n[audio]\nsound_volume = {value}\n",
        ),
        kitty(
            home,
            "bell_path",
            Shape::Other { read: bell_volume, write: bell_name, unset: None },
            "\n# Written by helios. It comes from ~/Settings/system\nbell_path {value}\n",
        ),
    ]
}

fn on_or_off(written: &str) -> String {
    match written {
        "true" | "yes" | "y" => "on".into(),
        "false" | "no" | "n" => "off".into(),
        other => other.into(),
    }
}

fn true_or_false(value: &str) -> String {
    (value == "on").to_string()
}

fn yes_or_no(value: &str) -> String {
    if value == "on" { "yes" } else { "no" }.into()
}

/// Noctalia writes 0.5 for 50.
fn percent(written: &str) -> String {
    match written.parse::<f64>() {
        Ok(part) => (part * 100.0).round().to_string(),
        Err(_) => written.into(),
    }
}

fn part_of_one(value: &str) -> String {
    // `{:?}` keeps the point in 1.0, so it stays the same kind of number for TOML.
    value.parse::<f64>().map_or(value.into(), |percent| format!("{:?}", percent / 100.0))
}

/// kitty can't change the bell's volume, only its file. So each volume gets a file of its own,
/// and the name says which it is. kitty looks for it beside kitty.conf.
fn bell_name(value: &str) -> String {
    format!("helios-bell-{value}.wav")
}

/// A bell you chose yourself stays as it is written, so it counts as your choice.
fn bell_volume(written: &str) -> String {
    let volume = written.strip_prefix("helios-bell-").and_then(|name| name.strip_suffix(".wav"));
    volume.unwrap_or(written).into()
}

const BELL: &str = "/usr/share/sounds/freedesktop/stereo/bell.oga";

/// Writes the bell with this volume beside kitty.conf.
pub fn make_bell(kitty_conf: &Path, volume: &str) -> Result<()> {
    let bell = kitty_conf.with_file_name(bell_name(volume)).display().to_string();
    // The bell's file is louder than that of a notification. Times 0.63 (4 dB less), both are
    // about as loud at the same volume. Measured with ffmpeg's `volumedetect`.
    let filter = format!("volume={volume}/100*0.63");
    run(&["ffmpeg", "-v", "error", "-nostdin", "-y", "-i", BELL, "-af", &filter, &bell])
        .map(|_| ())
        .map_err(|e| Problem {
            what: "the quieter bell can't be made".into(),
            fix: "install what it needs: sudo pacman -S ffmpeg sound-theme-freedesktop".into(),
            ..e
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_volume_survives_being_written_and_read() {
        for volume in 0..=100 {
            let volume = volume.to_string();
            assert_eq!(percent(&part_of_one(&volume)), volume);
            assert_eq!(bell_volume(&bell_name(&volume)), volume);
        }
        assert_eq!(part_of_one("100"), "1.0");
        assert_eq!(bell_volume("/my/own.wav"), "/my/own.wav");
    }
}
