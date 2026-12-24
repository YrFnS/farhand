use std::path::Path;

use super::*;
use crate::testing::{FakeHyprland, Version};

fn place(vars: &[(&str, &str)]) -> Result<Place> {
    Place::from_vars(|name| {
        vars.iter()
            .find(|var| var.0 == name)
            .map(|var| OsString::from(var.1))
    })
}

#[test]
fn a_display_is_a_name_in_the_runtime_folder_or_a_path() {
    let runtime = ("XDG_RUNTIME_DIR", "/run/user/1");
    let named = place(&[runtime, ("WAYLAND_DISPLAY", "wayland-1")]).unwrap();
    assert_eq!(named.wayland, Path::new("/run/user/1/wayland-1"));
    assert_eq!(named.hyprland, None);
    let whole = place(&[("WAYLAND_DISPLAY", "/tmp/w")]).unwrap();
    assert_eq!(whole.wayland, Path::new("/tmp/w"));
}

#[test]
fn hyprland_is_known_by_its_instance() {
    let found = place(&[
        ("XDG_RUNTIME_DIR", "/run/user/1"),
        ("WAYLAND_DISPLAY", "wayland-1"),
        ("HYPRLAND_INSTANCE_SIGNATURE", "abc_1"),
    ])
    .unwrap();
    assert_eq!(
        found.hyprland.unwrap(),
        Path::new("/run/user/1/hypr/abc_1/.socket.sock")
    );
}

#[test]
fn without_a_desktop_the_error_says_what_to_do() {
    let error = place(&[("XDG_RUNTIME_DIR", "/run/user/1")]).unwrap_err();
    assert!(matches!(&error, Error::Unsupported(text) if text.contains("Start farhand")));
}

#[test]
fn the_only_hyprland_that_runs_is_found_without_a_word() {
    let name = format!("fh-runtime-{}", std::process::id());
    let runtime = env::temp_dir().join(name);
    let start = |instance: &str, display: &str| {
        let folder = runtime.join("hypr").join(instance);
        let fake = FakeHyprland::start(&folder, Version::Lua, &["eDP-1"]);
        std::fs::write(folder.join("hyprland.lock"), format!("7\n{display}\n")).unwrap();
        fake
    };
    // A crash leaves a socket where nobody listens.
    let gone = runtime.join("hypr/a_1_1");
    std::fs::create_dir_all(&gone).unwrap();
    std::fs::write(gone.join("hyprland.lock"), "6\nwayland-0\n").unwrap();
    assert!(only(&runtime).is_none());

    let one = start("b_2_2", "wayland-1");
    let found = only(&runtime).unwrap();
    assert_eq!(found.wayland, runtime.join("wayland-1"));
    assert_eq!(found.hyprland.as_ref(), Some(&one.socket));
    // Nobody can say which of two is meant.
    let _two = start("c_3_3", "wayland-2");
    assert!(only(&runtime).is_none());
    std::fs::remove_dir_all(runtime).unwrap();
}
