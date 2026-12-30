//! Runs the real program in an empty throwaway home folder, with stand-ins for
//! noctalia, gsettings and pkill. It never touches your own files or programs.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NIRI: &str =
    "focus-ring {\n    active-color \"#f00d2b\"\n    inactive-color \"#505050\"\n}\n";
const PALETTE: &str = "{\n \"dark\": {\n  \"mPrimary\": \"#f00d2b\",\n  \"mHover\": \"#AA010\"\n },\n \"light\": {\n  \"mPrimary\": \"#c4342b\"\n }\n}\n";
const KITTY: &str = "cursor_trail 3\ncursor #F00D2B\ncolor1 #f00d2b\n";

const ZEN: &str = ".config/zen/abc.Default (release)/chrome/userChrome.css";
const ZEN_SWITCH: &str = ".config/zen/abc.Default (release)/user.js";
const ZEN_STYLE: &str = "/* my own */\n#urlbar { color: #123456; }\n";

/// Like Noctalia's file for Qt: 21 other colors, then the accent.
fn qt_colors(accent: &str) -> String {
    format!("[ColorScheme]\nactive_colors={}{accent}\n", "#040d12, ".repeat(21))
}

const PORTALS: &str = ".config/xdg-desktop-portal/portals.conf";
const NOCTALIA: &str = ".local/state/noctalia/settings.toml";
const NOCTALIA_TEXT: &str = "[bar.default]\nfont_family = \"Old Font\"\n[clock]\nfont_family = \"Mine\"\n[shell]\nfont_family = \"Old Font\"\n";

