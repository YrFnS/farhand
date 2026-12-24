use super::*;
use crate::testing::{FakeHyprland, Version};

const VERSIONS: [Version; 2] = [Version::Words, Version::Lua];

/// Three workspaces with windows on the laptop's screen, and one on another
/// monitor. The person is on the second.
fn at_work(version: Version) -> (FakeHyprland, Hyprland) {
    let fake = FakeHyprland::new(version, &["eDP-1", "DP-2"]);
    fake.go_to("2");
    fake.open("2", "0xb");
    fake.go_to_monitor("eDP-1");
    fake.open("name:mail", "0xc");
    fake.open("1", "0xa");
    fake.open("3", "0xd");
    let hyprland = Hyprland::at(&fake.socket).unwrap();
    assert_eq!(hyprland.lua, version == Version::Lua);
    (fake, hyprland)
}

fn leave(hyprland: &Hyprland) -> Homes {
    let homes = Homes::now(hyprland).unwrap();
    hyprland.order(&Order::Create(NAME)).unwrap();
    homes.leave(hyprland).unwrap();
    homes
}

#[test]
fn everything_goes_to_the_phone_and_comes_back() {
    for version in VERSIONS {
        let (fake, hyprland) = at_work(version);
        let before = fake.picture();
        assert_eq!(
            before,
            "eDP-1* shows 3\nDP-2 shows 2\n1 on eDP-1: 0xa\n2 on DP-2: 0xb\n3 on eDP-1: 0xd\n\
             name:mail on eDP-1: 0xc"
        );
        let homes = leave(&hyprland);
        // No number is taken by an empty screen, so every shortcut leads to
        // the phone.
        assert_eq!(
            fake.picture(),
            "eDP-1 shows name:farhand-eDP-1\nDP-2 shows name:farhand-DP-2\nfarhand* shows 3\n\
             1 on farhand: 0xa\n2 on farhand: 0xb\n3 on farhand: 0xd\n\
             name:farhand-DP-2 on DP-2:\nname:farhand-eDP-1 on eDP-1:\nname:mail on farhand: 0xc"
        );
        homes.come_back(&hyprland).unwrap();
        assert_eq!(fake.picture(), before);
    }
}

#[test]
fn the_person_goes_on_where_they_were_on_the_phone() {
    for version in VERSIONS {
        let (fake, hyprland) = at_work(version);
        let homes = leave(&hyprland);
        fake.go_to("2");
        homes.come_back(&hyprland).unwrap();
        assert_eq!(
            fake.picture(),
            "eDP-1 shows 3\nDP-2* shows 2\n1 on eDP-1: 0xa\n2 on DP-2: 0xb\n3 on eDP-1: 0xd\n\
             name:mail on eDP-1: 0xc"
        );
    }
}

#[test]
fn what_was_opened_meanwhile_isnt_lost() {
    for version in VERSIONS {
        let (fake, hyprland) = at_work(version);
        let homes = leave(&hyprland);
        // On the phone, on a workspace that is new.
        fake.open("7", "0xe");
        // On the laptop itself, by someone who came to it.
        fake.go_to_monitor("eDP-1");
        fake.open("name:farhand-eDP-1", "0xf");
        homes.come_back(&hyprland).unwrap();
        assert_eq!(
            fake.picture(),
            "eDP-1* shows 7\nDP-2 shows 2\n1 on eDP-1: 0xa\n2 on DP-2: 0xb\n3 on eDP-1: 0xd\n\
             7 on eDP-1: 0xe 0xf\nname:mail on eDP-1: 0xc"
        );
    }
}

#[test]
fn an_empty_workspace_is_shown_again() {
    for version in VERSIONS {
        let (fake, hyprland) = at_work(version);
        fake.go_to("9");
        let before = fake.picture();
        let homes = leave(&hyprland);
        fake.go_to("1");
        homes.come_back(&hyprland).unwrap();
        assert!(fake.picture().starts_with("eDP-1* shows 1\nDP-2 shows 2\n"));
        fake.go_to("9");
        assert_eq!(fake.picture(), before);
        // And when it is still empty at the end.
        leave(&hyprland).come_back(&hyprland).unwrap();
        assert_eq!(fake.picture(), before);
    }
}

#[test]
fn a_monitor_that_was_pulled_out_meanwhile_is_no_trouble() {
    for version in VERSIONS {
        let (fake, hyprland) = at_work(version);
        let homes = leave(&hyprland);
        hyprland.order(&Order::Remove("DP-2")).unwrap();
        homes.come_back(&hyprland).unwrap();
        assert_eq!(
            fake.picture(),
            "eDP-1* shows 3\n1 on eDP-1: 0xa\n2 on eDP-1: 0xb\n3 on eDP-1: 0xd\n\
             name:mail on eDP-1: 0xc"
        );
    }
}

#[test]
fn what_nobody_remembers_is_still_cleared_up() {
    for version in VERSIONS {
        let (fake, hyprland) = at_work(version);
        assert!(!Homes::were_left(&hyprland).unwrap());
        leave(&hyprland);
        assert!(Homes::were_left(&hyprland).unwrap());
        // Which monitor each was on is lost, and the windows aren't.
        Homes::default().come_back(&hyprland).unwrap();
        let picture = fake.picture();
        assert!(picture.starts_with("eDP-1* shows 3\n"), "{picture}");
        assert!(picture.contains("2 on eDP-1: 0xb"), "{picture}");
        assert!(!picture.contains("farhand* shows"), "{picture}");
    }
}

#[test]
fn a_note_keeps_everything() {
    let (_fake, hyprland) = at_work(Version::Lua);
    let homes = Homes::now(&hyprland).unwrap();
    let last = homes.screens.last().unwrap();
    assert_eq!((last.0.as_str(), last.1.as_str()), ("eDP-1", "3"));
    assert_eq!(homes.workspaces.len(), 4);
    assert_eq!(Homes::from_json(&homes.to_json()), homes);
}
