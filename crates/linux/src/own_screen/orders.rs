//! What Hyprland is told to do, in either of its two languages. Versions
//! that are set up in Lua take only Lua, and older ones have never heard of
//! it.

use std::path::{Path, PathBuf};

use farhand_platform::{Error, Result};
use farhand_proto::ScreenShape;
use serde_json::Value;

use crate::hyprland::{list, tell};

#[derive(Clone)]
pub struct Hyprland {
    pub socket: PathBuf,
    pub lua: bool,
}

pub enum Order<'a> {
    /// How the screen of this name is to be, whether it is there yet or not.
    Shape(&'a str, ScreenShape),
    Create(&'a str),
    Remove(&'a str),
    GoToScreen(&'a str),
    /// Shows a workspace on whichever screen has it. A new one opens on the
    /// screen that has the focus.
    GoToWorkspace(&'a str),
    MoveWorkspace {
        workspace: &'a str,
        screen: &'a str,
    },
    MoveWindow {
        window: &'a str,
        workspace: &'a str,
    },
    /// For windows that float.
    Resize {
        window: &'a str,
        size: (i64, i64),
    },
    Place {
        window: &'a str,
        at: (i64, i64),
    },
}

impl Hyprland {
    /// Finds out which language it speaks.
    pub fn at(socket: &Path) -> Result<Self> {
        Ok(Self {
            socket: socket.to_owned(),
            lua: tell(socket, "/eval local farhand = 1")? == "ok",
        })
    }

    /// An answer other than "ok" is an error in Hyprland's words. Only
    /// `Lost` means that it doesn't answer at all.
    pub fn order(&self, order: &Order) -> Result<()> {
        let command = if self.lua {
            in_lua(order)
        } else {
            in_words(order)
        };
        match tell(&self.socket, &command)? {
            answer if answer == "ok" => Ok(()),
            answer => Err(Error::Failed(format!("Hyprland said: {answer}"))),
        }
    }

    pub fn list(&self, question: &str) -> Result<Vec<Value>> {
        list(&self.socket, question)
    }
}

fn in_lua(order: &Order) -> String {
    match order {
        Order::Shape(name, shape) => format!(
            "/eval hl.monitor({{ output = {}, mode = \"{}x{}@{}\", position = \"auto\", scale = {} }})",
            quoted(name),
            shape.width,
            shape.height,
            shape.fps,
            factor(shape)
        ),
        Order::Create(name) => format!("/output create headless {name}"),
        Order::Remove(name) => format!("/output remove {name}"),
        Order::GoToScreen(name) => {
            format!("/dispatch hl.dsp.focus({{ monitor = {} }})", quoted(name))
        }
        Order::GoToWorkspace(name) => {
            format!("/dispatch hl.dsp.focus({{ workspace = {} }})", quoted(name))
        }
        Order::MoveWorkspace { workspace, screen } => format!(
            "/dispatch hl.dsp.workspace.move({{ workspace = {}, monitor = {} }})",
            quoted(workspace),
            quoted(screen)
        ),
        Order::MoveWindow { window, workspace } => format!(
            "/dispatch hl.dsp.window.move({{ window = {}, workspace = {}, follow = false }})",
            quoted(&format!("address:{window}")),
            quoted(workspace)
        ),
        Order::Resize { window, size } => format!(
            "/dispatch hl.dsp.window.resize({{ window = {}, x = {}, y = {} }})",
            quoted(&format!("address:{window}")),
            size.0,
            size.1
        ),
        Order::Place { window, at } => format!(
            "/dispatch hl.dsp.window.move({{ window = {}, x = {}, y = {} }})",
            quoted(&format!("address:{window}")),
            at.0,
            at.1
        ),
    }
}

fn in_words(order: &Order) -> String {
    match order {
        Order::Shape(name, shape) => format!(
            "/keyword monitor {name},{}x{}@{},auto,{}",
            shape.width,
            shape.height,
            shape.fps,
            factor(shape)
        ),
        Order::Create(name) => format!("/output create headless {name}"),
        Order::Remove(name) => format!("/output remove {name}"),
        Order::GoToScreen(name) => format!("/dispatch focusmonitor {name}"),
        Order::GoToWorkspace(name) => format!("/dispatch workspace {name}"),
        Order::MoveWorkspace { workspace, screen } => {
            format!("/dispatch moveworkspacetomonitor {workspace} {screen}")
        }
        Order::MoveWindow { window, workspace } => {
            format!("/dispatch movetoworkspacesilent {workspace},address:{window}")
        }
        Order::Resize { window, size } => format!(
            "/dispatch resizewindowpixel exact {} {},address:{window}",
            size.0, size.1
        ),
        Order::Place { window, at } => format!(
            "/dispatch movewindowpixel exact {} {},address:{window}",
            at.0, at.1
        ),
    }
}

fn factor(shape: &ScreenShape) -> f64 {
    f64::from(shape.scale) / 100.0
}

/// A person may name a workspace as they like.
fn quoted(text: &str) -> String {
    let mut quoted = String::from('"');
    for letter in text.chars() {
        if matches!(letter, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(if letter.is_control() { ' ' } else { letter });
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
