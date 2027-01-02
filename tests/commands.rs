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
const PALETTE: &str = "{\n \"dark\": {\n  \"mPrimary\": \"#f00d2b\",\n  \"mSurface\": \"#040d12\",\n  \"mOnSurface\": \"#cccddd\",\n  \"mHover\": \"#AA010\"\n },\n \"light\": {\n  \"mPrimary\": \"#c4342b\"\n }\n}\n";
const KITTY: &str = "# mine\nforeground #cccddd\nbackground #040D12\nselection_foreground #0d1117\nselection_background #58a6ff\ncursor_trail 3\ncursor #F00D2B\nbackground_opacity 0.6\ntab_bar_background #010409\ncolor0 #484f58\ncolor1 #f00d2b\ncolor2 #3fb950\ncolor3 #d29922\ncolor4 #58a6ff\ncolor5 #bc8cff\ncolor6 #39c5cf\ncolor7 #b1bac4\ncolor8 #6e7681\ncolor9 #f4444C\ncolor10 #56d364\ncolor11 #e3b341\ncolor12 #79c0ff\ncolor13 #d2a8ff\ncolor14 #56d4dd\ncolor15 #ffffff\n";
const ANYRUN: &str = "@define-color accent #f00d2b;\n@define-color bg-color #040d12;\n@define-color fg-color #cccddd;\n@define-color desc-color #bbbccc;\nbox { color: @fg-color; }\n";

const ZEN: &str = ".config/zen/abc.Default (release)/chrome/userChrome.css";
const ZEN_SWITCH: &str = ".config/zen/abc.Default (release)/user.js";
const ZEN_STYLE: &str = "/* my own */\n#urlbar { color: #123456; }\n";

/// Like Noctalia's file for Qt: the text, 20 other colors, of which we look at the background,
/// then the accent.
fn qt_colors(accent: &str) -> String {
    format!("[ColorScheme]\nactive_colors=#cccddd, {}{accent}\n", "#040d12, ".repeat(20))
}

/// Like Noctalia's files for GTK.
fn gtk_colors(accent: &str) -> String {
    format!(
        "@define-color accent_color {accent};\n@define-color window_bg_color #040d12;\n\
         @define-color window_fg_color #cccddd;\n"
    )
}

const PORTALS: &str = ".config/xdg-desktop-portal/portals.conf";
const NOCTALIA: &str = ".local/state/noctalia/settings.toml";
const NOCTALIA_TEXT: &str = "[bar.default]\nfont_family = \"Old Font\"\n[clock]\nfont_family = \"Mine\"\n[shell]\nfont_family = \"Old Font\"\n[theme]\ncustom_palette = \"Theme\"\nmode = \"dark\"\nsource = \"custom\"\n[wallpaper.default]\npath = \"/old.png\"\n[wallpaper.monitors.DP-3]\npath = \"/old.png\"\n";

/// The stand-in for Noctalia. Like the real one, 5.8.0, it
/// - writes what it is told into its settings, and reads them again on `config-reload`,
/// - but ignores a file that is the same as the one it wrote last,
/// - writes the palette's colors into the GTK and Qt files,
/// - refuses a picture that isn't there.
const NOCTALIA_PROGRAM: &str = r#"
settings=$HOME/.local/state/noctalia/settings.toml; memory=$HOME/noctalia
value() { sed -n "/^\[$2\]/,/^path\|^source/ s/^$3 = \"\(.*\)\"/\1/p" $1; }
wrote() { cat $memory > $settings; cat $memory > $memory-last; }
spread() {
    palette=$HOME/.config/noctalia/palettes/$(value $memory theme custom_palette).json
    color() { sed -n "/\"$(value $memory theme mode)\"/,\$ { /\"$1\"/ { s/.*\"\(#.*\)\".*/\1/p; q } }" $palette; }
    accent=$(color mPrimary); back=$(color mSurface); text=$(color mOnSurface)
    for gtk in 3 4; do
        echo "@define-color accent_color $accent;
@define-color window_bg_color $back;
@define-color window_fg_color $text;" > $HOME/.config/gtk-$gtk.0/noctalia.css
    done
    row="$text, "; for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do row="$row$back, "; done
    echo "[ColorScheme]
active_colors=$row$accent" > $HOME/.config/qt6ct/colors/noctalia.conf
}
case $2 in
    color-scheme-get) echo $(value $memory theme source) $(value $memory theme custom_palette);;
    theme-mode-get) value $memory theme mode;;
    wallpaper-get) value $memory wallpaper.${3:+monitors.}${3:-default} path;;
    color-scheme-set) sed -i "s/^source = .*/source = \"$3\"/; s/^custom_palette = .*/custom_palette = \"$4\"/" $memory; wrote; spread;;
    theme-mode-set) sed -i "s/^mode = .*/mode = \"$3\"/" $memory; wrote; spread;;
    wallpaper-set) for picture; do :; done
        [ -f "$picture" ] || { echo "error: path does not exist or is not a regular file" >&2; exit 1; }
        from='^'; [ $# = 3 ] || from="^\[wallpaper.monitors.$3\]"
        sed -i "/$from/,\$ s|^path = .*|path = \"$picture\"|" $memory; wrote;;
    config-reload) [ "$(cat $settings; echo .)" = "$(cat $memory-last 2>/dev/null; echo .)" ] || cat $settings > $memory; spread;;
