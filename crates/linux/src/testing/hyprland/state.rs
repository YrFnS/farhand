//! What the stand-in knows, and what an order does to it.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Version;

#[derive(Debug, Clone)]
pub struct Monitor {
    pub name: String,
    pub number: i64,
    /// How far to the right it begins, in units.
    pub x: i64,
    pub size: (u64, u64),
    pub scale: String,
    pub shown: String,
}

/// `name` is as orders have it: `3`, or `name:mail`.
#[derive(Debug, Clone)]
pub struct Workspace {
    pub name: String,
    pub monitor: String,
    pub windows: Vec<String>,
}

/// A corner and a size.
pub type Area = [(i64, i64); 2];

pub type OnOrder = Box<dyn Fn(&str) + Send>;

pub struct State {
    pub version: Version,
    pub monitors: Vec<Monitor>,
    pub focused: String,
    pub workspaces: Vec<Workspace>,
    /// The windows that float, and where.
    pub floating: BTreeMap<String, Area>,
    pub rule: Option<(String, (u64, u64), String)>,
    pub orders: Vec<String>,
    pub on_order: OnOrder,
}

pub type Obeyed = Result<(), &'static str>;

/// Each monitor has a bar this high at its top.
pub const BAR: i64 = 30;

impl Monitor {
    pub fn units(&self) -> (i64, i64) {
        let scale: f64 = self.scale.parse().unwrap();
        let side = |pixels: u64| (pixels as f64 / scale) as i64;
        (side(self.size.0), side(self.size.1))
    }
}

/// What floats on a workspace goes with it, as far from the new monitor's
/// corner as it was from the old one's.
pub fn carry(floating: &mut BTreeMap<String, Area>, workspace: &Workspace, by: i64) {
    for window in &workspace.windows {
        if let Some([(x, _), _]) = floating.get_mut(window) {
            *x += by;
        }
    }
}

/// `x = 1, y = 2 })` at the end of an order.
fn in_table(order: &str) -> (i64, i64) {
    let (x, y) = order
        .rsplit_once("x = ")
        .unwrap()
        .1
        .split_once(", y = ")
        .unwrap();
    (
        x.parse().unwrap(),
        y.trim_end_matches(" })").parse().unwrap(),
    )
}

impl State {
    pub fn obey(&mut self, order: &str) -> Obeyed {
        if let Some(name) = order.strip_prefix("output create headless ") {
            return self.create(name);
        }
        if let Some(name) = order.strip_prefix("output remove ") {
            return self.remove(name);
        }
        match self.version {
            Version::Lua => self.obey_lua(order),
            Version::Words => self.obey_words(order),
        }
    }

    fn obey_lua(&mut self, order: &str) -> Obeyed {
        let values: Vec<&str> = order.split('"').skip(1).step_by(2).collect();
        let is = |start: &str| order.starts_with(start) && order.ends_with(" })");
        if order == "eval local farhand = 1" {
            Ok(())
        } else if is("eval hl.monitor({ output = ") {
            let scale = order.split("scale = ").nth(1).unwrap();
            self.shape(values[0], values[1], scale.trim_end_matches(" })"))
        } else if is("dispatch hl.dsp.focus({ monitor = ") {
            self.focus_monitor(values[0])
        } else if is("dispatch hl.dsp.focus({ workspace = ") {
            self.go_to(values[0]);
            Ok(())
        } else if is("dispatch hl.dsp.workspace.move({ workspace = ") {
            self.move_workspace(values[0], values[1])
        } else if is("dispatch hl.dsp.window.resize({ window = ") {
            self.set(values[0], 1, in_table(order))
        } else if is("dispatch hl.dsp.window.move({ window = ") && order.contains(", x = ") {
            self.set(values[0], 0, in_table(order))
        } else if is("dispatch hl.dsp.window.move({ window = ") {
            self.move_window(values[0], values[1])
        } else {
            Err("error: 3 unexpected symbol")
        }
    }

    fn obey_words(&mut self, order: &str) -> Obeyed {
        let words: Vec<&str> = order.split(' ').collect();
        match words.as_slice() {
            ["keyword", "monitor", rule] => {
                let parts: Vec<&str> = rule.split(',').collect();
                assert_eq!(parts[2], "auto");
                self.shape(parts[0], parts[1], parts[3])
            }
            ["dispatch", "focusmonitor", name] => self.focus_monitor(name),
            ["dispatch", "workspace", name] => {
                self.go_to(name);
                Ok(())
            }
            ["dispatch", "moveworkspacetomonitor", workspace, monitor] => {
                self.move_workspace(workspace, monitor)
            }
            ["dispatch", "movetoworkspacesilent", both] => {
                let (workspace, window) = both.split_once(',').unwrap();
                self.move_window(window, workspace)
            }
            ["dispatch", what, "exact", x, rest] => {
                let (y, window) = rest.split_once(',').unwrap();
                let pair = (x.parse().unwrap(), y.parse().unwrap());
                match *what {
                    "resizewindowpixel" => self.set(window, 1, pair),
                    "movewindowpixel" => self.set(window, 0, pair),
                    _ => Err("Invalid dispatcher"),
                }
            }
            _ => Err("unknown request"),
        }
    }

