# Settings tool

`helios`: change a setting once, and every program follows, with undo. Runs on CachyOS and niri.
Spec: `../specs/10-settings-tool.md`. All settings of section 5 are built, `theme` for the whole desktop too. So are all commands of section 4.
Next: what section 8 calls "Later".

## Commands
- Build: `.claude/bin/q cargo build --release`
- Test: `.claude/bin/q cargo test`
- One test: `.claude/bin/q cargo test <name>`
- Lints: `.claude/bin/q cargo clippy --all-targets -- -D warnings`
- Run: `cargo run -- check`

## Layout
- `src/helios.rs`: what the commands do. `src/main.rs`: reads the command, and `watch`
- `src/find.rs`: `helios find`
- `src/settings/`: one file for each setting, with the programs that follow. New settings and programs go here
- `src/theme_file.rs`: a theme's colors and wallpaper, and what it leaves out, worked out like in the toolkit
- `src/programs.rs`: how a program's value is read and written
- `src/workspaces.rs`: `helios startup`, which niri runs at login to put the apps on their workspaces
- `src/system_file.rs`: the settings file. `src/history.rs`: copies for undo
- `tests/commands.rs`: runs the real program in a throwaway home folder

## Must always hold
- Before changing a file it didn't write, it keeps a copy. Undo brings back exactly those bytes.
- It changes only its own lines and leaves everything else in a file alone.
- A new theme also sets `accent`, in the same change, so one undo takes back both. An accent written in the same save wins.
- A theme writes only Noctalia's palette `HeliOS`, never krystofire's own `Theme`. So the theme's step comes before the accent's.
- One bad line is skipped, the rest still applies.
- If one program fails, the others still change, and the message names the one that didn't.
- `find` writes nothing, not even the first settings file.
- It never needs `sudo`.
- Tests never touch the real home folder or the real programs. `cargo run -- set` does, so undo it afterwards.

## Mistakes made before
- Noctalia ignores its `settings.toml` if it equals what it wrote last itself. After putting it back, ask Noctalia whether it took it.
<!-- One line each, only after it really happened: what went wrong, what to do instead. -->
