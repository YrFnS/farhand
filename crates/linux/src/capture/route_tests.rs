use super::*;

fn screen(mode: (u32, u32), transform: Transform) -> OutputInfo {
    OutputInfo {
        name: "test".into(),
        mode,
        refresh: 60_000,
        transform,
        logical: None,
        position: (0, 0),
    }
}

#[test]
fn a_picture_the_desktop_turned_is_left_alone() {
    let wide = screen((1920, 1080), Transform::_90);
    // Hyprland's version isn't always known, but a tall picture is.
    for upright in [false, true] {
        assert_eq!(turn(&wide, (1080, 1920), upright), Transform::Normal);
        assert_eq!(turn(&wide, (1920, 1080), upright), Transform::_90);
    }
}

#[test]
fn without_a_shape_to_go_by_the_version_decides() {
    for (mode, transform) in [
        ((1920, 1080), Transform::_180),
        ((1920, 1080), Transform::Flipped),
        ((1000, 1000), Transform::_270),
    ] {
        let screen = screen(mode, transform);
        assert_eq!(turn(&screen, mode, false), transform);
        assert_eq!(turn(&screen, mode, true), Transform::Normal);
    }
}
