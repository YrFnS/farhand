use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::thread::sleep;

use super::*;
use crate::testing::eventually;

#[path = "dark/stand_in_tests.rs"]
mod stand_in;
use stand_in::StandIn;

fn place(wayland: PathBuf) -> Place {
    Place {
        wayland,
        hyprland: None,
        pipewire: None,
    }
}

fn black_out(desktop: &StandIn) -> (Result<Blackout>, Receiver<Error>) {
    let (told, hears) = channel();
    let on_light = Box::new(move |why| told.send(why).unwrap());
    let place = place(desktop.socket.clone());
    (Blackout::start(&place, on_light), hears)
}

#[test]
fn every_screen_is_dark_until_it_is_dropped() {
    let desktop = StandIn::start("all", &["DP-1", "HDMI-A-1", "HEADLESS-2", "farhand"]);
    let (dark, hears) = black_out(&desktop);
    let dark = dark.unwrap();
    // The last two are no monitors.
    assert_eq!(desktop.dark(), ["DP-1", "HDMI-A-1"]);
    drop(dark);
    assert!(desktop.dark().is_empty());
    // A desktop on which nothing moves draws itself anew only for a ramp.
    assert_eq!(desktop.last("DP-1"), [0, 0x8080, 0xFFFF]);
    assert!(hears.try_recv().is_err());
}

#[test]
fn a_monitor_that_comes_later_is_dark_too_and_one_that_goes_ends_nothing() {
    let desktop = StandIn::start("plugs", &["DP-1", "DP-2"]);
    let (dark, hears) = black_out(&desktop);
    let _dark = dark.unwrap();
    desktop.plug("DP-3");
    eventually("the new one is dark", || {
        (desktop.dark().len() == 3).then_some(())
    });
    desktop.unplug("DP-2");
    sleep(GRACE + Duration::from_millis(300));
    assert!(hears.try_recv().is_err());
    assert_eq!(desktop.dark(), ["DP-1", "DP-3"]);
}

#[test]
fn one_that_stays_light_undoes_the_rest_and_says_why() {
    let desktop = StandIn::start("refuses", &["DP-1", "DP-2"]);
    desktop.refuse("DP-2");
    let (dark, _) = black_out(&desktop);
    let why = dark.err().unwrap().to_string();
    assert!(why.contains("DP-2") && why.contains("night light"), "{why}");
    eventually("the other lights up", || {
        desktop.dark().is_empty().then_some(())
    });
}

#[test]
fn one_that_lights_up_is_told_while_the_rest_stays_dark() {
    let desktop = StandIn::start("fails", &["DP-1", "DP-2"]);
    let (dark, hears) = black_out(&desktop);
    let dark = dark.unwrap();
    desktop.fail("DP-1");
    let why = hears.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(why.to_string().contains("DP-1"));
    // Whoever hears of it locks the PC first.
    assert_eq!(desktop.dark(), ["DP-2"]);
    drop(dark);
    eventually("it lights up", || desktop.dark().is_empty().then_some(()));
}

/// Where the program that is killed finds its desktop.
const DESKTOP: &str = "FARHAND_TEST_DARK";

/// Not a check. The one below runs it as a second process.
#[test]
#[ignore = "it is the one that is killed"]
fn the_one_that_crashes() {
    let Some(wayland) = std::env::var_os(DESKTOP) else {
        return;
    };
    let _dark = Blackout::start(&place(wayland.into()), Box::new(|_| {})).unwrap();
    loop {
        std::thread::park();
    }
}

#[test]
fn a_crash_never_leaves_them_dark() {
    let desktop = StandIn::start("crash", &["DP-1"]);
    let mut program = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "dark::tests::the_one_that_crashes", "--ignored"])
        .env(DESKTOP, &desktop.socket)
        .spawn()
        .unwrap();
    eventually("it is dark", || (desktop.dark() == ["DP-1"]).then_some(()));
    program.kill().unwrap();
    program.wait().unwrap();
    eventually("it lights up", || desktop.dark().is_empty().then_some(()));
}