const OBS: &str = ".config/obs-studio/themes/HeliOS.ovt";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let home = Home(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        let _ = fs::remove_dir_all(&home.0);
        home.write(".config/niri/config.kdl", NIRI);
        home.write(".config/noctalia/palettes/Theme.json", PALETTE);
        home.write(".config/kitty/current-theme.conf", KITTY);
        home.write("gnome", "red");
        home.write(
            ".config/zen/profiles.ini",
            "[Profile0]\nPath=abc.Default (release)\nDefault=1\n\n[Install1]\nDefault=abc.Default (release)\n",
        );
        home.write(OBS, include_str!("../extras/HeliOS.ovt"));
        home.write(ZEN, ZEN_STYLE);
        home.write(
            ZEN_SWITCH,
            "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);\n",
        );
        home.write(".config/qt6ct/qt6ct.conf", "[Appearance]\ncustom_palette=true\n");
        home.write(".config/qt6ct/colors/noctalia.conf", &qt_colors("#f00d2b"));
        // The stand-in for Noctalia copies the palette's color into the GTK and Qt files.
        home.program(
            "noctalia",
            "case $2 in color-scheme-get) echo custom Theme;; theme-mode-get) echo dark;; \
             config-reload) c=$(sed -n '3s/.*\"\\(#.*\\)\".*/\\1/p' $HOME/.config/noctalia/palettes/Theme.json); \
             echo \"@define-color accent_color $c;\" > $HOME/.config/gtk-4.0/noctalia.css; \
             sed -i \"s/#[0-9a-f]*$/$c/\" $HOME/.config/qt6ct/colors/noctalia.conf;; esac",
        );
        home.write(".config/gtk-4.0/noctalia.css", "@define-color accent_color #f00d2b;\n");
        home.program(
            "gsettings",
            "f=$HOME/gnome; [ $3 = accent-color ] || f=$f-$3; \
             if [ $1 = get ]; then v=$(cat \"$f\") && echo \"'$v'\"; else printf %s \"$4\" > \"$f\"; fi",
        );
        home.write("gnome-cursor-theme", "old-cursor");
        home.write("gnome-font-name", "Old Font 11");
        for theme in ["old-cursor", "new-cursor"] {
            home.write(&format!(".local/share/icons/{theme}/cursors/left_ptr"), "");
        }
        for picker in ["gtk", "gnome"] {
            let path = format!(".local/share/xdg-desktop-portal/portals/{picker}.portal");
            home.write(&path, "Interfaces=org.freedesktop.impl.portal.FileChooser;\n");
        }
        home.write(
            PORTALS,
            "[preferred]\ndefault=gnome;\norg.freedesktop.impl.portal.FileChooser=gtk\n",
        );
        home.write(NOCTALIA, NOCTALIA_TEXT);
        home.program("fc-list", "echo 'Old Font'; echo 'New Font,New Font Bold'; echo Pixel");
        home.program("systemctl", "echo $* >> $HOME/systemctl.log");
        home.program("pkill", "echo $* >> $HOME/pkill.log");
        home.program("notify-send", "echo $2 >> $HOME/notes.log");
        for tool in ["sed", "date", "cat"] {
            symlink(format!("/usr/bin/{tool}"), home.0.join("bin").join(tool)).unwrap();
        }
        home
    }

    fn program(&self, name: &str, script: &str) {
        let path = format!("bin/{name}");
        self.write(&path, &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(self.0.join(path), fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn command(&self, words: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_helios"));
        c.args(words).env_clear().env("HOME", &self.0).env("PATH", self.0.join("bin"));
        c.stdin(Stdio::null());
        c
    }

    /// Gives back the exit code and everything that was printed.
    fn helios(&self, words: &[&str]) -> (i32, String) {
        let out = self.command(words).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap(), String::from_utf8(text).unwrap())
    }

    fn everything(&self) -> Vec<String> {
        [
            "Settings/system",
            ".config/niri/config.kdl",
            ".config/noctalia/palettes/Theme.json",
            ".config/kitty/current-theme.conf",
            ".config/gtk-4.0/noctalia.css",
            ".config/qt6ct/qt6ct.conf",
            ".config/qt6ct/colors/noctalia.conf",
            ZEN,
            OBS,
            "gnome",
            "gnome-cursor-theme",
            "gnome-font-name",
            PORTALS,
            NOCTALIA,
        ]
        .map(|f| self.read(f))
        .to_vec()
    }
}

#[test]
fn set_reaches_every_program_and_undo_restores_every_byte() {
    let home = Home::new("set_undo");
    assert_eq!(home.helios(&["get", "accent"]).0, 0);
    let before = home.everything();

    let (code, text) = home.helios(&["set", "accent", "#3A8BE0"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read(".config/niri/config.kdl"), NIRI.replace("#f00d2b", "#3a8be0"));
    assert_eq!(
        home.read(".config/noctalia/palettes/Theme.json"),
        PALETTE.replace("#f00d2b", "#3a8be0")
    );
    // Only the cursor: a red in the terminal stays red.
    assert_eq!(home.read(".config/kitty/current-theme.conf"), KITTY.replace("#F00D2B", "#3a8be0"));
    assert!(home.read(".config/gtk-4.0/noctalia.css").contains("#3a8be0"));
    assert_eq!(home.read(".config/qt6ct/colors/noctalia.conf"), qt_colors("#3a8be0"));
    assert!(home.read(OBS).contains("--primary: #3a8be0;"));
    let zen = home.read(ZEN);
    assert!(
        zen.starts_with(ZEN_STYLE) && zen.contains("--zen-primary-color: #3a8be0 !important"),
        "{zen}"
    );
    assert_eq!(home.read("gnome"), "blue");
    assert!(home.read("Settings/system").contains("accent: #3a8be0"));
    assert_eq!(home.read("pkill.log"), "-USR1 -x kitty\n");
    assert_eq!(home.helios(&["why", "accent"]).0, 0);
    // The cursor isn't set in niri yet, and `check` says so.
    assert!(home.helios(&["check"]).1.contains("not set yet  niri"));

    let (code, text) = home.helios(&["undo"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.everything(), before);
    assert!(home.helios(&["undo"]).1.contains("nothing to undo"));
}

#[test]
fn open_qt_windows_are_told_by_a_new_settings_file() {
    use std::os::unix::fs::MetadataExt;
    let home = Home::new("qt_nudge");
    let number = || fs::metadata(home.0.join(".config/qt6ct/qt6ct.conf")).unwrap().ino();
    let old = number();
    home.helios(&["set", "accent", "#111111"]);
    assert_ne!(number(), old, "qt6ct only looks again when this file is replaced");
}

#[test]
fn zen_without_its_switch_is_reported_and_not_touched() {
    let home = Home::new("zen_switch");
    home.write(ZEN_SWITCH, "");
    let (code, text) = home.helios(&["set", "accent", "#111111"]);
    assert_eq!(code, 2);
    assert!(text.contains("FAILED       Zen") && text.contains("add this line there"), "{text}");
    assert_eq!(home.read(ZEN), ZEN_STYLE);
}

#[test]
fn zen_gets_its_line_once_and_undo_keeps_newer_edits() {
    let home = Home::new("zen");
    home.helios(&["set", "accent", "#111111"]);
    home.helios(&["set", "accent", "#222222"]);
    assert_eq!(home.read(ZEN).matches("--zen-primary-color").count(), 1);
    home.helios(&["undo"]);
    assert!(home.read(ZEN).contains("--zen-primary-color: #111111"));

    home.write(ZEN, &(home.read(ZEN) + "#new { }\n"));
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.read(ZEN), format!("{ZEN_STYLE}#new {{ }}\n"));
}

#[test]
fn undo_twice_goes_back_two_changes() {
    let home = Home::new("undo_twice");
    home.helios(&["set", "accent", "#111111"]);
    home.helios(&["set", "accent", "#222222"]);
    home.helios(&["undo"]);
    assert_eq!(home.helios(&["get", "accent"]).1, "#111111\n");
    home.helios(&["undo"]);
    assert_eq!(home.helios(&["get", "accent"]).1, "#f00d2b\n");
    assert!(home.helios(&["history"]).1.contains("(undone)"));
}

#[test]
fn a_color_you_chose_by_hand_is_left_alone() {
    let home = Home::new("by_hand");
    home.helios(&["get", "accent"]);
    home.write(".config/niri/config.kdl", &NIRI.replace("#f00d2b", "#00ff00"));

    let (code, text) = home.helios(&["set", "accent", "#111111"]);
    assert_eq!(code, 2);
    assert!(text.contains("left alone   niri: has #00ff00"), "{text}");
    assert!(home.read(".config/niri/config.kdl").contains("#00ff00"));
    assert!(home.read(".config/kitty/current-theme.conf").contains("cursor #111111"));

    assert_eq!(home.helios(&["apply", "--yes"]).0, 0);
    assert!(home.read(".config/niri/config.kdl").contains("#111111"));
}

#[test]
fn undo_keeps_what_you_edited_since() {
    let home = Home::new("edited_since");
    home.helios(&["set", "accent", "#111111"]);
    let edited = home.read(".config/niri/config.kdl") + "// my new line\n";
    home.write(".config/niri/config.kdl", &edited);
    home.helios(&["undo"]);
    assert_eq!(home.read(".config/niri/config.kdl"), format!("{NIRI}// my new line\n"));
}

#[test]
fn one_failing_program_does_not_stop_the_others() {
    let home = Home::new("one_fails");
    home.helios(&["get", "accent"]);
    home.write(".config/niri/config.kdl", "focus-ring {\n}\n");
    let (code, text) = home.helios(&["set", "accent", "#111111"]);
    assert_eq!(code, 2);
    assert!(text.contains("FAILED       niri"), "{text}");
    assert!(text.contains("fix:"), "{text}");
    assert!(home.read(".config/kitty/current-theme.conf").contains("cursor #111111"));
    assert_eq!(home.read("gnome"), "slate");
}

#[test]
fn a_linked_file_stays_a_link() {
    let home = Home::new("link");
    let path = home.0.join(".config/niri/config.kdl");
    fs::rename(&path, home.0.join("real.kdl")).unwrap();
    symlink(home.0.join("real.kdl"), &path).unwrap();
    home.helios(&["set", "accent", "#111111"]);
    assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
    assert!(home.read("real.kdl").contains("#111111"));
}

#[test]
fn wrong_input_changes_nothing_and_says_how_to_fix_it() {
    let home = Home::new("wrong_input");
    home.helios(&["get", "accent"]);
    let before = home.everything();
    for words in
        [&["set", "accent", "red"][..], &["set", "accent"], &["set", "acent", "#111111"], &["udno"]]
    {
        let (code, text) = home.helios(words);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("fix:"), "{text}");
    }
    assert!(home.helios(&["udno"]).1.contains("did you mean `undo`?"));
    assert_eq!(home.everything(), before);
}

#[test]
fn saving_the_file_applies_it_within_a_second_and_can_be_undone() {
    let home = Home::new("watch");
    home.helios(&["get", "accent"]);
    let before = home.everything();
    let mut watcher =
        home.command(&["watch"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(300));

    // A typo in another line must not get in the way.
    home.write("Settings/system", "[LOOK]\nfnt: x\naccent: #3a8be0\n");
    let start = Instant::now();
    while home.read("gnome") != "blue" && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let took = start.elapsed();
    std::thread::sleep(Duration::from_millis(200));
    let after = home.read(".config/niri/config.kdl");
    let undo = home.helios(&["undo"]);
    std::thread::sleep(Duration::from_millis(800)); // the watcher must not bring it back
    watcher.kill().unwrap();
    watcher.wait().unwrap();

    assert!(took < Duration::from_secs(1), "took {took:?}");
    assert_eq!(home.read("notes.log"), "Not everything was applied. See: helios check\n");
    assert!(after.contains("#3a8be0"));
    assert_eq!(undo.0, 0, "{}", undo.1);
    assert_eq!(home.everything(), before);
}

#[test]
fn the_first_file_holds_what_you_have_now() {
    let home = Home::new("first_file");
    home.write(".config/niri/config.kdl", &(NIRI.to_string() + STARTUP));
    home.helios(&["get", "accent"]);
    let file = home.read("Settings/system");
    let (_, values) = file.split_once("\n\n").unwrap();
    assert_eq!(
        values,
        "[LOOK]\naccent: #f00d2b\nfont: \"Old Font\"\nfont_size: 11\ncursor: old-cursor\n\n\
         [DEFAULTS]\nfile_picker: gtk\n\n[STARTUP]\nbar\ngame -silent run://1\n"
    );
}

const STARTUP: &str =
    "// my programs\nspawn-at-startup \"bar\"\nspawn-sh-at-startup \"game -silent run://1\"\n";

#[test]
fn the_theme_is_a_line_that_helios_apps_read_and_undo_removes_it() {
    let home = Home::new("theme");
    for theme in ["nord", "dracula"] {
        home.write(&format!("Settings/themes/{theme}"), "[THEME]\n");
    }
    home.helios(&["get", "accent"]);
    let before = home.everything();
    assert!(!before[0].contains("[THEME]"), "nobody has chosen one yet");
    let (code, text) = home.helios(&["set", "theme", "nord"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("theme: catppuccin_mocha -> nord"), "{text}");
    assert!(text.contains("changed      HeliOS apps"), "{text}");
    assert!(home.read("Settings/system").ends_with("[THEME]\ntheme: nord\n"));
    let (_, text) = home.helios(&["check"]);
    assert!(text.contains("theme: nord\n  follows      HeliOS apps"), "{text}");
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), before);
    // Written by hand, and a name that doesn't exist.
    home.write("Settings/system", &format!("{}\n[THEME]\ntheme: dracula // dark\n", before[0]));
    assert!(home.helios(&["apply"]).1.contains("theme: catppuccin_mocha -> dracula"));
    assert!(home.helios(&["set", "theme", "nrod"]).1.contains("did you mean `nord`?"));
    assert!(home.read("Settings/system").contains("theme: dracula // dark"));
}

#[test]
fn a_theme_brings_its_accent_to_every_program_and_one_undo_takes_both_back() {
    let home = Home::new("theme-accent");
    home.write("Settings/themes/mocha", "[THEME]\naccent: #CBA6F7 // mauve\n");
    home.write(
        "Settings/themes/child",
        "[THEME]\ninherit: system/mocha\n[PARTS]\nbutton {\naccent: #111111\n}\n",
    );
    home.write(
        "Settings/themes/named",
        "[VARIABLES]\nsky: #89dceb\n[THEME]\nlink: $sky\naccent: $link\n",
    );
    home.write("Settings/themes/circle", "[THEME]\ninherit: system/circle\n");
    home.helios(&["get", "accent"]);
    let before = home.everything();

    let (code, text) = home.helios(&["set", "theme", "mocha"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("accent: #f00d2b -> #cba6f7"), "{text}");
    assert!(home.read(".config/niri/config.kdl").contains("active-color \"#cba6f7\""));
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#cba6f7");
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), before);

    // From the theme it inherits, through names, and choosing the same theme again.
    home.helios(&["set", "theme", "child"]);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#cba6f7");
    home.helios(&["set", "accent", "#3a8be0"]);
    home.helios(&["set", "theme", "child"]);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#cba6f7");
    home.helios(&["set", "theme", "named"]);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#89dceb");
    // Without an accent of its own, yours stays.
    assert_eq!(home.helios(&["set", "theme", "circle"]).0, 0);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#89dceb");

    // The same when you edit the file, but an accent from the same save wins.
    let file = home.read("Settings/system");
    home.write("Settings/system", &file.replace("circle", "mocha"));
    assert_eq!(home.helios(&["apply"]).0, 0);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#cba6f7");
    let file = home.read("Settings/system");
    home.write("Settings/system", &file.replace("mocha", "named").replace("#cba6f7", "#3a8be0"));
    assert_eq!(home.helios(&["apply"]).0, 0);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#3a8be0");
    // Applying again changes nothing.
    assert_eq!(home.helios(&["apply"]).0, 0);
    assert_eq!(home.helios(&["get", "accent"]).1.trim(), "#3a8be0");
}

