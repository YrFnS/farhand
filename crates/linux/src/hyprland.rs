//! The few things only Hyprland itself knows, asked over its own socket.
//! Every answer is optional: Hyprland may be older, newer or another desktop.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

const PATIENCE: Duration = Duration::from_millis(500);
const LARGEST: u64 = 4 << 20;

/// The keyboard Hyprland counts as the main one.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MainKeyboard {
    pub rules: String,
    pub model: String,
    pub layout: String,
    pub variant: String,
    pub options: String,
    /// The language it types in now, as its layout names it.
    pub active: String,
}

fn ask(socket: &Path, question: &str) -> Option<Value> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    stream.set_write_timeout(Some(PATIENCE)).ok()?;
    stream.write_all(question.as_bytes()).ok()?;
    let mut answer = Vec::new();
    stream.take(LARGEST).read_to_end(&mut answer).ok()?;
    serde_json::from_slice(&answer).ok()
}

fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

/// The name of the screen the person is working on.
pub fn focused_screen(socket: &Path) -> Option<String> {
    ask(socket, "j/monitors")?
        .as_array()?
        .iter()
        .find(|monitor| monitor["focused"] == true)?["name"]
        .as_str()
        .map(str::to_owned)
}

pub fn main_keyboard(socket: &Path) -> Option<MainKeyboard> {
    let devices = ask(socket, "j/devices")?;
    let keyboard = devices["keyboards"].as_array()?.iter().find(|keyboard| {
        // Our own keyboard would only say what we told it.
        keyboard["main"] == true && !text(keyboard, "name").starts_with("hl-virtual-keyboard")
    })?;
    Some(MainKeyboard {
        rules: text(keyboard, "rules"),
        model: text(keyboard, "model"),
        layout: text(keyboard, "layout"),
        variant: text(keyboard, "variant"),
        options: text(keyboard, "options"),
        active: text(keyboard, "active_keymap"),
    })
}

/// From 0.57 on, Hyprland turns the picture of a rotated screen upright
/// itself. Before, as every other desktop, it hands out what the monitor
/// gets.
pub fn turns_pictures(socket: &Path) -> bool {
    let Some(version) = ask(socket, "j/version") else {
        return true;
    };
    let said = [text(&version, "version"), text(&version, "tag")];
    said.iter()
        .find_map(|said| {
            let mut numbers = said
                .trim_start_matches('v')
                .split(['.', '-'])
                .map_while(|number| number.parse::<u32>().ok());
            Some((numbers.next()?, numbers.next()?))
        })
        .is_none_or(|version| version >= (0, 57))
}

#[cfg(test)]
#[path = "hyprland_tests.rs"]
mod tests;
