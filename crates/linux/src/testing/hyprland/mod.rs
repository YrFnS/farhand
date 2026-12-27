//! Hyprland's socket without Hyprland, which needs a graphics card. It does
//! with screens and workspaces what the source of 0.52 and of 0.57 does, as
//! far as farhand asks for it, and refuses what they refuse.

mod state;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use state::{Area, Monitor, State, Workspace, carry};

const SCRATCHPAD: &str = "special:magic";
/// It is locked for as long as this file is there, beside its socket.
pub const LOCK_SCREEN: &str = "lock-screen";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// 0.52, set up in its own language.
    Words,
    /// 0.57, set up in Lua.
    Lua,
}

pub struct FakeHyprland {
    pub socket: PathBuf,
    state: Arc<Mutex<State>>,
    /// How many more questions get an answer, and how many after them none.
    busy: Arc<Mutex<(u32, u32)>>,
    listeners: Arc<Mutex<Vec<UnixStream>>>,
}

impl FakeHyprland {
    /// `windows` are pairs of a workspace and a window on it, all on the
    /// first of `monitors`. Each monitor begins with a workspace of its own.
    pub fn start(folder: &Path, version: Version, monitors: &[&str]) -> Self {
        let monitors: Vec<Monitor> = (1..)
            .zip(monitors)
            .map(|(number, name)| Monitor {
                name: (*name).into(),
                number: number - 1,
                x: (number - 1) * 1920,
                size: (1920, 1080),
                scale: "1".into(),
                shown: number.to_string(),
            })
            .collect();
        let state = State {
            version,
            focused: monitors.first().unwrap().name.clone(),
            workspaces: monitors
                .iter()
                .map(|monitor| Workspace {
                    name: monitor.shown.clone(),
                    monitor: monitor.name.clone(),
                    windows: Vec::new(),
                })
                .collect(),
            monitors,
            floating: BTreeMap::new(),
            rule: None,
            orders: Vec::new(),
            on_order: Box::new(|_| {}),
        };
        let state = Arc::new(Mutex::new(state));
        fs::create_dir_all(folder).unwrap();
        let socket = folder.join(".socket.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let shared = state.clone();
        let lock_screen = folder.join(LOCK_SCREEN);
        let busy = Arc::new(Mutex::new((0, 0)));
        let unanswered = busy.clone();
        // It ends with the test.
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if answers(&mut unanswered.lock().unwrap()) {
                    serve(stream, &shared, &lock_screen);
                }
            }
        });
        let news = UnixListener::bind(folder.join(".socket2.sock")).unwrap();
        let listeners = Arc::new(Mutex::new(Vec::new()));
        let more = listeners.clone();
        thread::spawn(move || {
            for stream in news.incoming().flatten() {
                more.lock().unwrap().push(stream);
            }
        });
        Self {
            socket,
            state,
            busy,
            listeners,
        }
    }

    /// Tells everybody who listens, as `event>>data`.
    fn say(&self, line: &str) {
        let mut listeners = self.listeners.lock().unwrap();
        listeners.retain_mut(|stream| writeln!(stream, "{line}").is_ok());
    }

    /// How many programs hear its news.
    pub fn listeners(&self) -> usize {
        self.listeners.lock().unwrap().len()
    }

    /// Opens a window that floats there.
    pub fn open_floating(&self, workspace: &str, window: &str, area: Area) {
        self.open(workspace, window);
        self.state().floating.insert(window.into(), area);
        let window = window.trim_start_matches("0x");
        self.say(&format!(
            "openwindow>>{window},{workspace},app,An app, open"
        ));
    }

    /// A window that floats on the scratchpad, which is closed.
    pub fn fill_scratchpad(&self, window: &str, area: Area) {
        let mut state = self.state();
        let monitor = state.focused.clone();
        state.workspaces.push(Workspace {
            name: SCRATCHPAD.into(),
            monitor,
            windows: vec![window.into()],
        });
        state.floating.insert(window.into(), area);
    }

    /// The person opens it there.
    pub fn open_scratchpad(&self, monitor: &str) {
        let mut state = self.state();
        let State {
            monitors,
            workspaces,
            floating,
            ..
        } = &mut *state;
        let corner = |name: &str| monitors.iter().find(|m| m.name == name).unwrap().x;
        let scratchpad = workspaces.iter_mut().find(|w| w.name == SCRATCHPAD);
        let scratchpad = scratchpad.unwrap();
        let by = corner(monitor) - corner(&scratchpad.monitor);
        carry(floating, scratchpad, by);
        scratchpad.monitor = monitor.into();
        drop(state);
        self.say(&format!("activespecial>>{SCRATCHPAD},{monitor}"));
    }

    pub fn area_of(&self, window: &str) -> Option<Area> {
        self.state().floating.get(window).copied()
    }

    /// The person saves their settings.
    pub fn reload(&self) {
        self.state().reload();
        self.say("configreloaded>>");
    }

    /// In a folder of its own.
    pub fn new(version: Version, monitors: &[&str]) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("fh-hyprland-{}-{count}", std::process::id());
        Self::start(&std::env::temp_dir().join(name), version, monitors)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// After so many questions and orders it has no time for a few.
    pub fn be_busy_after(&self, answers: u32, silent: u32) {
        *self.busy.lock().unwrap() = (answers, silent);
    }

    /// Hears of every order that was taken, before the answer goes out.
    pub fn on_order(&self, on_order: impl Fn(&str) + Send + 'static) {
        self.state().on_order = Box::new(on_order);
    }

    /// Opens a window on a workspace of the screen with the focus, as the
    /// person does.
    pub fn open(&self, workspace: &str, window: &str) {
        let mut state = self.state();
        state.go_to(workspace);
        state.of(workspace).unwrap().windows.push(window.into());
    }

    pub fn go_to(&self, workspace: &str) {
        self.state().go_to(workspace);
    }

    pub fn go_to_monitor(&self, monitor: &str) {
        self.state().focused = monitor.into();
    }

    /// Everything a person sees: each monitor, what it shows, and which has
    /// the focus, then where each workspace is and what is on it.
    pub fn picture(&self) -> String {
        let state = self.state();
        let mut lines: Vec<String> = Vec::new();
        for monitor in &state.monitors {
            let focused = ["", "*"][usize::from(monitor.name == state.focused)];
            lines.push(format!("{}{focused} shows {}", monitor.name, monitor.shown));
        }
        let mut workspaces: Vec<_> = state.workspaces.iter().collect();
        workspaces.sort_by_key(|workspace| workspace.name.clone());
        for workspace in workspaces {
            let windows = workspace.windows.join(" ");
            let line = format!("{} on {}: {windows}", workspace.name, workspace.monitor);
            lines.push(line.trim_end().to_owned());
        }
        lines.join("\n")
    }

    pub fn size_of(&self, monitor: &str) -> Option<((u64, u64), String)> {
        let state = self.state();
        let found = state.monitors.iter().find(|m| m.name == monitor)?;
        Some((found.size, found.scale.clone()))
    }

    pub fn orders(&self) -> Vec<String> {
        self.state().orders.clone()
    }
}

