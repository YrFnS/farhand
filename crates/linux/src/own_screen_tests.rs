use std::io::Cursor;

use farhand_platform::{CaptureOptions, Frame, InputSink, ScreenCapture};
use farhand_proto::InputEvent;

use super::*;
use crate::desktop::LinuxDesktop;
use crate::testing::{FakeHyprland, Sway, Version, Window, eventually, near, need};

const PHONE: ScreenShape = ScreenShape {
    width: 1080,
    height: 2400,
    scale: 200,
    fps: 60,
};

/// It hears the end of its input, and does nothing then. What a real one
/// does is tried with [`mind`] itself, and in the end-to-end check.
fn idle() -> Command {
    Command::new("cat")
}

#[test]
fn shapes_are_ones_that_hyprland_takes() {
    let fit = |width, height, scale| {
        let shape = ScreenShape {
            width,
            height,
            scale,
            fps: 60,
        };
        let fit = fitting(&shape);
        assert!(fit.width.is_multiple_of(2) && fit.height.is_multiple_of(2));
        for side in [fit.width, fit.height] {
            let units = f64::from(side) * 100.0 / f64::from(fit.scale);
            assert!(units.fract() == 0.0, "{fit:?}");
        }
        assert!(fit.width <= width && width - fit.width < 40, "{fit:?}");
        (fit.width, fit.height, fit.scale)
    };
    assert_eq!(fit(1080, 2400, 200), (1080, 2400, 200));
    assert_eq!(fit(1440, 3120, 225), (1440, 3114, 225));
    assert_eq!(fit(1079, 2297, 183), (1078, 2296, 175));
    for scale in 50..=500 {
        fit(1081, 2341, scale);
    }
}

