//! Where the person's workspaces belong while they are on the phone's
//! screen, and how they get back.
//!
//! All of them go there, so that the person's own shortcuts work on the
//! phone. Each real screen shows an empty workspace of ours meanwhile. A
//! number would do as well, and then that number's shortcut would lead away
//! from the phone.

use farhand_platform::{Error, Result};
use serde_json::{Value, json};

use super::NAME;
use super::floating::{Place, floating_on_ours, places, restore};
use super::orders::{Hyprland, Order};

const PARKED: &str = "name:farhand-";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Homes {
    /// Each real screen and the workspace it showed. The one with the focus
    /// is the last.
    pub screens: Vec<(String, String)>,
    /// Each workspace and the screen it was on.
    pub workspaces: Vec<(String, String)>,
    pub floating: Vec<Place>,
}

pub fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

/// How orders call this workspace. `None` for the scratchpads, which are on
/// no screen of their own.
fn workspace(value: &Value) -> Option<String> {
    // From 0.57 on, a workspace has an address: its number or its name.
    let name = value["address"].as_str().or(value["name"].as_str())?;
    if value["type"] == "special" || name.starts_with("special") || name.is_empty() {
        return None;
    }
    let number = value["id"].as_i64().filter(|number| *number > 0);
    Some(match number.or_else(|| name.parse().ok()) {
        Some(number) => number.to_string(),
        None => format!("name:{name}"),
    })
}

fn is_parked(workspace: &str) -> bool {
    workspace.starts_with(PARKED)
}

/// Every screen but ours, and what each shows. The one with the focus is the
/// last.
fn screens(hyprland: &Hyprland) -> Result<Vec<(String, String)>> {
    let mut screens = hyprland.list("j/monitors")?;
    screens.sort_by_key(|screen| screen["focused"] == true);
    let screens = screens
        .iter()
        .map(|screen| {
            let shown = workspace(&screen["activeWorkspace"]);
            (text(screen, "name"), shown.unwrap_or_default())
        })
        .filter(|(name, _)| name != NAME)
        .collect();
    Ok(screens)
}

fn workspaces(hyprland: &Hyprland) -> Result<Vec<(String, String)>> {
    let workspaces = hyprland.list("j/workspaces")?;
    let place = |found| Some((workspace(found)?, text(found, "monitor")));
    Ok(workspaces.iter().filter_map(place).collect())
}

/// Goes on where Hyprland only refuses, and stops where it doesn't answer.
pub fn tried(done: Result<()>) -> Result<()> {
    match done {
        Err(lost @ Error::Lost(_)) => Err(lost),
        _ => Ok(()),
    }
}

impl Homes {
    pub fn now(hyprland: &Hyprland) -> Result<Self> {
        let mut workspaces = workspaces(hyprland)?;
        workspaces.retain(|(name, screen)| !is_parked(name) && screen != NAME);
        Ok(Self {
            screens: screens(hyprland)?,
            workspaces,
            floating: places(hyprland)?,
        })
    }

    /// Brings every workspace to our screen, and shows there the one that
    /// the person was on.
    pub fn leave(&self, hyprland: &Hyprland) -> Result<()> {
        for (screen, _) in &self.screens {
            tried(hyprland.order(&Order::GoToScreen(screen)))?;
            let parked = format!("{PARKED}{screen}");
            tried(hyprland.order(&Order::GoToWorkspace(&parked)))?;
        }
        for (workspace, _) in &self.workspaces {
            let screen = NAME;
            tried(hyprland.order(&Order::MoveWorkspace { workspace, screen }))?;
        }
        tried(hyprland.order(&Order::GoToScreen(NAME)))?;
        if let Some((_, shown)) = self.screens.last()
            && self.workspaces.iter().any(|(name, _)| name == shown)
        {
            tried(hyprland.order(&Order::GoToWorkspace(shown)))?;
        }
        Ok(())
    }