impl Drop for FakeHyprland {
    fn drop(&mut self) {
        _ = fs::remove_file(&self.socket);
        _ = fs::remove_file(self.socket.with_file_name(".socket2.sock"));
    }
}

fn answers((answers, silent): &mut (u32, u32)) -> bool {
    if *silent == 0 {
        return true;
    }
    let has_time = *answers > 0;
    *(if has_time { answers } else { silent }) -= 1;
    has_time
}

fn serve(mut stream: UnixStream, state: &Mutex<State>, lock_screen: &Path) {
    let mut bytes = [0; 4096];
    let count = stream.read(&mut bytes).unwrap_or(0);
    let words = String::from_utf8_lossy(&bytes[..count]).into_owned();
    let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
    let answer = match words.as_str() {
        "j/monitors" => state.monitors().to_string(),
        "j/workspaces" => state.workspaces().to_string(),
        "j/clients" => state.clients().to_string(),
        "j/locked" => serde_json::json!({ "locked": lock_screen.exists() }).to_string(),
        order => match order.strip_prefix('/').map(|order| state.obey(order)) {
            Some(Ok(())) => {
                state.orders.push(order.to_owned());
                (state.on_order)(order);
                "ok".into()
            }
            Some(Err(why)) => why.into(),
            None => "unknown request".into(),
        },
    };
    _ = stream.write_all(answer.as_bytes());
}