#[test]
fn the_cursor_reaches_gnome_and_niri_and_undo_restores_every_byte() {
    let home = Home::new("cursor");
    home.helios(&["get", "accent"]);
    let before = home.everything();
    let (code, text) = home.helios(&["set", "cursor", "new-cursor"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read("gnome-cursor-theme"), "new-cursor");
    let niri = home.read(".config/niri/config.kdl");
    assert!(niri.starts_with(NIRI) && niri.contains("xcursor-theme \"new-cursor\""), "{niri}");
    home.helios(&["set", "cursor", "old-cursor"]);
    assert_eq!(home.read(".config/niri/config.kdl").matches("xcursor-theme").count(), 1);
    home.helios(&["undo"]);
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), before);
    assert!(home.helios(&["set", "cursor", "new-cursr"]).1.contains("did you mean `new-cursor`?"));
}

#[test]
fn a_font_keeps_its_size_and_a_bar_font_you_chose_stays() {
    let home = Home::new("font");
    let noctalia = NOCTALIA_TEXT.replacen("Old Font", "Pixel", 1);
    home.write(NOCTALIA, &noctalia);
    home.helios(&["get", "accent"]);
    let before = home.everything();
    let (code, text) = home.helios(&["set", "font", "New", "Font"]);
    assert_eq!(code, 2, "the bar has a font of its own: {text}");
    assert_eq!(home.read("gnome-font-name"), "New Font 11");
    assert!(text.contains("left alone   Noctalia's bar: has Pixel"), "{text}");
    assert_eq!(home.read(NOCTALIA), noctalia.replace("Old Font", "New Font"));
    assert!(home.read("Settings/system").contains("font: \"New Font\""));
    assert_eq!(home.helios(&["set", "font_size", "12.5"]).0, 0);
    assert_eq!(home.read("gnome-font-name"), "New Font 12.5");
    home.helios(&["undo"]);
    home.helios(&["undo"]);
    assert_eq!(home.everything(), before);
    assert!(home.helios(&["set", "font", "Nope"]).1.contains("isn't installed"));
}