esac"#;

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
        home.program("noctalia", NOCTALIA_PROGRAM);
        for gtk in ["gtk-3.0", "gtk-4.0"] {
            home.write(&format!(".config/{gtk}/noctalia.css"), &gtk_colors("#f00d2b"));
        }
        home.write(".config/anyrun/style.css", ANYRUN);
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
        home.write("noctalia", NOCTALIA_TEXT);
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

    /// Like a choice you make in Noctalia itself.
    fn in_noctalia(&self, words: &str) {
        let mut c = Command::new(self.0.join("bin/noctalia"));
        c.arg("msg").args(words.split(' '));
        c.env("HOME", &self.0).env("PATH", self.0.join("bin"));
        assert!(c.status().unwrap().success());
    }

    fn everything(&self) -> Vec<String> {
        [
            "Settings/system",
            ".config/niri/config.kdl",
            ".config/noctalia/palettes/Theme.json",
            ".config/kitty/current-theme.conf",
            ".config/anyrun/style.css",
            ".config/gtk-3.0/noctalia.css",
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
         [SOUND]\nsounds: on\nsound_volume: 50\n\n[DEFAULTS]\nfile_picker: gtk\n\n[STARTUP]\nbar\ngame -silent run://1\n"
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
    assert!(home.helios(&["check"]).1.contains("  not installed  kitty, game, helios\n"));
    for program in ["kitty", "game", "helios"] {
        home.program(program, "");
    }
    assert_eq!(home.helios(&["check"]).0, 0);
    assert_eq!(home.helios(&["get", "startup"]).1, "kitty\ngame -silent run://1\nhelios watch\n");
    assert!(home.helios(&["why", "cursor"]).1.contains("before it was old-cursor"));

    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), before);
}

#[test]
fn startup_apps_get_a_workspace_and_undo_restores_every_byte() {
    let home = Home::new("workspaces");
    home.write(".config/niri/config.kdl", &(NIRI.to_string() + STARTUP));
    home.helios(&["get", "accent"]);
    let before = home.everything();
    let file = "[LOOK]\naccent: #f00d2b\n[STARTUP]\nworkspace 2 {amp}\nbar\nworkspace 1 { kitty, game -x \"a b\" }\n";
    home.write("Settings/system", file);
    let (code, text) = home.helios(&["apply"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read("Settings/system"), file);
    let lines = "// my programs\nspawn-at-startup \"bar\"\nspawn-at-startup \"helios\" \"startup\" \
                 \"workspace 2 { amp }\" \"workspace 1 { kitty, game -x \\\"a b\\\" }\"\n";
    assert_eq!(home.read(".config/niri/config.kdl"), NIRI.to_string() + lines);

    for program in ["bar", "amp", "game"] {
        home.program(program, "");
    }
    let (code, text) = home.helios(&["check"]);
    assert_eq!(code, 2);
    assert!(text.contains("  follows      niri") && text.contains("  not installed  kitty\n"));
    assert!(!text.contains("helios apply"), "{text}");

    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), before);
}

