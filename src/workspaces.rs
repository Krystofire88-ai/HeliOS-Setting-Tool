//! `helios startup`: niri runs it when you log in. It starts the apps that have a workspace, all at
//! once, and puts each window in its place when it appears.
//!
//! niri moves columns only for the window that has the focus. A new window has it anyway, so it
//! moves first, and the focus rarely has to jump.

use crate::problem::Result;
use crate::programs::run;
use crate::settings::startup::{App, apps};
use std::time::{Duration, Instant};

/// Whoever hasn't shown a window by then opens wherever you are.
const PATIENCE: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_millis(50);
/// How often to look after a window appeared, with one move at most each time. That is a second.
/// Until the next app opens nothing is moved. Then all of them are sorted again.
const LOOKS: u32 = 20;

struct Window {
    id: u64,
    app_id: String,
    pid: String,
    /// Counted from 1, like in niri's shortcuts.
    workspace: usize,
    /// `None` if it floats.
    column: Option<usize>,
    focused: bool,
}

pub fn start(entries: &[&str]) -> Result<bool> {
    let apps = apps(entries)?;
    let before: Vec<u64> = windows()?.iter().map(|w| w.id).collect();
    let mut complete = true;
    for app in &apps {
        if let Err(e) = run(&["niri", "msg", "action", "spawn-sh", "--", &app.command]) {
            eprintln!("{e}\n");
            complete = false;
        }
    }

    let start = Instant::now();
    let mut known = vec![];
    let mut looks = 0;
    while start.elapsed() < PATIENCE {
        let windows = windows()?;
        let new: Vec<_> = windows.iter().filter(|w| !before.contains(&w.id)).collect();
        let found = find(&apps, &new);
        let ids: Vec<_> = found.iter().map(|w| w.map(|w| w.id)).collect();
        if ids != known {
            known = ids;
            looks = LOOKS;
        }
        if looks > 0 {
            looks -= 1;
            for action in next_move(&apps, &found, &windows) {
                let words: Vec<&str> = action.split(' ').collect();
                run(&[&["niri", "msg", "action"], &words[..]].concat())?;
            }
        } else if known.iter().all(Option::is_some) {
            return Ok(complete);
        }
        std::thread::sleep(PAUSE);
    }
    for (app, _) in apps.iter().zip(&known).filter(|(_, id)| id.is_none()) {
        eprintln!("`{}` showed no window within a minute", app.command);
    }
    Ok(false)
}

/// The window of each app, in the same order. Floating ones don't count: Steam first shows a small
/// one that has the same name and title as the real one.
/// shortcut: `kitty` and `kitty btop` look the same, so the one that opens first counts as the one
/// written first. Once that matters, give one of them its own name with `kitty --class`.
fn find<'a>(apps: &[App], windows: &[&'a Window]) -> Vec<Option<&'a Window>> {
    let belongs = |w: &Window, app: &App| {
        has_name_of(w, app) || !apps.iter().any(|a| has_name_of(w, a)) && has_process_of(w, app)
    };
    let mut found: Vec<Option<&Window>> = vec![];
    for app in apps {
        let free = |w: &&Window| !found.iter().flatten().any(|f| f.id == w.id);
        let its =
            windows.iter().copied().filter(|w| w.column.is_some() && belongs(w, app)).filter(free);
        let first = its.min_by_key(|w| w.id);
        found.push(first);
    }
    found
}

/// `org.amp.Amp` belongs to `amp`, and `zen` to `zen-browser`.
fn has_name_of(window: &Window, app: &App) -> bool {
    let program = app.program().to_lowercase();
    let id = window.app_id.rsplit('.').next().unwrap_or_default().to_lowercase();
    !id.is_empty() && (program == id || program.starts_with(&format!("{id}-")))
}

/// For apps like OBS, whose window has another name. Linux cuts the name of a process to 15 letters.
/// It can't be the only way: the windows of
/// Steam and other old apps belong to `xwayland-satellite`.
fn has_process_of(window: &Window, app: &App) -> bool {
    std::fs::read_to_string(format!("/proc/{}/comm", window.pid))
        .is_ok_and(|name| name.trim_end().chars().eq(app.program().chars().take(15)))
}