#[test]
fn the_file_picker_changes_and_its_service_restarts() {
    let home = Home::new("picker");
    home.helios(&["get", "accent"]);
    let before = home.everything();
    assert_eq!(home.helios(&["set", "file_picker", "gnome"]).0, 0);
    assert!(
        home.read(PORTALS)
            .ends_with("default=gnome;\norg.freedesktop.impl.portal.FileChooser=gnome\n")
    );
    assert!(home.read("systemctl.log").contains("xdg-desktop-portal.service"));
    home.helios(&["undo"]);
    assert_eq!(home.everything(), before);
}

#[test]
fn one_save_changes_several_settings_and_one_undo_takes_them_back() {
    let home = Home::new("several");
    home.write(".config/niri/config.kdl", &(NIRI.to_string() + STARTUP));
    home.helios(&["get", "accent"]);
    let before = home.everything();
    // All three change niri's file.
    home.write(
        "Settings/system",
        "[LOOK]\naccent: #3a8be0\ncursor: new-cursor\n[STARTUP]\nkitty\ngame -silent run://1\nhelios watch\n",
    );
    let (code, text) = home.helios(&["apply"]);
    assert_eq!(code, 0, "{text}");
    let niri = home.read(".config/niri/config.kdl");
    assert!(niri.contains("active-color \"#3a8be0\"") && niri.contains("new-cursor"), "{niri}");
    assert!(
        niri.contains(
            "// my programs\nspawn-at-startup \"kitty\"\nspawn-sh-at-startup \"game -silent run://1\"\n\
             spawn-at-startup \"helios\" \"watch\"\n"
        ),
        "{niri}"
    );
    assert_eq!(home.helios(&["check"]).0, 0);
    assert_eq!(home.helios(&["get", "startup"]).1, "kitty\ngame -silent run://1\nhelios watch\n");
    assert!(home.helios(&["why", "cursor"]).1.contains("before it was old-cursor"));

    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), before);
}

