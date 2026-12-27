# HeliOS settings tool

Change a setting once, and every program follows. For now it knows one setting, the accent color. It runs on
CachyOS with niri and Noctalia.

    $ helios set accent '#3A8BE0'
    accent: #f00d2b -> #3a8be0
      changed      Noctalia
      changed      niri
      changed      kitty (the cursor)
      changed      anyrun
      changed      GNOME
      changed      OBS (after you restart it)
      changed      Zen (after you restart it)
      changed      GTK 4 (through Noctalia, open windows after reopening them)
      changed      Qt 6 (through Noctalia, open windows after 3 seconds)
      changed      Qt 5 (through Noctalia, open windows after 3 seconds)

    $ helios undo

`helios help` shows all commands. You can also edit `~/Settings/system` and save it:

    [VARIABLES]
    red: #F00D2B

    [LOOK]
    accent: $red        // a comment

A line with a mistake is explained and skipped. The others still count.

## Install

    cargo install --path .

To have the file applied whenever you save it, add this to `~/.config/niri/config.kdl`:

    spawn-at-startup "helios" "watch"

Put the color in quotes in the terminal: many shells take `#` for the start of a comment.

### Zen

Zen only reads its style file, `chrome/userChrome.css`, if `user.js` in your profile folder contains this line:

    user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);

`helios` adds two lines to the end of the style file and tells you if something is missing. The background colors you
gave a workspace stay yours. Buttons, marks and other accents follow.

### Qt apps

1. `sudo pacman -S qt6ct qt5ct`
2. Switch on the template "Qt" in Noctalia's settings. It writes the colors.
3. Write `~/.config/qt6ct/qt6ct.conf`, and the same for `qt5ct`, with your own home folder:

       [Appearance]
       color_scheme_path=/home/you/.config/qt6ct/colors/noctalia.conf
       custom_palette=true
       style=Fusion

4. Add `QT_QPA_PLATFORMTHEME "qt5ct"` to `environment` in niri's config. Both versions understand that name.
   It counts for programs started afterwards.

### OBS

OBS has a look of its own and ignores Qt's colors. This style follows the accent:

    mkdir -p ~/.config/obs-studio/themes
    cp extras/HeliOS.ovt ~/.config/obs-studio/themes/

Then choose it in OBS: Settings, Appearance, theme "Yami", style "HeliOS".

## How it works

1. `src/main.rs` reads the command and calls `src/helios.rs`, which does the work.
2. `src/settings.rs` reads the settings file.
3. `src/programs.rs` lists the programs and where each keeps its accent.
4. For each program, helios reads the color it has now. If that isn't the old accent, somebody chose it on purpose,
   so helios asks first.
5. It keeps a copy of the file, replaces only the color, and tells the program to read its settings again.
6. The copies are in `~/.local/state/helios/history`, one numbered folder per change. `undo` puts them back. If you
   edited a file since, only the color goes back.

The other files are small: `color.rs` reads colors, `files.rs` writes safely, `history.rs` keeps the copies, and
`problem.rs` is the shape of every error.

## Add a program yourself

It has to keep its accent in a text file. Say `~/.config/bar/style.conf` contains the line `accent = #f00d2b`.
In `src/programs.rs`, add this to the list in `all`:

    Program {
        name: "Bar",
        kind: Kind::File {
            spot: spot("bar/style.conf", &["accent"], "#"),
            reload: &["pkill", "-USR1", "-x", "bar"],   // or &[] if it notices by itself
            add: "",                                    // or the line to add if there is none yet
        },
        note: "",
    },

- `&["accent"]` are the words to find, in order. The color is the first one after the last word, on the same line.
- `"#"` is how comments start in that file.

Then run `cargo test` and `helios check`.

## Test

    cargo fmt
    cargo clippy --all-targets -- -D warnings
    cargo test

The tests run the real program in a throwaway home folder with stand-ins for Noctalia, GNOME and kitty. They never
touch your own files.