#[test]
fn it_comes_in_shape_turns_and_goes() {
    for version in [Version::Words, Version::Lua] {
        let fake = FakeHyprland::new(version, &["eDP-1"]);
        fake.open("1", "0xa");
        let before = fake.picture();
        let own = OwnScreen::add(&fake.socket, &PHONE, &mut idle()).unwrap();
        assert_eq!(fake.size_of(NAME), Some(((1080, 2400), "2".into())));
        assert!(fake.picture().contains("1 on farhand: 0xa"));
        // It never had another shape.
        let orders = fake.orders();
        let at = |part: &str| orders.iter().position(|order| order.contains(part));
        assert!(at("monitor").unwrap() < at("output create").unwrap());

        let moved = orders.len();
        let turned = ScreenShape {
            width: 2400,
            height: 1080,
            ..PHONE
        };
        own.reshape(&turned).unwrap();
        assert_eq!(fake.size_of(NAME), Some(((2400, 1080), "2".into())));
        assert_eq!(fake.orders().len(), moved + 1, "no window was touched");

        // What the minder gets to read, and does with it.
        let homes = r#"{"screens":[["eDP-1","1"]],"workspaces":[["1","eDP-1"]]}"#;
        let lua = version == Version::Lua;
        let socket = fake.socket.display();
        let note = format!(r#"{{"socket":"{socket}","lua":{lua},"homes":{homes}}}"#);
        mind(Cursor::new(note + "\n"));
        assert_eq!(fake.picture(), before);
        drop(own);
    }
}

/// It is slow to answer while a monitor comes or goes, which is just when a
/// person sits down at the PC again.
#[test]
fn a_busy_hyprland_gets_everything_back_later() {
    // Wherever on the way back it begins to be busy.
    for before in 0..10 {
        let fake = FakeHyprland::new(Version::Words, &["eDP-1", "DP-2"]);
        fake.open("1", "0xa");
        fake.open("3", "0xb");
        let picture = fake.picture();
        let hyprland = Hyprland::at(&fake.socket).unwrap();
        let homes = Homes::now(&hyprland).unwrap().to_json();
        let own = OwnScreen::add(&fake.socket, &PHONE, &mut idle()).unwrap();
        let socket = fake.socket.display();
        let note = format!(r#"{{"socket":"{socket}","lua":false,"homes":{homes}}}"#);
        fake.be_busy_after(before, 4);
        mind(Cursor::new(note + "\n"));
        assert_eq!(fake.picture(), picture, "busy after {before} questions");
        drop(own);
    }
}

#[test]
fn a_minder_that_was_told_nothing_does_nothing() {
    let fake = FakeHyprland::new(Version::Lua, &["eDP-1"]);
    let own = OwnScreen::add(&fake.socket, &PHONE, &mut idle()).unwrap();
    let picture = fake.picture();
    mind(Cursor::new(""));
    mind(Cursor::new("{\"socket\":"));
    assert_eq!(fake.picture(), picture);
    drop(own);
}

#[test]
fn what_an_earlier_farhand_left_is_taken_away() {
    let fake = FakeHyprland::new(Version::Lua, &["eDP-1"]);
    fake.open("1", "0xa");
    let before = fake.picture();
    drop(OwnScreen::add(&fake.socket, &PHONE, &mut idle()).unwrap());
    assert!(fake.picture().contains(NAME));
    tidy(&fake.socket).unwrap();
    assert_eq!(fake.picture(), before);

    // One that is asked for a screen first does so too.
    drop(OwnScreen::add(&fake.socket, &PHONE, &mut idle()).unwrap());
    drop(OwnScreen::add(&fake.socket, &PHONE, &mut idle()).unwrap());
    assert_eq!(fake.picture().matches("farhand* shows").count(), 1);

    // Nothing to do is nothing done.
    tidy(&fake.socket).unwrap();
    let count = fake.orders().len();
    tidy(&fake.socket).unwrap();
    assert_eq!(fake.orders().len(), count + 1, "it only asked");
}

#[test]
fn what_goes_wrong_is_said() {
    let nowhere = Path::new("/nowhere");
    let added = OwnScreen::add(nowhere, &PHONE, &mut idle());
    assert!(matches!(added.err(), Some(Error::Lost(_))));

    let fake = FakeHyprland::new(Version::Lua, &["eDP-1"]);
    let added = OwnScreen::add(&fake.socket, &PHONE, &mut Command::new("/no/such"));
    let why = added.err().unwrap().to_string();
    assert!(why.contains("helper can't start"), "{why}");
    assert!(
        !fake.picture().contains(NAME),
        "it wouldn't have gone again"
    );
}

/// The rest of farhand on a screen that comes, turns and goes. The answers of
/// Hyprland are made up, and the screen is one that Sway really has. Sway
/// alone names it, so it isn't called [`NAME`] here.
#[test]
fn it_can_be_looked_at_and_pressed() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 1280x720");
    let fake = FakeHyprland::start(&sway.folder, Version::Lua, &["HEADLESS-1"]);
    let ipc = sway.folder.join("ipc");
    let mode = std::sync::Mutex::new(String::new());
    fake.on_order(move |order| {
        let tell = |words: &str| {
            let mut swaymsg = Command::new("swaymsg");
            let done = swaymsg.env("SWAYSOCK", &ipc).args(["-q", "--", words]);
            assert!(done.status().unwrap().success(), "{words}");
        };
        let shape = |size: &str| tell(&format!("output HEADLESS-2 mode {size} scale 2"));
        let mut mode = mode.lock().unwrap();
        if let Some(rule) = order.split("mode = \"").nth(1) {
            let was = std::mem::replace(&mut *mode, rule.split('@').next().unwrap().into());
            if !was.is_empty() {
                shape(&mode);
            }
        } else if order.contains("output create") {
            tell("create_output");
            shape(&mode);
        } else if order.contains("output remove") {
            tell("output HEADLESS-2 unplug");
        }
    });
    let mut place = sway.place.clone();
    place.hyprland = Some(fake.socket.clone());
    let desktop = LinuxDesktop::at(place, 0);
    assert!(desktop.makes_screens() && !sway.desktop().makes_screens());
    let mut input = desktop.open_input().unwrap();
    desktop.shape_screen(&PHONE, &mut idle()).unwrap();

    let screens = desktop.screens().unwrap();
    let screen = screens.iter().find(|s| s.name == "HEADLESS-2").unwrap();
    assert_eq!((screen.width, screen.height), (1080, 2400));
    let mut window = Window::open(&sway.place, "HEADLESS-2");
    window.wait_for_size((540, 1200));
    window.fill(0x20_60_A0);
    let options = CaptureOptions {
        screen: screen.id,
        max_fps: 60,
    };
    let mut capture = desktop.open_capture(&options, true).unwrap();
    let size = |frame: &Frame| (frame.width, frame.height);
    let soon = Duration::from_secs(2);
    let first = capture.next_frame(soon).unwrap().unwrap();
    assert_eq!(size(&first), (1080, 2400));
    let mut press = |x, y| {
        let screen = screen.id;
        input.send(&InputEvent::PointerTo { screen, x, y }).unwrap();
    };
    press(0.5, 0.25);
    // In units, of which each is two pixels.
    window.see(|seen| seen.iter().any(|s| near(s, 270.0, 300.0)));

    let turned = ScreenShape {
        width: 2400,
        height: 1080,
        ..PHONE
    };
    desktop.shape_screen(&turned, &mut idle()).unwrap();
    window.wait_for_size((1200, 540));
    window.fill(0x20_60_A0);
    eventually("a turned picture", || {
        let frame = capture.next_frame(soon).unwrap()?;
        (size(&frame) == (2400, 1080)).then_some(())
    });
    press(0.5, 0.25);
    window.see(|seen| seen.iter().any(|s| near(s, 600.0, 135.0)));

    // The minder of this test does nothing, so the next start tidies up.
    desktop.remove_screen();
    desktop.tidy_screens().unwrap();
    let lost = loop {
        if let Err(lost) = capture.next_frame(soon) {
            break lost;
        }
    };
    assert!(matches!(lost, Error::Lost(_)), "{lost}");
    assert_eq!(desktop.screens().unwrap().len(), 1);
}

#[test]
fn another_desktop_says_that_it_cant() {
    need!("sway", "swaymsg");
    let desktop = Sway::start("").desktop();
    let why = desktop.shape_screen(&PHONE, &mut idle()).unwrap_err();
    assert!(matches!(why, Error::Unsupported(_)));
    desktop.tidy_screens().unwrap();
    desktop.remove_screen();
}