#[test]
fn a_setting_without_a_line_is_left_alone() {
    let home = Home::new("no_line");
    home.write("Settings/system", "[LOOK]\naccent: #f00d2b\n[STARTUP]\n");
    home.write(".config/niri/config.kdl", &(NIRI.to_string() + STARTUP));
    let niri = home.read(".config/niri/config.kdl");
    assert_eq!(home.helios(&["apply"]).0, 0);
    assert_eq!(home.read(".config/niri/config.kdl"), niri);
    assert_eq!(home.read("gnome-cursor-theme"), "old-cursor");
    let (code, text) = home.helios(&["get", "cursor"]);
    assert_eq!(code, 1);
    assert!(text.contains("helios set cursor 'old-cursor'"), "{text}");
}

#[test]
fn a_change_from_before_the_other_settings_can_still_be_undone() {
    let home = Home::new("old_history");
    home.helios(&["set", "accent", "#111111"]);
    let info = ".local/state/helios/history/0001/info";
    assert_eq!(
        home.read(info).lines().skip(1).collect::<Vec<_>>().join(" "),
        "helios set accent #f00d2b #111111"
    );
    home.write(info, "2026-12-27 22:00\nhelios set\n#f00d2b\n#111111\n");
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.read(".config/niri/config.kdl"), NIRI);
}

