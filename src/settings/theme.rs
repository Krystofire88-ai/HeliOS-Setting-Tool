//! The theme: the colors of the whole desktop, and its wallpaper if it has one.
//! The HeliOS apps read it from the settings file themselves, see `src/themes.rs` in the toolkit.
//! Noctalia, kitty and anyrun get colors worked out from it, and GTK and Qt get theirs from Noctalia.

use super::{ACCENT, Setting};
use crate::color::{BLACK, Color};
use crate::files;
use crate::problem::{Result, problem};
use crate::programs::{Kind, Place, Program, Shape, Spot, ThemeColor, run};
use crate::system_file::{self, suggest};
use crate::theme_file::Theme;
use std::path::Path;

pub const THEME: Setting = Setting {
    name: "theme",
    section: "THEME",
    example: "nord",
    words: &[
        "color",
        "colour",
        "dark",
        "light",
        "look",
        "style",
        "background",
        "palette",
        "wallpaper",
    ],
    check,
    programs,
};

/// What the toolkit shows while no theme is chosen. It has this one inside, so it needs no file.
const USUAL: &str = "catppuccin_mocha";

fn check(value: &str, home: &Path) -> Result<String> {
    let folder = home.join("Settings/themes");
    let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    let mut themes: Vec<String> = entries
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    themes.push(USUAL.into());
    themes.sort();
    themes.dedup();
    if themes.iter().any(|t| t == value) {
        return Ok(value.into());
    }
    Err(problem(
        format!("there is no theme `{value}`"),
        "",
        format!("{} has no file with this name", folder.display()),
        suggest(value, &themes.iter().map(String::as_str).collect::<Vec<_>>()),
    ))
}

/// Noctalia's palette that helios writes. Yours stay untouched.
pub const PALETTE: &str = "HeliOS";

const RELOAD: &[&str] = &["noctalia", "msg", "config-reload"];

const TERMINAL: [&str; 16] = [
    "color0", "color1", "color2", "color3", "color4", "color5", "color6", "color7", "color8",
    "color9", "color10", "color11", "color12", "color13", "color14", "color15",
];

