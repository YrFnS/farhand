use super::*;
use crate::own_screen::homes::Homes;
use crate::testing::{FakeHyprland, Version};

const FREE: Area = Area {
    at: (100, 30),
    size: (540, 1170),
};

fn area(x: i64, y: i64, width: i64, height: i64) -> Area {
    Area {
        at: (x, y),
        size: (width, height),
    }
}

#[test]
fn a_window_changes_only_as_far_as_it_must() {
    let same = |fits: Area| assert_eq!(fits.within(FREE), fits);
    same(area(100, 30, 540, 1170));
    same(area(200, 300, 100, 100));
    let becomes = |is: Area, wanted: Area| assert_eq!(is.within(FREE), wanted);
    // Too wide, over the right edge, over the top left, and far away.
    becomes(area(300, 200, 800, 600), area(100, 200, 540, 600));
    becomes(area(500, 200, 300, 300), area(340, 200, 300, 300));
    becomes(area(0, 0, 300, 300), area(100, 30, 300, 300));
    becomes(area(9000, 9000, 3000, 3000), area(100, 30, 540, 1170));
}

#[test]
fn floating_windows_fit_the_phone_and_get_their_places_back() {
    for version in [Version::Words, Version::Lua] {
        let fake = FakeHyprland::new(version, &["eDP-1", "DP-2"]);
        fake.open("1", "0xa");
        let large = [(200, 100), (1200, 800)];
        let small = [(40, 40), (300, 200)];
        fake.open_floating("1", "0xb", large);
        fake.open_floating("3", "0xc", small);
        let hyprland = Hyprland::at(&fake.socket).unwrap();
        let homes = Homes::now(&hyprland).unwrap();
        assert_eq!(Homes::from_json(&homes.to_json()), homes);
        hyprland.order(&Order::Create(NAME)).unwrap();
        homes.leave(&hyprland).unwrap();
        // It stands to the right of two of 1920, and is as large for once.
        assert_eq!(fake.area_of("0xb"), Some([(4040, 100), (1200, 800)]));
        let shape = farhand_proto::ScreenShape {
            width: 1080,
            height: 1440,
            scale: 200,
            fps: 60,
        };
        hyprland.order(&Order::Shape(NAME, shape)).unwrap();
        fit(&hyprland, None).unwrap();
        // 540 by 720, less a bar of 30.
        assert_eq!(fake.area_of("0xb"), Some([(3840, 30), (540, 690)]));
        assert_eq!(fake.area_of("0xc"), Some([(3880, 40), (300, 200)]));
        let orders = fake.orders().len();
        fit(&hyprland, None).unwrap();
        assert_eq!(fake.orders().len(), orders, "what fits is left alone");

        homes.come_back(&hyprland).unwrap();
        assert_eq!(fake.area_of("0xb"), Some(large));
        assert_eq!(fake.area_of("0xc"), Some(small));
        assert_eq!(fake.area_of("0xa"), None);
    }
}

/// Hyprland leaves a scratchpad on the first screen, wherever it was before.
#[test]
fn a_scratchpad_is_as_large_as_before_on_any_screen() {
    for version in [Version::Words, Version::Lua] {
        let fake = FakeHyprland::new(version, &["eDP-1", "DP-2"]);
        fake.go_to_monitor("DP-2");
        fake.fill_scratchpad("0xc", [(2000, 100), (1600, 300)]);
        let hyprland = Hyprland::at(&fake.socket).unwrap();
        let homes = Homes::now(&hyprland).unwrap();
        let shape = farhand_proto::ScreenShape {
            width: 1080,
            height: 1440,
            scale: 200,
            fps: 60,
        };
        hyprland.order(&Order::Shape(NAME, shape)).unwrap();
        hyprland.order(&Order::Create(NAME)).unwrap();
        homes.leave(&hyprland).unwrap();
        fake.open_scratchpad(NAME);
        fit(&hyprland, None).unwrap();
        assert_eq!(fake.area_of("0xc"), Some([(3840, 100), (540, 300)]));
        homes.come_back(&hyprland).unwrap();
        assert_eq!(fake.area_of("0xc"), Some([(80, 100), (1600, 300)]));

        // What the person changes at the PC meanwhile stays.
        let homes = Homes {
            floating: homes.floating,
            ..Homes::now(&hyprland).unwrap()
        };
        hyprland.order(&Order::Create(NAME)).unwrap();
        homes.leave(&hyprland).unwrap();
        let (window, size, at) = ("0xc", (700, 500), (900, 400));
        hyprland.order(&Order::Resize { window, size }).unwrap();
        hyprland.order(&Order::Place { window, at }).unwrap();
        homes.come_back(&hyprland).unwrap();
        assert_eq!(fake.area_of("0xc"), Some([at, size]));
    }
}