/// Every file in the home folder with its bytes, and every folder.
fn all_files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = vec![];
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(all_files(&path));
            all.push((path, vec![]));
        } else {
            all.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    all.sort();
    all
}

/// The names of the settings in what `helios find` printed.
fn found(home: &Home, words: &[&str]) -> Vec<String> {
    let (code, text) = home.helios(&[&["find"], words].concat());
    assert_eq!(code, 0, "{words:?}: {text}");
    let headers = text.lines().filter(|l| !l.starts_with(' '));
    headers.filter_map(|l| Some(l.split_once(": ")?.0.to_string())).collect()
}

const FIND: &str = "[VARIABLES]\nmine: #F00D2B\n[LOOK]\naccent: $mine\nfont: \"Old Font\"\n\
                    font_size: 11\ncursor: old-cursor\n[DEFAULTS]\nfile_picker: gtk\n\
                    [STARTUP]\nzen-browser\ngame -silent run://1\n";

#[test]
fn find_knows_names_values_variables_colors_programs_and_everyday_words() {
    let home = Home::new("find");
    home.write("Settings/system", FIND);
    for (words, settings) in [
        (&["accent"][..], &["accent"][..]),
        (&["file", "picker"], &["file_picker"]),
        (&["file_picker"], &["file_picker"]),
        (&["font"], &["font", "font_size"]),
        (&["font size"], &["font_size"]),
        (&["old"], &["font", "cursor"]),
        (&["#f00d2b"], &["accent"]),
        (&["mine"], &["accent"]),
        (&["$mine"], &["accent"]),
        (&["Red"], &["accent"]),
        (&["obs"], &["accent"]),
        (&["zen"], &["accent", "startup"]),
        (&["mouse"], &["cursor"]),
        (&["the", "text", "is", "too", "small"], &["font_size"]),
    ] {
        assert_eq!(found(&home, words), settings, "{words:?}");
    }
    assert_eq!(
        home.helios(&["find", "red"]),
        (0, "accent: #f00d2b\n  looks        red\n".to_string())
    );
    assert_eq!(
        home.helios(&["find", "zen"]).1,
        "accent: #f00d2b\n  followed by  Zen (after you restart it)\n\
         startup: zen-browser, game -silent run://1\n  is set to    zen-browser\n"
    );
    home.write("Settings/system", &FIND.replace("mine", "red"));
    assert!(home.helios(&["find", "red"]).1.contains("  uses         $red\n"));
}