/// What niri has to be told next. Nothing if every window that is there is in its place.
fn next_move(apps: &[App], found: &[Option<&Window>], windows: &[Window]) -> Vec<String> {
    let focused = windows.iter().find(|w| w.focused).map(|w| w.id);
    let mut here: Vec<(usize, &Window)> =
        apps.iter().zip(found).filter_map(|(app, w)| Some((app.workspace, (*w)?))).collect();
    here.sort_by_key(|(workspace, _)| *workspace); // keeps the order within a workspace

    // niri has no empty workspaces in between, so without a window on 1, 2 is still the first.
    // Windows that have no place of their own fill the workspace they are on.
    let others = windows.iter().filter(|w| !here.iter().any(|(_, h)| h.id == w.id));
    let mut used: Vec<usize> = others.map(|w| w.workspace).collect();
    used.extend(here.iter().map(|(workspace, _)| *workspace));
    used.sort();
    used.dedup();
    let place = |workspace| used.iter().filter(|u| **u < workspace).count() + 1;

    if let Some((workspace, w)) = here.iter().find(|(n, w)| w.workspace != place(*n)) {
        let to = place(*workspace);
        return vec![format!("move-window-to-workspace --window-id {} --focus false {to}", w.id)];
    }

    let mut wrong = vec![];
    for (i, (workspace, w)) in here.iter().enumerate() {
        let column = here[..=i].iter().filter(|(other, _)| other == workspace).count();
        if w.column != Some(column) {
            wrong.push((w.id, column));
        }
    }
    let Some(first) = wrong.first() else { return vec![] };
    let (id, column) = *wrong.iter().find(|(id, _)| focused == Some(*id)).unwrap_or(first);
    let mut actions = vec![format!("move-column-to-index {column}")];
    if focused != Some(id) {
        actions.insert(0, format!("focus-window --id {id}"));
        actions.extend(focused.map(|back| format!("focus-window --id {back}")));
    }
    actions
}

fn windows() -> Result<Vec<Window>> {
    let workspaces = run(&["niri", "msg", "--json", "workspaces"])?;
    let numbers: Vec<_> =
        objects(&workspaces).map(|w| (field(w, "id"), field(w, "idx").parse().ok())).collect();
    let windows = run(&["niri", "msg", "--json", "windows"])?;
    let window = |w| {
        let on = field(w, "workspace_id");
        Some(Window {
            id: field(w, "id").parse().ok()?,
            app_id: field(w, "app_id").into(),
            pid: field(w, "pid").into(),
            workspace: numbers.iter().find(|(id, _)| *id == on)?.1?,
            column: field(w, "pos_in_scrolling_layout").parse().ok(),
            focused: field(w, "is_focused") == "true",
        })
    };
    Ok(objects(&windows).filter_map(window).collect())
}

/// niri's windows or workspaces, one text for each. A title can't break this: inside a text
/// JSON writes every quote as `\"`, so `{"id":` never stands there.
fn objects(json: &str) -> impl Iterator<Item = &str> {
    json.match_indices("{\"id\":").map(|(at, _)| &json[at..]).map(|rest| {
        let end = rest[1..].find("{\"id\":").map_or(rest.len(), |end| end + 1);
        &rest[..end]
    })
}