#[test]
fn check_raises_no_false_alarm_about_startup() {
    let home = Home::new("startup_check");
    home.program("kitty", "");
    let line = "spawn-at-startup \"helios\" \"startup\" \"workspace 1 {kitty}\"\n";
    let niri = NIRI.to_string() + line + "spawn-sh-at-startup \"cd /tmp && exec kitty\"\n";
    home.write(".config/niri/config.kdl", &niri);
    home.write("Settings/system", "[STARTUP]\nworkspace\t1 { kitty }\ncd /tmp && exec kitty\n");
    let (code, text) = home.helios(&["check"]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_workspace_line_with_a_mistake_changes_nothing_at_startup() {
    let home = Home::new("workspace_mistake");
    let niri = NIRI.to_string() + STARTUP;
    home.write(".config/niri/config.kdl", &niri);
    for line in
        ["workspace 1 kitty", "workspace one { kitty }", "workspace 0 { a }", "workspace 1 { }"]
    {
        home.write(
            "Settings/system",
            &format!("[LOOK]\naccent: #f00d2b\n[STARTUP]\nbar\n{line}\n"),
        );
        let (code, text) = home.helios(&["apply"]);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains(&format!("`{line}`")), "{text}");
        assert!(text.contains("system, line 5"), "{text}");
        assert_eq!(home.read(".config/niri/config.kdl"), niri);
    }
}

#[test]
fn startup_starts_the_apps_and_stops_after_the_last_window() {
    let home = Home::new("startup");
    home.write(
        "opened",
        r#"[{"id":1,"title":"{\"id\":9,\"app_id\":\"kitty\"","app_id":"org.amp.Amp","pid":1,"workspace_id":7,"is_focused":false,"is_floating":false,"layout":{"pos_in_scrolling_layout":[1,1]}},{"id":2,"title":"x","app_id":"kitty","pid":1,"workspace_id":7,"is_focused":true,"is_floating":false,"layout":{"pos_in_scrolling_layout":[2,1]}}]"#,
    );
    // The stand-in for niri: amp's window is there as soon as kitty was started, on the wrong side.
    home.program(
        "niri",
        r#"echo "$*" >> $HOME/niri.log
case "$*" in
    *workspaces) echo '[{"id":7,"idx":1,"name":null}]';;
    *windows) cat $HOME/windows 2>/dev/null || echo '[]';;
    *kitty) cat $HOME/opened > $HOME/windows;;
esac"#,
    );
    let start = Instant::now();
    let (code, text) = home.helios(&["startup", "workspace 1 { amp -x, kitty }"]);
    assert_eq!(code, 0, "{text}");
    assert!(start.elapsed() < Duration::from_secs(5));
    let actions = |home: &Home| {
        let log = home.read("niri.log");
        log.lines().filter(|l| l.contains("action")).map(str::to_string).collect::<Vec<_>>()
    };
    // Both are where they belong, so they are only started.
    let started = ["msg action spawn-sh -- amp -x", "msg action spawn-sh -- kitty"];
    assert_eq!(actions(&home), started);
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

/// A dark theme, a light one, and krystofire's own, whose colors the programs have before.
fn write_themes(home: &Home) {
    home.write(
        "Settings/themes/mocha",
        "[THEME]\nbackground: #1e1e2e\nsurface: #313244\ntext: #cdd6f4\ntext_dim: #a6adc8\naccent: #cba6f7\n\
         selection: #585b70\nlink: #89b4fa\nsuccess: #a6e3a1\nwarning: #f9e2af\nerror: #f38ba8\ninfo: #89dceb\n",
    );
    home.write(
        "Settings/themes/latte",
        "[THEME]\nbackground: #eff1f5\ntext: #4c4f69\naccent: #8839ef\nerror: #d20f39\n",
    );
    home.write(
        "Settings/themes/my_red",
        "[THEME]\nbackground: #040d12\nsurface: #3a1616\ntext: #cccddd\ntext_dim: #b1bac4\naccent: #f00d2b\n\
         link: #58a6ff\nsuccess: #3fb950\nwarning: #d29922\nerror: #faaaac\ninfo: #39c5cf\nborder_color: #6e4a4a\n",
    );
}

const HELIOS_PALETTE: &str = ".config/noctalia/palettes/HeliOS.json";