    /// Puts everything back and takes our screen away. The person goes on
    /// with the workspace they last had on the phone. After an error it can
    /// be tried again: what is back already stays there.
    pub fn come_back(&self, hyprland: &Hyprland) -> Result<()> {
        let ours = hyprland.list("j/monitors")?;
        let ours = ours.iter().find(|screen| screen["name"] == NAME);
        let last = ours.and_then(|screen| workspace(&screen["activeWorkspace"]));
        let on_ours = workspaces(hyprland)?;
        for (workspace, screen) in &self.workspaces {
            // The person may have moved it on their own.
            if on_ours.contains(&(workspace.clone(), NAME.into())) {
                tried(hyprland.order(&Order::MoveWorkspace { workspace, screen }))?;
            }
        }
        let floated = floating_on_ours(hyprland)?;
        // Hyprland itself moves what was opened there to another screen.
        tried(hyprland.order(&Order::Remove(NAME)))?;

        let now = workspaces(hyprland)?;
        let place = |name: &str| {
            let found = now.iter().find(|(found, _)| found == name);
            found.map(|(_, screen)| screen.as_str())
        };
        let last = last.filter(|last| !is_parked(last) && place(last).is_some());
        let mut screens = screens(hyprland)?;
        // The last one that is gone to keeps the focus.
        screens.sort_by_key(|(screen, _)| {
            let last = last.as_deref().and_then(place);
            let had_focus = self.screens.last().map(|(name, _)| name.as_str());
            last.or(had_focus) == Some(screen)
        });
        for (screen, shows) in &screens {
            let showed = self.screens.iter().find(|(name, _)| name == screen);
            let showed = showed.map(|(_, shown)| shown.as_str());
            let any = || {
                let mut here = now.iter().filter(|(_, at)| at == screen);
                here.find(|(name, _)| !is_parked(name))
            };
            let wanted = last
                .as_deref()
                .filter(|last| place(last) == Some(screen))
                // One that is on another screen by now would take us there.
                .or(showed.filter(|shown| place(shown).is_none_or(|at| at == screen)))
                .filter(|wanted| !is_parked(wanted) && !wanted.is_empty())
                .or_else(|| Some(any()?.0.as_str()));
            let Some(wanted) = wanted else { continue };
            tried(hyprland.order(&Order::GoToScreen(screen)))?;
            // Going to one that is shown can lead to the one before it.
            if shows != wanted {
                tried(hyprland.order(&Order::GoToWorkspace(wanted)))?;
            }
            self.bring_strays(hyprland, screen, wanted)?;
        }
        restore(hyprland, &self.floating, &floated)
    }

    /// Windows that someone opened on a real screen meanwhile. They would be
    /// left where no shortcut leads.
    fn bring_strays(&self, hyprland: &Hyprland, screen: &str, to: &str) -> Result<()> {
        let parked = format!("{PARKED}{screen}");
        for window in hyprland.list("j/clients")? {
            if workspace(&window["workspace"]).as_ref() == Some(&parked) {
                tried(hyprland.order(&Order::MoveWindow {
                    window: &text(&window, "address"),
                    workspace: to,
                }))?;
            }
        }
        Ok(())
    }

    /// Whether a farhand that is gone left something behind.
    pub fn were_left(hyprland: &Hyprland) -> Result<bool> {
        let monitors = hyprland.list("j/monitors")?;
        Ok(monitors.iter().any(|screen| screen["name"] == NAME)
            || screens(hyprland)?.iter().any(|(_, shown)| is_parked(shown)))
    }

    pub fn to_json(&self) -> Value {
        json!({
            "screens": self.screens,
            "workspaces": self.workspaces,
            "floating": self.floating.iter().map(Place::to_json).collect::<Vec<_>>(),
        })
    }

    pub fn from_json(value: &Value) -> Self {
        let pairs = |name: &str| {
            let list = value[name].as_array().map_or(&[][..], Vec::as_slice);
            list.iter()
                .filter_map(|pair| {
                    let part = |at: usize| pair[at].as_str().map(str::to_owned);
                    Some((part(0)?, part(1)?))
                })
                .collect()
        };
        Self {
            screens: pairs("screens"),
            workspaces: pairs("workspaces"),
            floating: {
                let list = value["floating"].as_array().map_or(&[][..], Vec::as_slice);
                list.iter().filter_map(Place::from_json).collect()
            },
        }
    }
}

#[cfg(test)]
#[path = "homes_tests.rs"]
mod tests;
