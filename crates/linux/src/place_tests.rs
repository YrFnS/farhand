use std::path::Path;

use super::*;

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
