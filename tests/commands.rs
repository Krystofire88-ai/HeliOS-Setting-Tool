//! Runs the real program in an empty throwaway home folder, with stand-ins for
//! noctalia, gsettings and pkill. It never touches your own files or programs.

use std::fs;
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
            "if [ $1 = get ]; then echo \"'$(cat $HOME/gnome)'\"; else printf %s $4 > $HOME/gnome; fi",
        );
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
    assert_eq!(home.helios(&["check"]).0, 0);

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
    assert!(after.contains("#3a8be0"));
    assert_eq!(undo.0, 0, "{}", undo.1);
    assert_eq!(home.everything(), before);
}