/// They all get the theme that stands in the settings file, which is written before them.
fn programs(home: &Path) -> Vec<Program> {
    let mut programs = vec![Program {
        name: "HeliOS apps",
        kind: Kind::ReadsSettings { file: home.join("Settings/system"), now },
        note: "",
    }];
    let (theme, _) = chosen(home);
    let config = home.join(".config");
    let settings = home.join(".local/state/noctalia/settings.toml");
    let has_noctalia = settings.exists();
    if has_noctalia {
        let mode = if theme.is_dark() { "dark" } else { "light" };
        programs.extend([
            // Undo goes backwards, so Noctalia leaves the palette before it is removed.
            Program { name: "Noctalia's palette", kind: palette(home), note: "" },
            Program {
                name: "Noctalia",
                kind: Kind::Noctalia {
                    file: settings.clone(),
                    now: scheme_now,
                    set: set_scheme,
                    wanted: Some(Ok(format!("custom {PALETTE}\t{mode}"))),
                },
                note: "",
            },
        ]);
    }

    let colors = |path: &str, comment, list: Vec<(&'static str, usize, Color)>| {
        let path = config.join(path);
        let lines = list.into_iter().map(|(name, pass, color)| ThemeColor {
            name,
            spot: Spot {
                path: path.clone(),
                steps: vec![name],
                shape: Shape::Color,
                pass,
                comment,
            },
            color,
        });
        Place::Colors(path.clone(), lines.collect())
    };
    let (background, text) = (theme.color("background"), theme.color("text"));
    let selection = theme.color("terminal_selection");
    let mut kitty = vec![
        ("background", 0, background),
        ("foreground", 0, text),
        ("selection_background", 0, selection),
        ("selection_foreground", 0, theme.text_on(selection)),
    ];
    kitty.extend(TERMINAL.into_iter().zip(theme.terminal()).map(|(name, color)| (name, 0, color)));
    let anyrun = vec![
        ("bg-color", 0, background),
        ("fg-color", 0, text),
        ("desc-color", 0, theme.color("text_dim")),
    ];
    programs.extend([
        Program {
            name: "kitty",
            kind: Kind::File {
                place: colors("kitty/current-theme.conf", "#", kitty),
                reload: &["pkill", "-USR1", "-x", "kitty"],
                add: "",
            },
            note: "",
        },
        Program {
            name: "anyrun",
            kind: Kind::File {
                place: colors("anyrun/style.css", "/*", anyrun),
                reload: &[], // it starts fresh every time
                add: "",
            },
            note: "",
        },
    ]);

    if has_noctalia {
        let follower = |name, note, place, nudge| Program {
            name,
            kind: Kind::Follower { place, nudge },
            note,
        };
        let gtk = |path| {
            colors(
                path,
                "/*",
                vec![("window_bg_color", 0, background), ("window_fg_color", 0, text)],
            )
        };
        // The same row of 22 colors as in `accent.rs`: text is the first one, background the tenth.
        let qt = |folder: &str| {
            let list = vec![("active_colors", 9, background), ("active_colors", 0, text)];
            colors(&format!("{folder}/colors/noctalia.conf"), "#", list)
        };
        let nudge = |folder: &str| Some(config.join(format!("{folder}/{folder}.conf")));
        let reopen = "through Noctalia, open windows after reopening them";
        let wait = "through Noctalia, open windows after 3 seconds";
        programs.extend([
            // Last of all changes: Noctalia needs a second for a big picture.
            Program {
                name: "Noctalia's wallpaper",
                kind: Kind::Noctalia {
                    file: settings,
                    now: wallpaper_now,
                    set: set_wallpaper,
                    wanted: theme.wallpaper(home).map(|p| p.map(|p| p.display().to_string())),
                },
                note: "",
            },
            follower("GTK 3", reopen, gtk("gtk-3.0/noctalia.css"), None),
            follower("GTK 4", reopen, gtk("gtk-4.0/noctalia.css"), None),
            follower("Qt 6", wait, qt("qt6ct"), nudge("qt6ct")),
            follower("Qt 5", wait, qt("qt5ct"), nudge("qt5ct")),
        ]);
    }
    programs
}

/// The theme and the accent in the settings file.
fn chosen(home: &Path) -> (Theme, Color) {
    let text = files::read(&home.join("Settings/system")).unwrap_or_default();
    let settings = system_file::parse(&text, "", home);
    let theme = Theme::read(settings.value(&THEME).unwrap_or(USUAL), home);
    let accent = settings.value(&ACCENT).and_then(Color::parse);
    let accent = accent.unwrap_or(theme.color("accent"));
    (theme, accent)
}