#[test]
fn a_theme_reaches_every_program_and_undo_restores_every_byte() {
    for (theme, background, text, accent, on_accent, mode) in [
        ("mocha", "#1e1e2e", "#cdd6f4", "#cba6f7", "#1e1e2e", "dark"),
        ("latte", "#eff1f5", "#4c4f69", "#8839ef", "#eff1f5", "light"),
        ("my_red", "#040d12", "#cccddd", "#f00d2b", "#ffffff", "dark"),
    ] {
        let home = Home::new(&format!("theme_{theme}"));
        write_themes(&home);
        home.helios(&["get", "accent"]);
        let before = all_files(&home.0.join(".config"));
        let others = home.everything();

        let (code, said) = home.helios(&["set", "theme", theme]);
        assert_eq!(code, 0, "{said}");
        let palette = home.read(HELIOS_PALETTE);
        for (name, color) in [
            ("mPrimary", accent),
            ("mOnPrimary", on_accent),
            ("mSurface", background),
            ("mOnSurface", text),
        ] {
            assert_eq!(palette.matches(&format!("\"{name}\": \"{color}\"")).count(), 2, "{name}");
        }
        assert_eq!(home.read(".config/noctalia/palettes/Theme.json"), PALETTE, "yours stays");
        let noctalia = home.read(NOCTALIA);
        assert!(noctalia.contains("custom_palette = \"HeliOS\""), "{noctalia}");
        assert!(noctalia.contains(&format!("mode = \"{mode}\"")), "{noctalia}");
        for gtk in ["gtk-3.0", "gtk-4.0"] {
            let gtk = home.read(&format!(".config/{gtk}/noctalia.css"));
            assert!(
                gtk.contains(background) && gtk.contains(text) && gtk.contains(accent),
                "{gtk}"
            );
        }
        assert!(home.read(".config/qt6ct/colors/noctalia.conf").contains(background));

        let kitty = home.read(".config/kitty/current-theme.conf");
        for line in [
            &format!("\nbackground {background}\n"),
            &format!("\nforeground {text}\n"),
            &format!("\ncursor {accent}\n"),
            "# mine\n",
            "\nbackground_opacity 0.6\n",
            "\ntab_bar_background #010409\n",
        ] {
            assert!(kitty.to_lowercase().contains(line), "{line}: {kitty}");
        }
        let anyrun = home.read(".config/anyrun/style.css");
        assert!(anyrun.contains(&format!("bg-color {background};")), "{anyrun}");
        assert!(anyrun.contains(&format!("accent {accent};")), "{anyrun}");

        assert_eq!(home.helios(&["undo"]).0, 0);
        assert!(all_files(&home.0.join(".config")) == before, "{theme}");
        assert_eq!(home.everything(), others, "{theme}");
    }
}