    fn set(&mut self, window: &str, part: usize, pair: (i64, i64)) -> Obeyed {
        let window = window.strip_prefix("address:").unwrap();
        self.floating.get_mut(window).ok_or("no window")?[part] = pair;
        Ok(())
    }

    /// The settings are read again, and what programs asked for is gone.
    pub fn reload(&mut self) {
        let Some((name, ..)) = self.rule.take() else {
            return;
        };
        if let Some(monitor) = self.monitors.iter_mut().find(|m| m.name == name) {
            (monitor.size, monitor.scale) = ((1920, 1080), "1".into());
        }
    }

    fn after_the_last(&self) -> i64 {
        let ends = self.monitors.iter().map(|m| m.x + m.units().0);
        ends.max().unwrap_or(0)
    }

    fn shape(&mut self, name: &str, mode: &str, scale: &str) -> Obeyed {
        let (size, _) = mode.split_once('@').unwrap();
        let (width, height) = size.split_once('x').unwrap();
        let size: (u64, u64) = (width.parse().unwrap(), height.parse().unwrap());
        for side in [size.0, size.1] {
            let units = side as f64 / scale.parse::<f64>().unwrap();
            assert!(units.fract() == 0.0, "Invalid scale passed to monitor");
        }
        if let Some(monitor) = self.monitors.iter_mut().find(|m| m.name == name) {
            (monitor.size, monitor.scale) = (size, scale.into());
        }
        self.rule = Some((name.into(), size, scale.into()));
        Ok(())
    }

    fn create(&mut self, name: &str) -> Obeyed {
        if self.monitors.iter().any(|monitor| monitor.name == name) {
            return Err("Name already taken");
        }
        let rule = self.rule.clone().filter(|(of, ..)| of == name);
        let (_, size, scale) = rule.unwrap_or((String::new(), (1920, 1080), "1".into()));
        let shown = self.free_number();
        self.workspaces.push(Workspace {
            name: shown.clone(),
            monitor: name.into(),
            windows: Vec::new(),
        });
        let x = self.after_the_last();
        let number = self.monitors.iter().map(|m| m.number).max();
        self.monitors.push(Monitor {
            name: name.into(),
            number: number.unwrap_or(0) + 1,
            x,
            size,
            scale,
            shown,
        });
        Ok(())
    }

    /// The workspaces go to the first monitor that is left, and stay
    /// unseen there.
    fn remove(&mut self, name: &str) -> Obeyed {
        let at = self.monitors.iter().position(|m| m.name == name);
        let gone = self.monitors.remove(at.ok_or("output not found")?);
        let backup = self.monitors.first().unwrap().clone();
        for workspace in &mut self.workspaces {
            if workspace.monitor == name {
                workspace.monitor.clone_from(&backup.name);
                carry(&mut self.floating, workspace, backup.x - gone.x);
            }
        }
        if self.focused == name {
            self.focused = backup.name;
        }
        self.forget_if_empty(&gone.shown);
        Ok(())
    }

    fn free_number(&self) -> String {
        let taken = |number: &String| self.workspaces.iter().any(|w| w.name == *number);
        let mut numbers = (1..).map(|number: u32| number.to_string());
        numbers.find(|number| !taken(number)).unwrap()
    }

    pub fn of(&mut self, workspace: &str) -> Option<&mut Workspace> {
        self.workspaces.iter_mut().find(|w| w.name == workspace)
    }

    fn focus_monitor(&mut self, name: &str) -> Obeyed {
        if !self.monitors.iter().any(|monitor| monitor.name == name) {
            return Err("monitor doesn't exist");
        }
        self.focused = name.into();
        Ok(())
    }

    pub fn go_to(&mut self, workspace: &str) {
        let focused = self.focused.clone();
        let monitor = if let Some(there) = self.of(workspace) {
            there.monitor.clone()
        } else {
            self.workspaces.push(Workspace {
                name: workspace.into(),
                monitor: focused.clone(),
                windows: Vec::new(),
            });
            focused
        };
        self.focused.clone_from(&monitor);
        self.show(&monitor, workspace);
    }

    fn show(&mut self, monitor: &str, workspace: &str) {
        let monitor = self.monitors.iter_mut().find(|m| m.name == monitor);
        let before = std::mem::replace(&mut monitor.unwrap().shown, workspace.into());
        if before != workspace {
            self.forget_if_empty(&before);
        }
    }

