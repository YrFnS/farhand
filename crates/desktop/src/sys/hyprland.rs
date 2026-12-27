//! Lines for a person's own Hyprland settings. New versions read them from
//! `hyprland.lua`, versions before that from `hyprland.conf`.

use std::path::Path;

/// One wish, in either language.
#[derive(Clone, Copy)]
pub enum Line {
    /// The key that ends every session. It works while a viewer has asked for
    /// the shortcuts too, and on the lock screen.
    Stop,
    Start,
}

impl Line {
    /// The file this person's Hyprland reads, and the line for it.
    pub fn here(self) -> (&'static str, String) {
        let folder = dirs::config_dir().map(|folder| folder.join("hypr"));
        self.of(folder.as_deref(), &program())
    }

    fn of(self, folder: Option<&Path>, program: &str) -> (&'static str, String) {
        let has = |name| folder.is_some_and(|folder| folder.join(name).is_file());
        if has("hyprland.conf") && !has("hyprland.lua") {
            ("hyprland.conf", self.conf(program))
        } else {
            ("hyprland.lua", self.lua(program))
        }
    }

    fn lua(self, program: &str) -> String {
        let program = program.replace('\\', r"\\").replace('"', "\\\"");
        match self {
            Self::Stop => format!(
                r#"hl.bind("CTRL + ALT + SHIFT + Escape", hl.dsp.exec_cmd("{program} stop"), {{ dont_inhibit = true, locked = true }})"#
            ),
            Self::Start => format!(
                r#"hl.on("hyprland.start", function() hl.exec_cmd("{program} --background") end)"#
            ),
        }
    }

    fn conf(self, program: &str) -> String {
        match self {
            Self::Stop => format!("bindpl = CTRL ALT SHIFT, Escape, exec, {program} stop"),
            Self::Start => format!("exec-once = {program} --background"),
        }
    }
}

/// How a shell finds this very program. By its whole path: Hyprland's `PATH`
/// often lacks the folder it is in, and a key that does nothing says nothing.
fn program() -> String {
    super::program::program().map_or_else(|_| "farhand".into(), |path| quoted(&path))
}

fn quoted(path: &Path) -> String {
    let path = path.to_string_lossy();
    let plain = |letter: char| letter.is_alphanumeric() || "/._-+".contains(letter);
    if path.chars().all(plain) {
        path.into_owned()
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

/// For the end of `farhand --help`.
pub fn help() -> String {
    let program = program();
    format!(
        "\nTo stop with a key on Hyprland, add this to hyprland.lua:\n  {}\nor, in a version that still reads hyprland.conf:\n  {}\n",
        Line::Stop.lua(&program),
        Line::Stop.conf(&program)
    )
}

#[cfg(test)]
#[path = "hyprland_tests.rs"]
mod tests;