#[test]
fn undo_goes_back_theme_by_theme_and_check_agrees() {
    let home = Home::new("theme_twice");
    write_themes(&home);
    home.helios(&["get", "accent"]);
    let first = home.everything();
    home.helios(&["set", "theme", "mocha"]);
    let mocha = (home.everything(), home.read(HELIOS_PALETTE));
    home.helios(&["set", "accent", "#ffffff"]);
    // The palette is worked out again, so that text on a white accent is dark.
    assert!(home.read(HELIOS_PALETTE).contains("\"mOnPrimary\": \"#1e1e2e\""));
    assert_eq!(home.read(".config/noctalia/palettes/Theme.json"), PALETTE);
    let (code, text) = home.helios(&["set", "theme", "latte"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = home.helios(&["check"]);
    let theme = text.split("theme: latte").nth(1).unwrap();
    assert!(!theme.contains("has its own"), "{text}");

    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!((home.everything(), home.read(HELIOS_PALETTE)), mocha);
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.everything(), first);
    assert!(!home.0.join(HELIOS_PALETTE).exists());
}

#[test]
fn an_accent_written_with_a_new_theme_does_not_go_into_your_palette() {
    let home = Home::new("theme_and_accent");
    write_themes(&home);
    home.helios(&["get", "accent"]);
    home.write("Settings/system", "[LOOK]\naccent: #3a8be0\n[THEME]\ntheme: mocha\n");
    let (code, text) = home.helios(&["apply"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read(".config/noctalia/palettes/Theme.json"), PALETTE);
    assert!(home.read(HELIOS_PALETTE).contains("\"mPrimary\": \"#3a8be0\""));
}

#[test]
fn a_color_or_palette_chosen_by_hand_since_the_last_theme_is_left_alone() {
    let home = Home::new("theme_by_hand");
    write_themes(&home);
    home.helios(&["set", "theme", "mocha"]);
    let kitty = home.read(".config/kitty/current-theme.conf");
    home.write(".config/kitty/current-theme.conf", &kitty.replace("#1e1e2e", "#111111"));
    let (code, text) = home.helios(&["set", "theme", "latte"]);
    assert_eq!(code, 2, "{text}");
    // Only the color that differs is named, not all twenty.
    let line = "left alone   kitty: has background #111111, helios expected background #1e1e2e\n";
    assert!(text.contains(line), "{text}");

    // Undo keeps a palette you chose in Noctalia, and then nothing of yours is lost.
    home.in_noctalia("color-scheme-set custom Theme");
    let (code, text) = home.helios(&["undo"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("Noctalia: was changed to custom Theme"), "{text}");
}

#[test]
fn a_theme_brings_its_wallpaper_and_one_undo_takes_both_back() {
    let home = Home::new("wallpaper");
    write_themes(&home);
    for picture in
        ["Pictures/one.png", "Pictures/red/b.png", "Pictures/red/a.JPG", "Pictures/red/0.txt"]
    {
        home.write(picture, "");
    }
    fs::create_dir_all(home.0.join("Pictures/empty")).unwrap();
    home.helios(&["get", "accent"]);
    let before = home.everything();
    let picture = |path: &str| home.0.join(path).display().to_string();

    for (written, shown) in [
        ("~/Pictures/one.png // my render", picture("Pictures/one.png")),
        ("~/Pictures/red", picture("Pictures/red/a.JPG")),
    ] {
        home.write(
            "Settings/themes/art",
            &format!("[THEME]\ninherit: system/mocha\nwallpaper: {written}\n"),
        );
        let (code, text) = home.helios(&["set", "theme", "art"]);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("changed      Noctalia's wallpaper"), "{text}");
        assert_eq!(home.read(NOCTALIA).matches(&format!("path = \"{shown}\"")).count(), 2);
        // The old theme says nothing about a wallpaper, and undo still brings it back.
        assert_eq!(home.helios(&["undo"]).0, 0);
        assert_eq!(home.everything(), before);
    }

    // A wrong one: the colors still change, and the message names the path.
    for (written, why) in [
        ("~/Pictures/gone.png", "it isn't there"),
        ("~/Pictures/empty", "no picture in it"),
        ("~/Pictures/red/0.txt", "isn't a picture"),
        ("red.png", "doesn't start with"),
    ] {
        home.write(
            "Settings/themes/art",
            &format!("[THEME]\ninherit: system/mocha\nwallpaper: {written}\n"),
        );
        let (code, text) = home.helios(&["set", "theme", "art"]);
        assert_eq!(code, 2, "{text}");
        let name = written.rsplit('/').next().unwrap();
        assert!(text.contains("FAILED       Noctalia's wallpaper"), "{text}");
        assert!(text.contains(why) && text.contains(name), "{text}");
        assert!(home.read(".config/kitty/current-theme.conf").contains("background #1e1e2e"));
        assert_eq!(home.read(NOCTALIA).matches("/old.png").count(), 2);
        assert_eq!(home.helios(&["undo"]).0, 0);
        assert_eq!(home.everything(), before);
    }

    // Without the line, the wallpaper isn't even mentioned.
    assert!(!home.helios(&["set", "theme", "mocha"]).1.contains("wallpaper"));
}

fn home_with_themes(name: &str) -> Home {
    let home = Home::new(name);
    write_themes(&home);
    home.helios(&["get", "accent"]);
    home
}

const YOUR_PALETTE: &str = ".config/noctalia/palettes/Theme.json";

#[test]
fn a_theme_never_writes_into_your_palette_if_noctalia_refuses_to_switch() {
    // Noctalia refuses to switch.
    let home = home_with_themes("theme_refused");
    let refuses =
        NOCTALIA_PROGRAM.replace("color-scheme-set)", "color-scheme-set) echo no >&2; exit 1;");
    home.program("noctalia", &refuses);
    let (code, text) = home.helios(&["set", "theme", "mocha"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("FAILED       Noctalia"), "{text}");
    assert_eq!(home.read(YOUR_PALETTE), PALETTE);
}

#[test]
fn a_theme_leaves_your_palette_alone_if_you_chose_it_again() {
    let home = home_with_themes("theme_declined");
    home.helios(&["set", "theme", "my_red"]);
    home.in_noctalia("color-scheme-set custom Theme");
    let (code, text) = home.helios(&["set", "theme", "mocha"]);
    assert_eq!(code, 2, "{text}");
    assert_eq!(home.read(YOUR_PALETTE), PALETTE);
}

#[test]
fn undoing_an_accent_changes_the_palette_it_was_set_in() {
    let home = home_with_themes("accent_other_palette");
    home.helios(&["set", "theme", "mocha"]);
    let ours = home.read(HELIOS_PALETTE);
    home.helios(&["set", "accent", "#f00d2b"]);
    home.in_noctalia("color-scheme-set custom Theme");
    home.helios(&["undo"]);
    assert_eq!(home.read(YOUR_PALETTE), PALETTE);
    assert_eq!(home.read(HELIOS_PALETTE), ours);

    // The other way round: set in yours, and then HeliOS chosen by hand.
    home.helios(&["set", "accent", "#3a8be0", "--yes"]);
    assert!(home.read(YOUR_PALETTE).contains("#3a8be0"));
    home.in_noctalia("color-scheme-set custom HeliOS");
    home.helios(&["undo"]);
    assert_eq!(home.read(YOUR_PALETTE), PALETTE);
    assert_eq!(home.read(HELIOS_PALETTE), ours);
}

#[test]
fn undoing_a_font_after_a_theme_reaches_the_running_noctalia() {
    let home = home_with_themes("font_after_theme");
    home.helios(&["set", "theme", "mocha"]);
    let before = home.read(NOCTALIA);
    home.helios(&["set", "font", "New Font"]);
    assert!(home.read("noctalia").contains("New Font"));
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.read(NOCTALIA), before);
    assert!(!home.read("noctalia").contains("New Font"), "Noctalia ignored the file");
}

#[test]
fn a_failed_write_does_not_look_like_your_own_choice_later() {
    let home = home_with_themes("kitty_locked");
    let kitty = home.0.join(".config/kitty");
    fs::set_permissions(&kitty, fs::Permissions::from_mode(0o555)).unwrap();
    // The administrator may write everywhere, as in some containers. Then no write fails, and there is nothing to test.
    if fs::write(kitty.join("probe"), "").is_ok() {
        fs::set_permissions(&kitty, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let (code, text) = home.helios(&["set", "theme", "mocha"]);
    fs::set_permissions(&kitty, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(code == 2 && text.contains("FAILED       kitty"), "{text}");
    home.helios(&["apply"]);
    assert!(home.read(".config/kitty/current-theme.conf").contains("background #1e1e2e"));
}

#[test]
fn every_screen_gets_its_own_wallpaper_back() {
    let home = home_with_themes("screens");
    for picture in ["a.png", "one.png", "two.png", "z.png"] {
        home.write(picture, "");
    }
    let picture = |name: &str| home.0.join(name).display().to_string();
    home.write("Settings/themes/art", "[THEME]\ninherit: system/mocha\nwallpaper: ~/a.png\n");
    home.in_noctalia(&format!("wallpaper-set {}", picture("one.png")));
    home.in_noctalia(&format!("wallpaper-set DP-3 {}", picture("two.png")));
    let before = home.read(NOCTALIA);
    let (code, text) = home.helios(&["set", "theme", "art"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read(NOCTALIA).matches("/a.png").count(), 2);

    // Something else in Noctalia's settings changed since, so the file can't just go back.
    home.in_noctalia("theme-mode-set light");
    let (code, text) = home.helios(&["undo"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read(NOCTALIA), before);

    // One screen changed by hand since: that picture stays.
    home.helios(&["set", "theme", "art"]);
    home.in_noctalia(&format!("wallpaper-set DP-3 {}", picture("z.png")));
    let (code, text) = home.helios(&["undo"]);
    assert_eq!(code, 2, "{text}");
    assert!(home.read(NOCTALIA).contains("/z.png"), "{text}");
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

const KITTY_CONF: &str = ".config/kitty/kitty.conf";

fn home_with_sounds(name: &str) -> Home {
    let home = Home::new(name);
    home.write(KITTY_CONF, "shell nu\n#bell_path none\n");
    home.program("ffmpeg", "for file; do :; done; echo \"$*\" > \"$file\"");
    home.helios(&["get", "accent"]);
    home
}

#[test]
fn sounds_reach_noctalia_and_kitty_and_undo_restores_every_byte() {
    let home = home_with_sounds("sounds");
    let before = (home.everything(), home.read(KITTY_CONF));

    let (code, text) = home.helios(&["set", "sound_volume", "30"]);
    assert_eq!(code, 0, "{text}");
    assert!(home.read(KITTY_CONF).contains("\nbell_path helios-bell-30.wav\n"));
    assert!(home.read(".config/kitty/helios-bell-30.wav").contains("volume=30/100*0.63"));
    assert!(home.read(NOCTALIA).ends_with("\n[audio]\nsound_volume = 0.3\n"));

    // The second setting goes into the same section.
    let (code, text) = home.helios(&["set", "sounds", "off"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        home.read(NOCTALIA).ends_with("\n[audio]\nenable_sounds = false\nsound_volume = 0.3\n")
    );
    assert!(home.read(KITTY_CONF).contains("\nenable_audio_bell no\n"));
    assert_eq!(home.read("noctalia"), home.read(NOCTALIA), "the running Noctalia has it");
    let (_, text) = home.helios(&["check"]);
    assert_eq!(text.matches("follows      kitty (the bell)").count(), 2, "{text}");

    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!(home.helios(&["undo"]).0, 0);
    assert_eq!((home.everything(), home.read(KITTY_CONF)), before);
    for (setting, wrong) in [("sounds", "loud"), ("sound_volume", "101"), ("sound_volume", "0.5")] {
        assert_eq!(home.helios(&["set", setting, wrong]).0, 1, "{wrong}");
    }
}

#[test]
fn a_bell_you_chose_by_hand_stays() {
    let home = home_with_sounds("own_bell");
    home.write(KITTY_CONF, "bell_path /my/own.wav\n");
    let (code, text) = home.helios(&["set", "sound_volume", "30"]);
    assert_eq!(code, 2);
    assert!(text.contains("left alone   kitty: has /my/own.wav"), "{text}");
    assert_eq!(home.read(KITTY_CONF), "bell_path /my/own.wav\n");
}

#[test]
fn without_ffmpeg_the_bell_stays_and_noctalia_still_changes() {
    let home = home_with_sounds("no_ffmpeg");
    fs::remove_file(home.0.join("bin/ffmpeg")).unwrap();
    let before = home.read(KITTY_CONF);
    let (code, text) = home.helios(&["set", "sound_volume", "30"]);
    assert_eq!(code, 2);
    assert!(text.contains("FAILED       kitty") && text.contains("pacman -S ffmpeg"), "{text}");
    assert_eq!(home.read(KITTY_CONF), before);
    assert!(home.read(NOCTALIA).contains("sound_volume = 0.3"));
}

#[test]
fn undoing_sounds_works_after_noctalia_rewrote_its_file() {
    let home = home_with_sounds("sounds_rewritten");
    home.helios(&["set", "sound_volume", "30"]);
    let rewritten =
        format!("[audio]\nsound_volume = 0.3\n{}", NOCTALIA_TEXT.replace("dark", "light"));
    home.write(NOCTALIA, &rewritten);
    let (code, text) = home.helios(&["undo"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(home.read(NOCTALIA), rewritten.replace("sound_volume = 0.3\n", ""));
}

#[test]
fn a_reader_that_stops_early_does_not_crash_it() {
    let home = Home::new("broken_pipe");
    home.write("Settings/system", "[LOOK]\naccent: #f00d2b\nfont_size: huge\n");
    for words in [&["check"][..], &["help"], &["set", "accent", "#3a8be0"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut c = home.command(words);
        let code = c.stdout(writer.try_clone().unwrap()).stderr(writer).status().unwrap().code();
        assert_ne!(code, Some(101), "{words:?} crashed");
    }
    // The change is complete although nobody read about it.
    assert!(home.read(".config/niri/config.kdl").contains("#3a8be0"));
}
