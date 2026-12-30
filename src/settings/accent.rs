//! The accent color.
//!
//! To add a program that keeps its color in a text file, add one `Program` to `programs`.

use super::Setting;
use super::theme::{PALETTE, palette};
use crate::color::Color;
use crate::files;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Part, Place, Program, Shape, Spot, run};
use std::path::Path;

pub const ACCENT: Setting = Setting {
    name: "accent",
    section: "LOOK",
    example: "#F00D2B",
    words: &["color", "colour", "theme", "highlight", "border", "ring", "focus", "button"],
    check,
    programs,
};

fn check(value: &str, _: &Path) -> Result<String> {
    Color::parse(value).map(|c| c.to_string()).ok_or_else(|| {
        problem(
            format!("`{value}` isn't a color"),
            "",
            "a color is # and then 3 or 6 of the characters 0-9 and a-f",
            "write it like this: #F00D2B",
        )
    })
}

/// GNOME only knows a few colors by name, so it gets the nearest one.
fn gnome_name(accent: &str) -> String {
    Color::parse(accent).map(|c| c.nearest_gnome_name().to_string()).unwrap_or_default()
}

const OBS_STYLE: &str = "obs-studio/themes/HeliOS.ovt";

const ZEN_LINES: &str = "
/* Written by helios. The accent comes from ~/Settings/system */
:root:not([zen-private-window='true']), zen-workspace { --zen-primary-color: {value} !important; }
";

/// Programs that need a step from you first. `helios` says so instead of keeping quiet.
pub fn not_set_up(home: &Path) -> Vec<&'static str> {
    let has = |path: &str| home.join(".config").join(path).exists();
    let mut names = vec![];
    if !has("qt6ct/colors/noctalia.conf") {
        names.push("Qt apps (see README)");
    }
    if has("obs-studio") && !has(OBS_STYLE) {
        names.push("OBS (see README)");
    }
    names
}

fn programs(home: &Path) -> Vec<Program> {
    let config = home.join(".config");
    let spot = |path: &str, steps: &[&'static str], comment| Spot {
        path: config.join(path),
        steps: steps.to_vec(),
        shape: Shape::Color,
        pass: 0,
        comment,
    };
    // Noctalia lists 22 colors in a row there. The accent is the last one.
    let qt = |name, folder: &str| Program {
        name,
        kind: Kind::Follower {
            place: Place::Spot(Spot {
                pass: 21,
                ..spot(&format!("{folder}/colors/noctalia.conf"), &["active_colors"], "#")
            }),
            nudge: Some(config.join(format!("{folder}/{folder}.conf"))),
        },
        note: "through Noctalia, open windows after 3 seconds",
    };

    let mut programs = vec![];
    programs.extend(noctalia(home, &config));
    programs.extend([
        Program {
            name: "GTK 4",
            kind: Kind::Follower {
                place: Place::Spot(spot(
                    "gtk-4.0/noctalia.css",
                    &["@define-color accent_color"],
                    "/*",
                )),
                nudge: None,
            },
            note: "through Noctalia, open windows after reopening them",
        },
        qt("Qt 6", "qt6ct"),
        qt("Qt 5", "qt5ct"),
        Program {
            name: "niri",
            kind: Kind::File {
                place: Place::Spot(spot("niri/config.kdl", &["focus-ring", "active-color"], "//")),
                reload: &[], // niri notices by itself
                add: "",
            },
            note: "",
        },
        Program {
            name: "kitty",
            kind: Kind::File {
                place: Place::Spot(spot("kitty/current-theme.conf", &["cursor"], "#")),
                // This signal is kitty's own way to say "read your settings again".
                reload: &["pkill", "-USR1", "-x", "kitty"],
                add: "",
            },
            note: "the cursor",
        },
        Program {
            name: "anyrun",
            kind: Kind::File {
                place: Place::Spot(spot("anyrun/style.css", &["@define-color accent"], "/*")),
                reload: &[], // it starts fresh every time
                add: "",
            },
            note: "",
        },
        Program {
            name: "OBS",
            kind: Kind::File {
                place: Place::Spot(spot(OBS_STYLE, &["--primary"], "/*")),
                reload: &[],
                add: "",
            },
            note: "after you restart it",
        },
        Program {
            name: "GNOME",
            kind: Kind::Gnome { key: "accent-color", part: Part::All, translate: gnome_name },
            note: "",
        },
    ]);
    programs.extend(zen(&config));
    programs
}

/// Noctalia keeps its colors in a palette, once for dark and once for light mode.
fn noctalia(home: &Path, config: &Path) -> Option<Program> {
    let scheme = run(&["noctalia", "msg", "color-scheme-get"]).ok()?;
    let kind = match scheme.split_once(' ') {
        // The text on the accent and its darker shades depend on it, so all of it is written.
        Some(("custom", PALETTE)) => palette(home),
        Some(("custom", name)) => {
            let light = run(&["noctalia", "msg", "theme-mode-get"]).is_ok_and(|m| m == "light");
            Kind::File {
                place: Place::Spot(Spot {
                    path: config.join(format!("noctalia/palettes/{name}.json")),
                    steps: vec![if light { "\"light\"" } else { "\"dark\"" }, "\"mPrimary\""],
                    shape: Shape::Color,
                    pass: 0,
                    comment: "//",
                }),
                reload: &["noctalia", "msg", "config-reload"],
                add: "",
            }
        }
        _ => Kind::Blocked(problem(
            "Noctalia's accent can't be changed",
            format!("Noctalia uses the color scheme \"{scheme}\""),
            "only a palette of your own has a file that can be changed",
            "choose a custom palette in Noctalia's settings",
        )),
    };
    Some(Program { name: "Noctalia", kind, note: "" })
}

/// Zen reads `userChrome.css` from your profile, once, when it starts.
fn zen(config: &Path) -> Option<Program> {
    let folder = config.join("zen");
    let profiles = files::read(&folder.join("profiles.ini")).ok()?;
    // A profile's own section says `Default=1`. The profile in use stands as a name.
    let profile =
        profiles.lines().filter_map(|l| l.strip_prefix("Default=")).find(|p| *p != "1")?;
    let profile = folder.join(profile);
    let path = profile.join("chrome/userChrome.css");
    let switch = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";
    let is_on = ["user.js", "prefs.js"]
        .iter()
        .any(|file| files::read(&profile.join(file)).is_ok_and(|text| text.contains(switch)));
    let kind = if !is_on {
        Kind::Blocked(problem(
            "Zen doesn't read its style file",
            profile.join("user.js").display().to_string(),
            "Zen ignores chrome/userChrome.css until a setting allows it",
            format!("add this line there, restart Zen and run `helios apply`:\n{switch}"),
        ))
    } else if path.exists() {
        let steps = vec!["--zen-primary-color"];
        Kind::File {
            place: Place::Spot(Spot { path, steps, shape: Shape::Color, pass: 0, comment: "/*" }),
            reload: &[],
            add: ZEN_LINES,
        }
    } else {
        Kind::Blocked(problem(
            "Zen has no file for its look yet",
            path.display().to_string(),
            "helios only changes files that exist, so that undo can put them back",
            "create it, empty, and run `helios apply`",
        ))
    };
    Some(Program { name: "Zen", kind, note: "after you restart it" })
}
