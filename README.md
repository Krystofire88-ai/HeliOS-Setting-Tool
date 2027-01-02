# HeliOS settings tool

Change a setting once, and every program follows. It runs on CachyOS with niri and Noctalia.

| Setting | Who follows |
|---|---|
| `accent` | Noctalia, GTK, Qt, niri, kitty's cursor, anyrun, GNOME, OBS, Zen |
| `font`, `font_size` | GTK apps. The font also in Noctalia, if it isn't one you chose there yourself |
| `cursor` | GTK apps, niri, and apps started from then on |
| `sounds`, `sound_volume` | Noctalia's sounds, and kitty's bell. `on` or `off`, and 0 to 100. Apps such as a browser or a game keep their own volume |
| `theme` | HeliOS apps, Noctalia, kitty, anyrun, GTK and Qt get its colors, and Noctalia its wallpaper. The themes are the files in `~/Settings/themes`. The theme's accent becomes your `accent`, so all programs above follow it too. Set another `accent` afterwards if you like |
| `file_picker` | apps that ask the system for a file |
| `startup` | niri, from the next login |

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

Don't know what a setting is called? Search for what it is about. This changes nothing:

    $ helios find zen
    accent: #3a8be0
      followed by  Zen (after you restart it)
    startup: noctalia, zen-browser
      is set to    zen-browser

It looks at names, values, `$variables`, colors ("red"), programs, and everyday words such as "mouse". With several
words you get the settings that fit the most of them, so `helios find the text is too small` shows `font_size`.

`helios help` shows all commands. You can also edit `~/Settings/system` and save it:

    [VARIABLES]
    red: #F00D2B

    [LOOK]
    accent: $red        // a comment
    cursor: capitaine-cursors

    [STARTUP]
    noctalia
    workspace 1 { kitty, zen-browser }
    workspace 2 { amp }

A setting without a line isn't touched. `[STARTUP]` replaces all startup lines in niri's file, so list every program.
Apps in `workspace 1 { ... }` stand there from left to right in this order, no matter which one opens first. They all start
at once, and `helios` moves each window into place when it appears. During these first seconds the focus can jump briefly.
It stops after the last window, or after a minute. Each time one of them opens, all of
them are sorted again, so move windows around only after the last one is there. If one program is listed twice, the window
that opens first gets the first place. Small floating windows, like Steam's updater, don't count.
niri has no empty workspaces in between, so without a window on 1, the apps of 2 stand on the first one.
`helios check` names the apps that aren't installed.
One save is one change, and one `helios undo` takes it back. A line with a mistake is explained and skipped. The others still count.

### Sounds

    $ helios set sounds off
    $ helios set sound_volume 30

kitty can't change how loud its bell is, only which file it plays. So `helios` makes a quieter copy of the system's bell
with `ffmpeg`, `helios-bell-30.wav` beside `kitty.conf`. At the same number it is about as loud as a notification. A
bell you chose yourself stays. Undo leaves these small copies there. You can remove those that `kitty.conf` doesn't name.

### Themes

    $ helios set theme catppuccin_latte

- **Noctalia** gets a palette of its own, called `HeliOS`, and switches to it. Your palettes stay as they are. A light theme
  switches Noctalia to light mode. GTK and Qt take their colors from Noctalia.
- **kitty** gets background, text, selection and its 16 colors in `current-theme.conf`. Transparency, the tab bar and all other
  lines stay. A theme can name two of them itself: `purple`, and `terminal_selection` if it differs from the apps' `selection`.
  The first theme replaces the colors you have there, and `helios undo` brings them back.
- **Wallpaper:** `wallpaper: ~/Pictures/red.png` in a theme shows this picture. If it names a folder, the first picture by name
  is shown. A theme without this line leaves your wallpaper alone.
- **See it first:** write the theme into `~/Settings/system` and run `helios check`. It lists every color that would change.
  If `helios watch` is running, saving already applies it.

## Install

    cargo install --path .
    mkdir -p ~/.config/fish/completions; cp extras/helios.fish ~/.config/fish/completions/   # so Tab and the launcher know its words

To have the file applied whenever you save it, add this to `~/.config/niri/config.kdl`:

    spawn-at-startup "helios" "watch"

The first start writes the settings file from what your programs have now, and changes nothing else. If they disagree, it
asks which value is right.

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
2. `src/system_file.rs` reads the settings file.
3. `src/settings/` has one file for each setting: its name, words to find it by, a check of the value, and the programs that follow.
   `src/programs.rs` knows how a program's value is read and written.
4. For each program, helios reads the value it has now. If that isn't the old one, somebody chose it on purpose,
   so helios asks first.
5. It keeps a copy of the file, replaces only the value, and tells the program to read its settings again.
6. The copies are in `~/.local/state/helios/history`, one numbered folder per change. `undo` puts them back. If you
   edited a file since, only the value goes back.

`src/theme_file.rs` reads a theme and works out the colors it leaves out. `src/find.rs` is `helios find`. It only reads.

The other files are small: `color.rs` reads colors, `files.rs` writes safely, `history.rs` keeps the copies, and
`problem.rs` is the shape of every error.

## Add a program yourself

It has to keep its accent in a text file. Say `~/.config/bar/style.conf` contains the line `accent = #f00d2b`.
In `src/settings/accent.rs`, add this to the list in `programs`:

    Program {
        name: "Bar",
        kind: Kind::File {
            place: Place::Spot(spot("bar/style.conf", &["accent"], "#")),
            reload: &["pkill", "-USR1", "-x", "bar"],   // or &[] if it notices by itself
            add: "",                                    // or the line to add if there is none yet
        },
        note: "",
    },

- `&["accent"]` are the words to find, in order. The color is the first one after the last word, on the same line.
- `"#"` is how comments start in that file.

Then run `cargo test` and `helios check`.

## Add a setting yourself

Copy `src/settings/cursor.rs`, change its four parts, and add it to `ALL` in `src/settings/mod.rs`. Commands, undo,
history and `find` work without another line.

## Test

    cargo fmt
    cargo clippy --all-targets -- -D warnings
    cargo test

The tests run the real program in a throwaway home folder with stand-ins for Noctalia, GNOME and kitty. They never
touch your own files.
