use super::*;

fn monitor(device: &str, x: i32) -> Monitor {
    Monitor {
        device: device.into(),
        rect: Rect {
            x,
            y: 0,
            width: 100,
            height: 50,
        },
        primary: x == 0,
    }
}

fn named(device: &str, name: &str, path: &str) -> Named {
    Named {
        device: device.into(),
        name: name.into(),
        path: path.into(),
    }
}

#[test]
fn a_monitor_keeps_its_number_when_it_comes_back_elsewhere() {
    let mut known = Vec::new();
    let both = [monitor("D1", 0), monitor("D2", 100)];
    let names = [named("D1", "Dell", "path-a"), named("D2", "LG ", "path-b")];
    let first = name(&both, &names, &mut known);
    assert_eq!(first[1].id, ScreenId(1));
    assert_eq!(first[1].name, "LG");
    // The first is unplugged, and the other takes over its device name.
    let alone = name(&both[..1], &[named("D1", "LG", "path-b")], &mut known);
    assert_eq!(alone[0].id, ScreenId(1));
    let new = name(&both[..1], &[named("D1", "", "path-c")], &mut known);
    assert_eq!((new[0].id, new[0].name.as_str()), (ScreenId(2), "Screen 3"));
}

#[test]
fn a_monitor_that_windows_has_no_name_for_still_counts() {
    let places = name(&[monitor("D1", 0)], &[], &mut Vec::new());
    assert_eq!(places[0].name, "Screen 1");
    assert_eq!(places[0].device, "D1");
}

/// As while Windows shows its lock screen.
#[test]
fn a_monitor_keeps_its_number_while_windows_tells_no_names() {
    let both = || vec![monitor("D1", 0), monitor("D2", 100)];
    let names = vec![named("D1", "Dell", "path-a"), named("D2", "LG", "path-b")];
    let mut state = State::default();
    state.update(both(), names);
    let before = Arc::clone(&state.places);
    state.update(both(), Vec::new());
    assert_eq!(state.places, before);
}
