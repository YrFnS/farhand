//! What `scripts/linux.sh` tells people. Apart from the other tests, because a
//! program that starts holds their open files for a moment.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, reason = "a test may stop at what is wrong")]

use std::path::Path;
use std::process::Command;

const PROGRAM: &str = env!("CARGO_BIN_EXE_farhand");

/// What a function of `scripts/linux.sh` says, with a stand-in for `ffmpeg`.
/// The program is the one that these tests can ask for its help.
fn script(settings: &Path, ffmpeg: &str, function: &str) -> String {
    let script = include_str!("../../../scripts/linux.sh");
    let (functions, _) = script.split_once("# --- Here it begins").unwrap();
    let done = Command::new("bash")
        .arg("-c")
        .arg(format!(
            "{functions}\nprogram='{PROGRAM}'\nffmpeg() {{ {ffmpeg}; }}\n{function}"
        ))
        .env("XDG_CONFIG_HOME", settings)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
    String::from_utf8(done.stdout).unwrap()
}

#[test]
fn the_script_and_the_help_have_the_same_lines_for_hyprland() {
    let settings = std::env::temp_dir().join(format!("farhand-script-{}", std::process::id()));
    let folder = settings.join("hypr");
    std::fs::create_dir_all(&folder).unwrap();
    let help = Command::new(PROGRAM).arg("--help").output().unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    let key = || {
        let said = script(&settings, "true", "name_hyprland_lines");
        let (file, line) = (said.lines().next().unwrap(), said.lines().nth(1).unwrap());
        assert!(help.contains(line), "{line}");
        (file.contains("hyprland.lua"), line.contains("hl.bind"))
    };
    assert_eq!(key(), (true, true));
    std::fs::write(folder.join("hyprland.conf"), "").unwrap();
    assert_eq!(key(), (false, false));
    std::fs::write(folder.join("hyprland.lua"), "").unwrap();
    assert_eq!(key(), (true, true));
    std::fs::remove_dir_all(settings).unwrap();
}

#[test]
fn only_a_driver_that_is_too_old_is_named() {
    let said = |ffmpeg| script(Path::new("/nowhere"), ffmpeg, "name_old_driver");
    let old = "echo 'Driver does not support the required nvenc API version. Required: 13.1'
        echo 'The minimum required Nvidia driver for nvenc is 610.00 or newer'; return 1";
    assert!(said(old).contains("(it wants 610.00)"));
    assert_eq!(said("true"), "");
    assert_eq!(said("echo 'No capable devices found'; return 1"), "");
}

#[test]
fn each_line_of_the_check_is_in_its_file_at_once() {
    let file = std::env::temp_dir().join(format!("farhand-kept-{}", std::process::id()));
    std::fs::write(&file, "from the last time\n").unwrap();
    let name = file.display();
    let steps =
        format!("{{ say 'now: one'; sleep 0.3; cat '{name}'; say 'now: two'; }} | kept '{name}'");
    let said = script(Path::new("/nowhere"), "true", &steps);
    assert_eq!(said, "now: one\nnow: one\nnow: two\n");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), said);
    std::fs::remove_file(file).unwrap();
}
