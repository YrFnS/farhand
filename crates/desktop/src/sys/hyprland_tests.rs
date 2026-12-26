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
