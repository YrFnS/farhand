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
    std::env::current_exe().map_or_else(|_| "farhand".into(), |path| quoted(&path))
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
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_line_fits_the_file_that_is_there() {
        let folder = std::env::temp_dir().join(format!("farhand-hypr-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = |line: Line, folder| line.of(folder, "/opt/farhand");
        let lua = (
            "hyprland.lua",
            r#"hl.bind("CTRL + ALT + SHIFT + Escape", hl.dsp.exec_cmd("/opt/farhand stop"), { dont_inhibit = true, locked = true })"#.to_owned(),
        );
        assert_eq!(file(Line::Stop, None), lua);
        assert_eq!(file(Line::Stop, Some(&folder)), lua);
        fs::write(folder.join("hyprland.conf"), "").unwrap();
        let conf = "bindpl = CTRL ALT SHIFT, Escape, exec, /opt/farhand stop".to_owned();
        assert_eq!(file(Line::Stop, Some(&folder)), ("hyprland.conf", conf));
        fs::write(folder.join("hyprland.lua"), "").unwrap();
        assert_eq!(file(Line::Stop, Some(&folder)), lua);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn it_names_this_very_program() {
        let here = std::env::current_exe().unwrap();
        for line in [Line::Stop, Line::Start] {
            assert!(line.here().1.contains(here.to_str().unwrap()));
        }
        assert!(help().contains(here.to_str().unwrap()));
    }

    #[test]
    fn odd_folders_stay_one_word_for_the_shell() {
        assert_eq!(quoted(Path::new("/a/b-c/farhand")), "/a/b-c/farhand");
        assert_eq!(quoted(Path::new("/my apps/farhand")), "'/my apps/farhand'");
        assert_eq!(quoted(Path::new("/it's/farhand")), r"'/it'\''s/farhand'");
        let line = Line::Start.lua(&quoted(Path::new("/a\"b/farhand")));
        assert!(line.contains(r#"exec_cmd("'/a\"b/farhand' --background")"#));
    }
}
