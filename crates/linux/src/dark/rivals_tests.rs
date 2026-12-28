use std::path::PathBuf;

use super::*;

/// A `/proc` of so many programs.
fn processes(test: &str, names: &[&str]) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("fh-rivals-{}-{test}", std::process::id()));
    for (number, name) in names.iter().enumerate() {
        let process = folder.join(number.to_string());
        fs::create_dir_all(&process).unwrap();
        fs::write(process.join("comm"), format!("{name}\n")).unwrap();
    }
    folder
}

#[test]
fn programs_that_hold_the_colours_are_found() {
    let found = |test, names: &[&str]| find(&processes(test, names));
    // The second is what the system makes of `wl-gammarelay-rs`.
    assert_eq!(found("night", &["bash", "wlsunset"]), Some("wlsunset"));
    assert_eq!(found("long", &["wl-gammarelay-r"]), Some("wl-gammarelay"));
    // It has another way to them, and is in nobody's way.
    assert_eq!(found("other", &["Hyprland", "hyprsunset"]), None);
    assert_eq!(find(Path::new("/no/proc")), None);
}