#[test]
fn find_says_so_when_nothing_fits() {
    let home = Home::new("find_nothing");
    home.write("Settings/system", &FIND.replace("#F00D2B", "#3a8be0"));
    assert_eq!(found(&home, &["blue"]), ["accent"]);
    for (words, says) in [
        (&["find", "red"][..], "these exist: accent, font"),
        (&["find", "acent"], "did you mean `accent`?"),
        (&["find"], "helios find mouse"),
        (&["find", "#"], "helios find mouse"),
    ] {
        let (code, text) = home.helios(words);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("fix:") && text.contains(says), "{text}");
    }
}

#[test]
fn find_names_programs_that_are_not_set_up() {
    let home = Home::new("find_not_set_up");
    home.write("Settings/system", FIND);
    home.write(ZEN_SWITCH, "");
    fs::remove_file(home.0.join(OBS)).unwrap();
    assert!(home.helios(&["find", "zen"]).1.contains("not set up   Zen (see helios why accent)"));
    assert!(home.helios(&["find", "obs"]).1.contains("not set up   OBS (see README)"));
}

#[test]
fn find_works_with_a_bad_line_and_missing_files() {
    let home = Home::new("find_broken");
    home.write("Settings/system", "[LOOK]\naccent: rde\nfont_size: 11\n");
    let (code, text) = home.helios(&["find", "red"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("line 2") && text.contains("accent: #f00d2b\n"), "{text}");
    assert!(text.contains("  not set yet  ~/Settings/system has no usable line"), "{text}");
    fs::remove_dir_all(home.0.join(".config")).unwrap();
    fs::remove_dir_all(home.0.join("bin")).unwrap();
    fs::remove_dir_all(home.0.join("Settings")).unwrap();
    let (code, text) = home.helios(&["find", "color"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("accent: unknown\n  about        color\n"), "{text}");
}

#[test]
fn find_changes_nothing() {
    let home = Home::new("find_changes_nothing");
    // Once without a settings file, which other commands would write now.
    for file in [None, Some(FIND), Some("[LOOK]\naccent: rde\n")] {
        if let Some(text) = file {
            home.write("Settings/system", text);
        }
        let before = all_files(&home.0);
        for words in [&["find", "red"][..], &["find", "mouse"], &["find", "wifi"], &["find"]] {
            home.helios(words);
        }
        assert!(all_files(&home.0) == before, "{file:?}");
    }
}

#[test]
fn check_does_not_report_success_when_a_line_was_skipped() {
    let home = Home::new("check_bad_line");
    home.write("Settings/system", "[LOOK]\naccent: #f00d2b\n");
    home.helios(&["apply"]);
    assert_eq!(home.helios(&["check"]).0, 0);

    home.write("Settings/system", "[LOOK]\naccent: #f00d2b\nfont_size: huge\n");
    let (code, text) = home.helios(&["check"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("line 3") && text.contains("follows      niri"), "{text}");
    // Every program is in line, so `helios apply` wouldn't help.
    assert!(!text.contains("helios apply"), "{text}");
}

#[test]
fn apply_does_not_report_success_when_a_line_was_skipped() {
    let home = Home::new("apply_bad_line");
    home.write("Settings/system", "[LOOK]\naccent: #3a8be0\nfont_size: huge\n");
    let (code, text) = home.helios(&["apply"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("line 3"), "{text}");
    assert_eq!(home.read("gnome"), "blue", "the good line still counts");

    // Also when no good line is left.
    home.write("Settings/system", "[LOOK]\nfont_size: huge\n");
    assert_eq!(home.helios(&["apply"]).0, 2);
}

/// Like `helios`, but with a person who types `answers` into a terminal.
fn typed(home: &Home, words: &str, answers: &str) -> String {
    let mut c = Command::new("/usr/bin/script");
    c.args(["-qec", &format!("'{}' {words}", env!("CARGO_BIN_EXE_helios")), "/dev/null"]);
    c.env_clear().env("HOME", &home.0).env("PATH", home.0.join("bin")).env("SHELL", "/bin/sh");
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(answers.as_bytes()).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn the_first_start_asks_which_value_is_right() {
    // The answer, and the accent that must then stand in the file.
    for (answer, accent) in [("2\n", "#00ff00"), ("\n", "#f00d2b"), ("7\nx\n2\n", "#00ff00")] {
        let home = Home::new("first_disagree");
        home.write(".config/niri/config.kdl", &NIRI.replace("#f00d2b", "#00ff00"));
        let before = all_files(&home.0.join(".config"));
        let text = typed(&home, "get accent", answer);
        assert!(text.contains("Your programs disagree about accent"), "{text}");
        assert!(text.contains("2  #00ff00  niri"), "{text}");
        assert!(home.read("Settings/system").contains(&format!("accent: {accent}\n")), "{text}");
        assert!(all_files(&home.0.join(".config")) == before, "it changed a program");
        // Only the first start asks.
        assert!(!typed(&home, "get accent", "").contains("disagree"));
    }
}

#[test]
fn the_first_start_without_a_person_says_what_it_took() {
    let home = Home::new("first_nobody");
    home.write(".config/niri/config.kdl", &NIRI.replace("#f00d2b", "#00ff00"));
    let (code, text) = home.helios(&["get", "accent"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("2  #00ff00  niri") && text.contains("took #f00d2b"), "{text}");
    assert!(home.read("Settings/system").contains("accent: #f00d2b\n"));
}
