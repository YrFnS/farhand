//! Lines for a person's own Hyprland settings. New versions read them from
//! `hyprland.lua`, versions before that from `hyprland.conf`.

use std::path::Path;

/// One wish in both languages.
pub struct Line {
    lua: &'static str,
    conf: &'static str,
}

/// It works while a viewer has asked for the shortcuts too, and on the lock
/// screen.
pub const STOP: Line = Line {
    lua: r#"hl.bind("CTRL + ALT + SHIFT + Escape", hl.dsp.exec_cmd("farhand stop"), { dont_inhibit = true, locked = true })"#,
    conf: "bindpl = CTRL ALT SHIFT, Escape, exec, farhand stop",
};

pub const START: Line = Line {
    lua: r#"hl.on("hyprland.start", function() hl.exec_cmd("farhand --background") end)"#,
    conf: "exec-once = farhand --background",
};

impl Line {
    /// The file this person's Hyprland reads, and the line for it.
    pub fn here(&self) -> (&'static str, &'static str) {
        let folder = dirs::config_dir().map(|folder| folder.join("hypr"));
        self.of(folder.as_deref())
    }

    fn of(&self, folder: Option<&Path>) -> (&'static str, &'static str) {
        let has = |name| folder.is_some_and(|folder| folder.join(name).is_file());
        if has("hyprland.conf") && !has("hyprland.lua") {
            ("hyprland.conf", self.conf)
        } else {
            ("hyprland.lua", self.lua)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_line_fits_the_file_that_is_there() {
        let folder = std::env::temp_dir().join(format!("farhand-hypr-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(STOP.of(None), ("hyprland.lua", STOP.lua));
        assert_eq!(STOP.of(Some(&folder)), ("hyprland.lua", STOP.lua));
        fs::write(folder.join("hyprland.conf"), "").unwrap();
        assert_eq!(STOP.of(Some(&folder)), ("hyprland.conf", STOP.conf));
        fs::write(folder.join("hyprland.lua"), "").unwrap();
        assert_eq!(START.of(Some(&folder)), ("hyprland.lua", START.lua));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_help_has_the_same_lines() {
        assert!(crate::cli::HELP.contains(STOP.lua) && crate::cli::HELP.contains(STOP.conf));
    }
}
