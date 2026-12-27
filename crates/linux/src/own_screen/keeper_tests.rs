use std::process::Command;

use super::*;
use crate::own_screen::OwnScreen;
use crate::testing::{FakeHyprland, Version, eventually};

const SHAPE: ScreenShape = ScreenShape {
    width: 1080,
    height: 2400,
    scale: 200,
    fps: 60,
};

#[test]
fn only_some_news_matters() {
    let window = |address: &str| Some(News::Window(address.into()));
    assert_eq!(read("configreloaded>>\n"), Some(News::Reloaded));
    assert_eq!(read("openwindow>>5b,3,kitty,a, b"), window("0x5b"));
    assert_eq!(read("changefloatingmode>>5b,1"), window("0x5b"));
    assert_eq!(read("movewindowv2>>5b,3,3"), window("0x5b"));
    let opened = Some(News::Scratchpad);
    assert_eq!(read("activespecial>>special:magic,farhand"), opened);
    assert_eq!(read("activespecial>>special:a,b,farhand"), opened);
    assert_eq!(read("activespecial>>special:magic,eDP-1"), None);
    assert_eq!(read("activespecial>>,farhand"), None, "it closed");
    assert_eq!(read("workspacev2>>3,3"), None);
    assert_eq!(read("configreloaded"), None);
}

#[test]
fn a_reload_and_a_large_window_change_nothing() {
    for version in [Version::Words, Version::Lua] {
        let fake = FakeHyprland::new(version, &["eDP-1"]);
        fake.open("1", "0xa");
        let mut idle = Command::new("cat");
        let own = OwnScreen::add(&fake.socket, &SHAPE, &mut idle).unwrap();
        eventually("it listens", || (fake.listeners() == 1).then_some(()));
        let has_shape = |size| {
            eventually("its shape", || {
                (fake.size_of(NAME) == Some((size, "2".into()))).then_some(())
            });
        };
        fake.reload();
        has_shape((1080, 2400));
        // Turned, it is the new shape that stays.
        let turned = ScreenShape {
            width: 2400,
            height: 1080,
            ..SHAPE
        };
        own.reshape(&turned).unwrap();
        fake.reload();
        has_shape((2400, 1080));

        fake.open_floating("1", "0xb", [(1900, 0), (1600, 300)]);
        eventually("it fits", || {
            let area = fake.area_of("0xb");
            (area == Some([(1920, 30), (1200, 300)])).then_some(())
        });
        drop(own);
        let orders = fake.orders().len();
        fake.reload();
        thread::sleep(Duration::from_millis(200));
        assert_eq!(fake.orders().len(), orders, "nobody listens any more");
    }
}

/// Hyprland says no more than that it opened: its windows keep their size.
#[test]
fn a_scratchpad_that_opens_on_the_phone_fits() {
    for version in [Version::Words, Version::Lua] {
        let fake = FakeHyprland::new(version, &["eDP-1"]);
        fake.open("1", "0xa");
        let large = [(100, 100), (1600, 300)];
        fake.fill_scratchpad("0xc", large);
        let mut idle = Command::new("cat");
        let _own = OwnScreen::add(&fake.socket, &SHAPE, &mut idle).unwrap();
        eventually("it listens", || (fake.listeners() == 1).then_some(()));
        assert_eq!(fake.area_of("0xc"), Some(large));
        fake.open_scratchpad(NAME);
        eventually("it fits", || {
            let area = fake.area_of("0xc");
            (area == Some([(1920, 100), (540, 300)])).then_some(())
        });
    }
}