    /// An empty workspace that no monitor shows is gone.
    fn forget_if_empty(&mut self, name: &str) {
        let shown = self.monitors.iter().any(|monitor| monitor.shown == name);
        self.workspaces
            .retain(|w| w.name != name || shown || !w.windows.is_empty());
    }

    fn move_workspace(&mut self, workspace: &str, to: &str) -> Obeyed {
        let corner = |name: &str| {
            let found = self.monitors.iter().find(|monitor| monitor.name == name);
            found.map(|monitor| monitor.x)
        };
        let new = corner(to).ok_or("monitor doesn't exist")?;
        let moved = self.workspaces.iter().find(|w| w.name == workspace);
        let old = corner(&moved.ok_or("workspace doesn't exist")?.monitor).unwrap();
        let moved = self.workspaces.iter_mut().find(|w| w.name == workspace);
        let moved = moved.unwrap();
        carry(&mut self.floating, moved, new - old);
        let from = std::mem::replace(&mut moved.monitor, to.into());
        let shown = self.monitors.iter().find(|m| m.name == from).unwrap();
        if from == to || shown.shown != workspace {
            return Ok(());
        }
        // It leaves a gap, which any other one there fills, or a new one.
        let mut others = self.workspaces.iter();
        let filler = others.find(|w| w.monitor == from).map(|w| w.name.clone());
        let filler = filler.unwrap_or_else(|| {
            let name = self.free_number();
            self.workspaces.push(Workspace {
                name: name.clone(),
                monitor: from.clone(),
                windows: Vec::new(),
            });
            name
        });
        // The one with the focus is seen again at once where it went.
        if self.focused == from {
            self.focused = to.into();
            self.show(to, workspace);
        }
        self.show(&from, &filler);
        Ok(())
    }

    fn move_window(&mut self, window: &str, to: &str) -> Obeyed {
        let window = window.strip_prefix("address:").unwrap().to_owned();
        let has = |w: &&mut Workspace| w.windows.contains(&window);
        let from = self.workspaces.iter_mut().find(has);
        let from = from.ok_or("no such window")?;
        from.windows.retain(|w| *w != window);
        let left = from.name.clone();
        self.of(to).unwrap().windows.push(window);
        self.forget_if_empty(&left);
        Ok(())
    }

    /// How a workspace is described: older versions give a name a number
    /// below zero, and newer ones give everything an address.
    fn described(&self, name: &str) -> Value {
        let plain = name.strip_prefix("name:").unwrap_or(name);
        let number = name.parse::<i64>().ok();
        match (self.version, number) {
            (Version::Words, number) => json!({ "id": number.unwrap_or(-1337), "name": plain }),
            (Version::Lua, None) => json!({ "address": plain, "type": "normal", "name": plain }),
            (Version::Lua, Some(number)) => {
                json!({ "address": plain, "id": number, "type": "normal", "name": plain })
            }
        }
    }

    pub fn monitors(&self) -> Value {
        let one = |monitor: &Monitor| {
            json!({
                "name": monitor.name,
                "id": monitor.number,
                "x": monitor.x,
                "y": 0,
                "scale": monitor.scale.parse::<f64>().unwrap(),
                "reserved": [0, BAR, 0, 0],
                "width": monitor.size.0,
                "height": monitor.size.1,
                "activeWorkspace": self.described(&monitor.shown),
                "focused": monitor.name == self.focused,
            })
        };
        self.monitors.iter().map(one).collect()
    }

    pub fn workspaces(&self) -> Value {
        let one = |workspace: &Workspace| {
            let mut described = self.described(&workspace.name);
            described["monitor"] = json!(workspace.monitor);
            described["windows"] = json!(workspace.windows.len());
            described
        };
        let scratchpad = json!({ "id": -98, "name": "special:magic", "monitor": "eDP-1" });
        let all = self.workspaces.iter().map(one);
        all.chain([scratchpad]).collect()
    }

    pub fn clients(&self) -> Value {
        let on = |workspace: &Workspace| {
            let described = self.described(&workspace.name);
            let monitor = self.monitors.iter().find(|m| m.name == workspace.monitor);
            let number = monitor.unwrap().number;
            let one = move |window: &String| {
                let area = self.floating.get(window);
                let [at, size] = area.copied().unwrap_or([(0, 0), (1, 1)]);
                json!({
                    "address": window,
                    "workspace": described.clone(),
                    "monitor": number,
                    "floating": area.is_some(),
                    "fullscreen": 0,
                    "at": [at.0, at.1],
                    "size": [size.0, size.1],
                })
            };
            workspace.windows.iter().map(one).collect::<Vec<_>>()
        };
        self.workspaces.iter().flat_map(on).collect()
    }
}
