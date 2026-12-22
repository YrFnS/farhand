use farhand_platform::{Error, Result};
use farhand_proto::Screen;

use crate::hyprland;
use crate::outputs::{Names, Outputs};
use crate::place::Place;
use crate::wire::Link;

pub fn list(place: &Place, names: &Names) -> Result<Vec<Screen>> {
    let mut link = Link::open(place, ())?;
    let mut outputs = Outputs::default();
    let infos: Vec<_> = outputs
        .refresh(&mut link)?
        .iter()
        .map(|output| output.info())
        // A screen that is switched off has no mode.
        .filter(|info| info.mode.0 > 0 && info.mode.1 > 0)
        .collect();
    if infos.is_empty() {
        return Err(Error::Failed(
            "This PC has no screen that is on. Turn one on, or add a virtual one in Hyprland."
                .into(),
        ));
    }
    let focused = place.hyprland.as_deref().and_then(hyprland::focused_screen);
    let primary = focused
        .and_then(|name| infos.iter().position(|info| info.name == name))
        .unwrap_or(0);
    Ok(infos
        .iter()
        .enumerate()
        .map(|(at, info)| {
            let (width, height) = info.size();
            Screen {
                id: names.id(&info.name),
                name: info.name.clone(),
                width,
                height,
                primary: at == primary,
            }
        })
        .collect())
}

#[cfg(test)]
#[path = "screens_tests.rs"]
mod tests;
