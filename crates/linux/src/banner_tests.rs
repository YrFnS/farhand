use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use farhand_platform::{CaptureOptions, Frame, Pixels, ScreenCapture};
use farhand_proto::{InputEvent, Key, PointerButton};

use super::*;
use crate::desktop::LinuxDesktop;
use crate::testing::{Seen, Sway, Window, desk, eventually, need};

const RED: u32 = 0xC0_20_10;
const SOON: Duration = Duration::from_secs(5);

fn sheet(width: u32, height: u32, scale: u32, colour: u32) -> BannerPicture {
    let pixel = (colour | 0xFF00_0000).to_le_bytes();
    BannerPicture {
        width: width * scale,
        height: height * scale,
        scale,
        pixels: pixel.repeat((width * height * scale * scale) as usize),
    }
}

fn banner(desktop: &LinuxDesktop) -> (Banner, Receiver<BannerEvent>) {
    let (send, events) = channel();
    let banner = desktop
        .open_banner("test-strip", Box::new(move |event| _ = send.send(event)))
        .unwrap();
    (banner, events)
}

/// One pixel of a screen as it is now.
fn at(sway: &Sway, screen: usize, x: usize, y: usize) -> u32 {
    let desktop = sway.desktop();
    let options = CaptureOptions {
        screen: desktop.screens().unwrap()[screen].id,
        max_fps: 60,
        pointer: false,
    };
    let mut capture = desktop.open_capture(&options, true).unwrap();
    let frame: Frame = capture.next_frame(SOON).unwrap().unwrap();
    let Pixels::Cpu(pixels) = &frame.pixels else {
        panic!("not in memory");
    };
    let start = y * pixels.planes[0].stride + x * 4;
    let bytes = &(*pixels.bytes).as_ref()[start..start + 4];
    u32::from_le_bytes(bytes.try_into().unwrap()) & 0xFF_FF_FF
}

fn becomes(sway: &Sway, screen: usize, place: (usize, usize), colour: u32) {
    eventually("the colour", || {
        (at(sway, screen, place.0, place.1) == colour).then_some(())
    });
}

#[test]
fn it_is_above_a_full_screen_window_and_leaves_it_the_keyboard() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.window.fill(0xFF_FF_FF);
    let (banner, events) = banner(&desk.sway.desktop());
    assert_eq!(events.recv_timeout(SOON), Ok(BannerEvent::Scale(1)));
    // Nothing to see before there is something to show.
    assert_eq!(at(&desk.sway, 0, 640, 20), 0xFF_FF_FF);
    banner.show(sheet(300, 30, 1, RED));
    becomes(&desk.sway, 0, (640, 20), RED);
    assert_eq!(at(&desk.sway, 0, 640 - 151, 20), 0xFF_FF_FF);
    assert_eq!(at(&desk.sway, 0, 640 - 149, 20), RED);

    desk.key(Key::A, true);
    desk.key(Key::A, false);
    desk.window
        .see(|seen| seen.iter().any(|s| matches!(s, Seen::Key(30, false, _))));

    let (x, y) = (640.0 / 1280.0, 14.0 / 720.0);
    desk.to(x, y);
    for down in [true, false] {
        let button = PointerButton::Left;
        desk.send(InputEvent::Button { button, down });
    }
    desk.to(0.5, 0.9);
    let mut seen = Vec::new();
    while seen.last() != Some(&BannerEvent::Left) {
        seen.push(events.recv_timeout(SOON).unwrap());
    }
    // The strip is 300 wide and starts 4 below the edge.
    assert_eq!(seen[0], BannerEvent::Pointer(150.0, 10.0));
    let buttons = [BannerEvent::Button(true), BannerEvent::Button(false)];
    assert!(seen.windows(2).any(|two| two == buttons), "{seen:?}");

    // A longer text makes it wider, and it stays in the middle.
    banner.show(sheet(400, 30, 1, 0x20_20_C0));
    becomes(&desk.sway, 0, (640 - 199, 20), 0x20_20_C0);
    drop(banner);
    becomes(&desk.sway, 0, (640, 20), 0xFF_FF_FF);
}

#[test]
fn every_screen_has_it_also_one_that_comes_later() {
    need!("sway", "swaymsg");
    let sway =
        Sway::start("output HEADLESS-1 mode 800x600\noutput HEADLESS-2 mode 1600x1200 scale 2");
    let (banner, events) = banner(&sway.desktop());
    assert_eq!(events.recv_timeout(SOON), Ok(BannerEvent::Scale(1)));
    banner.show(sheet(200, 30, 1, RED));
    becomes(&sway, 0, (400, 20), RED);

    sway.tell("create_output");
    assert_eq!(events.recv_timeout(SOON), Ok(BannerEvent::Scale(2)));
    banner.show(sheet(200, 30, 2, RED));
    // 800 by 600 units there, and two pixels each.
    becomes(&sway, 1, (800, 40), RED);
    becomes(&sway, 0, (400, 20), RED);
    sway.tell("output HEADLESS-2 unplug");
    becomes(&sway, 0, (400, 20), RED);
    let _window = Window::open(&sway.place, "HEADLESS-1");
    becomes(&sway, 0, (400, 20), RED);
}

#[test]
fn a_desktop_that_ends_takes_it_along() {
    need!("sway", "swaymsg");
    let sway = Sway::start("");
    let (banner, _events) = banner(&sway.desktop());
    banner.show(sheet(200, 30, 1, RED));
    becomes(&sway, 0, (640, 20), RED);
    drop(sway);
    banner.show(sheet(100, 30, 1, RED));
    drop(banner);
}
