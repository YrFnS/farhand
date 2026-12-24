//! What the stand-in knows, and what an order does to it.

use serde_json::{Value, json};

use super::Version;

#[derive(Debug, Clone)]
pub struct Monitor {
    pub name: String,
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

pub type OnOrder = Box<dyn Fn(&str) + Send>;

pub struct State {
    pub version: Version,
    pub monitors: Vec<Monitor>,
    pub focused: String,
    pub workspaces: Vec<Workspace>,
    pub rule: Option<(String, (u64, u64), String)>,
    pub orders: Vec<String>,
    pub on_order: OnOrder,
}

pub type Obeyed = Result<(), &'static str>;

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
            _ => Err("unknown request"),
        }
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
        self.monitors.push(Monitor {
            name: name.into(),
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
        let backup = self.monitors.first().unwrap().name.clone();
        for workspace in &mut self.workspaces {
            if workspace.monitor == name {
                workspace.monitor.clone_from(&backup);
            }
        }
        if self.focused == name {
            self.focused = backup;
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
        if !self.monitors.iter().any(|monitor| monitor.name == to) {
            return Err("monitor doesn't exist");
        }
        let moved = self.of(workspace).ok_or("workspace doesn't exist")?;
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
            let one =
                move |window: &String| json!({ "address": window, "workspace": described.clone() });
            workspace.windows.iter().map(one).collect::<Vec<_>>()
        };
        self.workspaces.iter().flat_map(on).collect()
    }
}