/// The whole palette file, with the theme's colors and your accent.
pub fn palette(home: &Path) -> Kind {
    let (theme, accent) = chosen(home);
    let background = theme.color("background");
    let hover = accent.mix(background, 0.3);
    let error = theme.color("error");
    // The theme's own choice fits only its own accent.
    let on_accent = match theme.own("on_accent") {
        Some(color) if theme.own("accent") == Some(accent) => color,
        _ => theme.text_on(accent),
    };
    // Noctalia wants two more main colors. They are darker shades of the accent.
    let (second, third) = (accent.mix(BLACK, 0.13), accent.mix(BLACK, 0.27));
    let mut lines = String::new();
    for (name, color) in [
        ("Primary", accent),
        ("OnPrimary", on_accent),
        ("Secondary", second),
        ("OnSecondary", theme.text_on(second)),
        ("Tertiary", third),
        ("OnTertiary", theme.text_on(third)),
        ("Error", error),
        ("OnError", theme.text_on(error)),
        ("Surface", background),
        ("OnSurface", theme.color("text")),
        ("SurfaceVariant", theme.color("surface")),
        ("OnSurfaceVariant", theme.color("text_dim")),
        ("Outline", theme.color("border_color")),
        ("Shadow", BLACK),
        ("Hover", hover),
        ("OnHover", theme.text_on(hover)),
    ] {
        lines += &format!("    \"m{name}\": \"{color}\",\n");
    }
    let selection = theme.color("terminal_selection");
    lines += "    \"terminal\": {\n";
    for (name, color) in [
        ("foreground", theme.color("text")),
        ("background", background),
        ("selectionFg", theme.text_on(selection)),
        ("selectionBg", selection),
        ("cursorText", on_accent),
        ("cursor", accent),
    ] {
        lines += &format!("      \"{name}\": \"{color}\",\n");
    }
    let names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
    let eight = |colors: &[Color]| {
        let all = names.iter().zip(colors).map(|(name, color)| format!("\"{name}\": \"{color}\""));
        all.collect::<Vec<_>>().join(", ")
    };
    let terminal = theme.terminal();
    let (normal, bright) = terminal.split_at(8);
    lines += &format!("      \"normal\": {{ {} }},\n", eight(normal));
    lines += &format!("      \"bright\": {{ {} }}\n    }}\n", eight(bright));
    // The same in both modes, so the theme stays when you switch the mode in Noctalia.
    let text = format!("{{\n  \"dark\": {{\n{lines}  }},\n  \"light\": {{\n{lines}  }}\n}}\n");
    let path = home.join(format!(".config/noctalia/palettes/{PALETTE}.json"));
    Kind::File { place: Place::Ours(path, text), reload: RELOAD, add: "" }
}

/// Which palette Noctalia uses, and dark or light: `custom HeliOS`, a tab, `dark`.
fn scheme_now(_: &Path) -> Result<String> {
    let scheme = run(&["noctalia", "msg", "color-scheme-get"])?;
    Ok(format!("{scheme}\t{}", run(&["noctalia", "msg", "theme-mode-get"])?))
}

fn set_scheme(value: &str) -> Result<()> {
    let (scheme, mode) = value.split_once('\t').unwrap_or((value, "dark"));
    let (source, name) = scheme.split_once(' ').unwrap_or((scheme, ""));
    run(&["noctalia", "msg", "theme-mode-set", mode])?;
    run(&["noctalia", "msg", "color-scheme-set", source, name]).map(|_| ())
}

/// The picture of all screens. If they differ: `all /a.png`, a tab, `DP-3 /b.png`.
fn wallpaper_now(file: &Path) -> Result<String> {
    let usual = run(&["noctalia", "msg", "wallpaper-get"])?;
    let mut others = vec![];
    for line in files::read(file)?.lines() {
        let screen =
            line.trim().strip_prefix("[wallpaper.monitors.").and_then(|l| l.strip_suffix(']'));
        let Some(screen) = screen.map(|name| name.trim_matches('"')) else { continue };
        // An error means that this screen isn't plugged in. Its old line stays in the file.
        match run(&["noctalia", "msg", "wallpaper-get", screen]) {
            Ok(picture) if picture != usual => others.push(format!("\t{screen} {picture}")),
            _ => {}
        }
    }
    Ok(if others.is_empty() { usual } else { format!("all {usual}{}", others.concat()) })
}

fn set_wallpaper(value: &str) -> Result<()> {
    let set = |words: &[&str]| run(&[&["noctalia", "msg", "wallpaper-set"], words].concat());
    let Some(value) = value.strip_prefix("all ") else { return set(&[value]).map(|_| ()) };
    let mut entries = value.split('\t');
    set(&[entries.next().unwrap_or("")])?;
    for (screen, picture) in entries.filter_map(|entry| entry.split_once(' ')) {
        set(&[screen, picture])?;
    }
    Ok(())
}

fn now(file: &Path) -> Result<String> {
    // The file is in ~/Settings, and themes are looked up from the home folder.
    let home = file.ancestors().nth(2).unwrap_or(file);
    let settings = system_file::parse(&files::read(file)?, "", home);
    Ok(settings.value(&THEME).unwrap_or(USUAL).into())
}