/// A number, a word or a simple text. Of a list it is the first entry.
fn field<'a>(object: &'a str, name: &str) -> &'a str {
    let Some((_, rest)) = object.split_once(&format!("\"{name}\":")) else { return "" };
    rest.trim_start_matches(['[', '"']).split([',', '"', ']', '}']).next().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: [&str; 2] =
        ["workspace 1 { kitty, zen-browser, vesktop, steam -silent }", "workspace 2 { amp }"];
    const IDS: [&str; 5] = ["kitty", "zen", "vesktop", "steam", "org.amp.Amp"];

    /// Like niri: a new window opens right of the focused one and gets the focus, and
    /// workspaces without a window vanish.
    #[derive(Default)]
    struct Niri {
        workspaces: Vec<Vec<usize>>,
        focused: Option<usize>,
    }

    impl Niri {
        fn at(&self, id: usize) -> (usize, usize) {
            let on = self.workspaces.iter().position(|w| w.contains(&id)).unwrap();
            (on, self.workspaces[on].iter().position(|w| *w == id).unwrap())
        }

        fn open(&mut self, id: usize) {
            match self.focused.map(|f| self.at(f)) {
                Some((on, column)) => self.workspaces[on].insert(column + 1, id),
                None => self.workspaces.push(vec![id]),
            }
            self.focused = Some(id);
        }

        fn windows(&self) -> Vec<Window> {
            let all = self.workspaces.iter().flatten();
            all.map(|id| Window {
                id: *id as u64,
                app_id: IDS[*id].into(),
                pid: String::new(),
                workspace: self.at(*id).0 + 1,
                column: Some(self.at(*id).1 + 1),
                focused: self.focused == Some(*id),
            })
            .collect()
        }

        fn run(&mut self, action: &str) {
            let words: Vec<&str> = action.split(' ').collect();
            let last: usize = words.last().unwrap().parse().unwrap();
            match words[0] {
                "focus-window" => self.focused = Some(last),
                "move-column-to-index" => {
                    let id = self.focused.unwrap();
                    let (on, column) = self.at(id);
                    self.workspaces[on].remove(column);
                    self.workspaces[on].insert(last - 1, id);
                }
                _ => {
                    let id: usize = words[2].parse().unwrap();
                    let (on, column) = self.at(id);
                    self.workspaces[on].remove(column);
                    if self.focused == Some(id) {
                        self.focused = self.workspaces[on].first().copied();
                    }
                    self.workspaces.resize(self.workspaces.len().max(last), vec![]);
                    self.workspaces[last - 1].insert(0, id);
                    self.workspaces.retain(|w| !w.is_empty());
                }
            }
        }
    }

    #[test]
    fn every_order_of_opening_ends_the_same() {
        let apps = apps(&LINES).unwrap();
        for code in 0..5usize.pow(5) {
            let order: Vec<usize> = (0..5).map(|i| code / 5usize.pow(i) % 5).collect();
            if (0..5).any(|id| !order.contains(&id)) {
                continue;
            }
            let mut niri = Niri::default();
            for id in &order {
                niri.open(*id);
                for look in 0.. {
                    let windows = niri.windows();
                    let actions = next_move(
                        &apps,
                        &find(&apps, &windows.iter().collect::<Vec<_>>()),
                        &windows,
                    );
                    if actions.is_empty() {
                        break;
                    }
                    assert!(look < LOOKS, "{order:?} never ends");
                    actions.iter().for_each(|a| niri.run(a));
                }
            }
            assert_eq!(niri.workspaces, [vec![0, 1, 2, 3], vec![4]], "{order:?}");
        }
    }

    #[test]
    fn a_window_without_a_place_of_its_own_still_fills_its_workspace() {
        let apps = apps(&["workspace 2 { amp }"]).unwrap();
        let windows = Niri { workspaces: vec![vec![0, 4]], focused: Some(0) }.windows();
        let actions = next_move(&apps, &find(&apps, &windows.iter().collect::<Vec<_>>()), &windows);
        assert_eq!(actions, ["move-window-to-workspace --window-id 4 --focus false 2"]);
    }

    #[test]
    fn finds_the_program_in_a_command() {
        let apps = apps(&["workspace 1 { A=1 B=2 /usr/bin/steam -silent }"]).unwrap();
        assert_eq!(apps[0].program(), "steam");
    }

    #[test]
    fn a_floating_window_does_not_take_the_place() {
        let apps = apps(&["workspace 1 { steam }"]).unwrap();
        let window = |id, column| Window {
            id,
            app_id: "steam".into(),
            pid: String::new(),
            workspace: 1,
            column,
            focused: false,
        };
        assert!(find(&apps, &[&window(1, None)])[0].is_none());
        assert_eq!(find(&apps, &[&window(1, None), &window(2, Some(1))])[0].unwrap().id, 2);
    }

    #[test]
    fn the_process_only_counts_if_no_app_has_the_name() {
        let me = std::process::id().to_string();
        let process = std::fs::read_to_string(format!("/proc/{me}/comm")).unwrap();
        let apps = apps(&[&format!("workspace 1 {{ {}, vesktop }}", process.trim_end())]).unwrap();
        let window = |id, app_id: &str| Window {
            id,
            app_id: app_id.into(),
            pid: me.clone(),
            workspace: 1,
            column: Some(1),
            focused: false,
        };
        let windows = [window(1, "vesktop"), window(2, "com.obsproject.Studio")];
        let found: Vec<_> =
            find(&apps, &windows.each_ref()).iter().map(|w| w.unwrap().id).collect();
        assert_eq!(found, [2, 1]);
    }

    #[test]
    fn reads_what_niri_says() {
        let json = r#"[{"id":3,"title":"{\"id\":4,\"app_id\":\"no\"","app_id":"zen","layout":{"pos_in_scrolling_layout":[2,1]}},{"id":8,"title":null,"app_id":null,"layout":{"pos_in_scrolling_layout":null}}]"#;
        let all: Vec<&str> = objects(json).collect();
        assert_eq!(all.len(), 2);
        assert_eq!((field(all[0], "id"), field(all[0], "app_id")), ("3", "zen"));
        assert_eq!(field(all[0], "pos_in_scrolling_layout"), "2");
        assert_eq!(field(all[1], "pos_in_scrolling_layout"), "null");
    }
}
