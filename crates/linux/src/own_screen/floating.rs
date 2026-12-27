//! Windows that float. They keep their size and place when their workspace
//! goes to another screen, so on the phone's a large one would stick out.

use farhand_platform::Result;
use serde_json::{Value, json};

use super::NAME;
use super::homes::{text, tried};
use super::orders::{Hyprland, Order};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    at: (i64, i64),
    size: (i64, i64),
}

/// Where a floating window was before it went to the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    window: String,
    screen: String,
    /// `at` counts from the screen's corner. Screens can move meanwhile.
    area: Area,
}

struct Screen {
    name: String,
    number: i64,
    whole: Area,
    /// What bars leave of it.
    free: Area,
}

fn pair(value: &Value) -> Option<(i64, i64)> {
    Some((value[0].as_i64()?, value[1].as_i64()?))
}

impl Screen {
    fn read(value: &Value) -> Option<Self> {
        let number = |name: &str| value[name].as_i64();
        let scale = value["scale"].as_f64().filter(|scale| *scale > 0.0)?;
        #[allow(clippy::cast_possible_truncation, reason = "a screen's side is short")]
        let side = |name: &str| Some((value[name].as_f64()? / scale) as i64);
        let whole = Area {
            at: (number("x")?, number("y")?),
            size: (side("width")?, side("height")?),
        };
        let taken = |edge: usize| value["reserved"][edge].as_i64().unwrap_or(0);
        Some(Self {
            name: text(value, "name"),
            number: number("id")?,
            whole,
            free: Area {
                at: (whole.at.0 + taken(0), whole.at.1 + taken(1)),
                size: (
                    whole.size.0 - taken(0) - taken(2),
                    whole.size.1 - taken(1) - taken(3),
                ),
            },
        })
    }

    fn all(hyprland: &Hyprland) -> Result<Vec<Self>> {
        let screens = hyprland.list("j/monitors")?;
        Ok(screens.iter().filter_map(Self::read).collect())
    }
}

/// Every floating window: its address, its screen's number and its area.
/// One that fills its screen fills the phone's as well.
fn windows(hyprland: &Hyprland) -> Result<Vec<(String, i64, Area)>> {
    let read = |window: &Value| {
        let full = window["fullscreen"].as_i64().unwrap_or(0) != 0;
        if window["floating"] != true || full {
            return None;
        }
        let at = pair(&window["at"])?;
        let size = pair(&window["size"])?;
        let screen = window["monitor"].as_i64()?;
        Some((text(window, "address"), screen, Area { at, size }))
    };
    Ok(hyprland
        .list("j/clients")?
        .iter()
        .filter_map(read)
        .collect())
}

impl Area {
    /// The nearest to this one that sticks out nowhere.
    fn within(self, free: Self) -> Self {
        let along = |at: i64, size: i64, from: i64, room: i64| {
            let size = size.min(room).max(1);
            (at.min(from + room - size).max(from), size)
        };
        let (x, width) = along(self.at.0, self.size.0, free.at.0, free.size.0);
        let (y, height) = along(self.at.1, self.size.1, free.at.1, free.size.1);
        Self {
            at: (x, y),
            size: (width, height),
        }
    }
}

fn put(hyprland: &Hyprland, window: &str, is: Area, wanted: Area) -> Result<()> {
    // Another size can also move it.
    if is.size != wanted.size {
        let size = wanted.size;
        tried(hyprland.order(&Order::Resize { window, size }))?;
    }
    if is != wanted {
        let at = wanted.at;
        tried(hyprland.order(&Order::Place { window, at }))?;
    }
    Ok(())
}

/// Brings the floating windows on our screen inside it: all of them, or only
/// `one`.
pub fn fit(hyprland: &Hyprland, one: Option<&str>) -> Result<()> {
    let screens = Screen::all(hyprland)?;
    let Some(ours) = screens.iter().find(|screen| screen.name == NAME) else {
        return Ok(());
    };
    for (window, screen, area) in windows(hyprland)? {
        if screen == ours.number && one.is_none_or(|one| one == window) {
            put(hyprland, &window, area, area.within(ours.free))?;
        }
    }
    Ok(())
}

/// Where the floating windows are now, on every screen but ours.
pub fn places(hyprland: &Hyprland) -> Result<Vec<Place>> {
    let screens = Screen::all(hyprland)?;
    let place = |(window, number, area): (String, i64, Area)| {
        let screen = screens.iter().find(|screen| screen.number == number)?;
        let corner = screen.whole.at;
        (screen.name != NAME).then(|| Place {
            window,
            screen: screen.name.clone(),
            area: Area {
                at: (area.at.0 - corner.0, area.at.1 - corner.1),
                size: area.size,
            },
        })
    };
    Ok(windows(hyprland)?.into_iter().filter_map(place).collect())
}

/// The floating windows on our screen.
pub fn floating_on_ours(hyprland: &Hyprland) -> Result<Vec<String>> {
    let screens = Screen::all(hyprland)?;
    let ours = screens.iter().find(|screen| screen.name == NAME);
    let ours = ours.map(|screen| screen.number);
    let mut windows = windows(hyprland)?;
    windows.retain(|(_, screen, _)| Some(*screen) == ours);
    Ok(windows.into_iter().map(|(window, ..)| window).collect())
}

/// Puts each window that is on its screen again where it was there. Those
/// that `were_ours` get their size back on any screen, as Hyprland gives a
/// scratchpad to whichever is left.
pub fn restore(hyprland: &Hyprland, places: &[Place], were_ours: &[String]) -> Result<()> {
    if places.is_empty() {
        return Ok(());
    }
    let screens = Screen::all(hyprland)?;
    for (window, number, area) in windows(hyprland)? {
        let screen = screens.iter().find(|screen| screen.number == number);
        let place = places.iter().find(|place| place.window == window);
        let (Some(screen), Some(place)) = (screen, place) else {
            continue;
        };
        let corner = screen.whole.at;
        let mut wanted = Area {
            at: (corner.0 + place.area.at.0, corner.1 + place.area.at.1),
            size: place.area.size,
        };
        if screen.name != place.screen {
            if !were_ours.contains(&window) {
                continue;
            }
            wanted = wanted.within(screen.free);
        }
        put(hyprland, &window, area, wanted)?;
    }
    Ok(())
}

impl Place {
    pub fn to_json(&self) -> Value {
        let Area { at, size } = self.area;
        json!([self.window, self.screen, [at.0, at.1], [size.0, size.1]])
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        Some(Self {
            window: value[0].as_str()?.to_owned(),
            screen: value[1].as_str()?.to_owned(),
            area: Area {
                at: pair(&value[2])?,
                size: pair(&value[3])?,
            },
        })
    }
}

#[cfg(test)]
#[path = "floating_tests.rs"]
mod tests;
