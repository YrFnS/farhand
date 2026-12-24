use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use farhand_platform::{CaptureOptions, Error, Frame, PixelFormat, Pixels, ScreenCapture};
use farhand_proto::ScreenId;

use crate::desktop::LinuxDesktop;
use crate::testing::{Sway, Window, need};

const SOON: Duration = Duration::from_secs(2);
const BLUE: u32 = 0x00_00_FF;
const GREEN: u32 = 0x00_FF_00;
const RED: u32 = 0xFF_00_00;
const WHITE: u32 = 0xFF_FF_FF;

fn options(desktop: &LinuxDesktop, name: &str, max_fps: u16) -> CaptureOptions {
    let screens = desktop.screens().unwrap();
    CaptureOptions {
        screen: screens.iter().find(|s| s.name == name).unwrap().id,
        max_fps,
    }
}

/// One pixel, red in the third byte.
fn pixel(frame: &Frame, x: u32, y: u32) -> u32 {
    let Pixels::Cpu(pixels) = &frame.pixels else {
        panic!("not in memory");
    };
    let plane = pixels.planes[0];
    let at = plane.offset + y as usize * plane.stride + x as usize * 4;
    let bytes = &(*pixels.bytes).as_ref()[at..at + 3];
    match pixels.format {
        PixelFormat::Bgrx => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]),
        PixelFormat::Rgbx => u32::from_le_bytes([bytes[2], bytes[1], bytes[0], 0]),
        other @ (PixelFormat::Nv12 | PixelFormat::I420) => panic!("{other:?}"),
    }
}

/// A different colour in each quarter: blue and green over red and white.
fn quarters(window: &mut Window) {
    let (width, height) = window.size();
    window.paint(|x, y| match (x < width / 2, y < height / 2) {
        (true, true) => BLUE,
        (false, true) => GREEN,
        (true, false) => RED,
        (false, false) => WHITE,
    });
}

fn corners(frame: &Frame) -> [u32; 4] {
    let (right, bottom) = (frame.width - 1, frame.height - 1);
    [(0, 0), (right, 0), (0, bottom), (right, bottom)].map(|(x, y)| pixel(frame, x, y))
}

/// Takes pictures until nothing changes any more, and gives the last one.
fn settled(capture: &mut impl ScreenCapture) -> Frame {
    let mut last = None;
    while let Some(frame) = capture.next_frame(Duration::from_millis(300)).unwrap() {
        last = Some(frame);
    }
    last.expect("the first call always gives a picture")
}

#[test]
fn a_picture_shows_the_screen_whichever_way_it_is_turned() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 1280x720");
    let desktop = sway.desktop();
    let mut window = Window::open(&sway.place, "HEADLESS-1");
    for (turn, size) in [
        ("normal", (1280, 720)),
        ("90", (720, 1280)),
        ("180", (1280, 720)),
        ("270", (720, 1280)),
        // Without a graphics card, Sway shows nothing on a mirrored screen.
    ] {
        sway.tell(&format!("output HEADLESS-1 transform {turn}"));
        window.wait_for_size(size);
        quarters(&mut window);
        let options = options(&desktop, "HEADLESS-1", 60);
        let mut capture = desktop.open_capture(&options, true).unwrap();
        assert_eq!(capture.size(), size, "{turn}");
        let frame = settled(&mut capture);
        assert_eq!((frame.width, frame.height), size, "{turn}");
        assert_eq!(corners(&frame), [BLUE, GREEN, RED, WHITE], "{turn}");
    }
}

#[test]
fn a_still_screen_gives_nothing_and_a_change_comes_at_once() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 1280x720");
    let desktop = sway.desktop();
    let mut window = Window::open(&sway.place, "HEADLESS-1");
    // At the screen's own speed, and slower, which works another way.
    for max_fps in [60, 20] {
        let options = options(&desktop, "HEADLESS-1", max_fps);
        let mut capture = desktop.open_capture(&options, true).unwrap();
        settled(&mut capture);
        let asked = Instant::now();
        assert!(
            capture
                .next_frame(Duration::from_millis(400))
                .unwrap()
                .is_none()
        );
        assert!(asked.elapsed() >= Duration::from_millis(400));

        for colour in [RED, GREEN, BLUE] {
            // Nobody asks for a picture while it changes.
            window.fill(colour);
            std::thread::sleep(Duration::from_millis(100));
            let changed = Instant::now();
            let frame = capture.next_frame(SOON).unwrap().unwrap();
            assert!(changed.elapsed() < Duration::from_millis(60));
            assert_eq!(pixel(&frame, 640, 360), colour, "{max_fps}");
            settled_is(&mut capture, colour);
        }
    }
}

fn settled_is(capture: &mut impl ScreenCapture, colour: u32) {
    while let Some(frame) = capture.next_frame(Duration::from_millis(200)).unwrap() {
        assert_eq!(pixel(&frame, 640, 360), colour);
    }
}

#[test]
fn the_last_of_many_changes_always_arrives() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 640x480");
    let desktop = sway.desktop();
    let mut window = Window::open(&sway.place, "HEADLESS-1");
    let options = options(&desktop, "HEADLESS-1", 25);
    let mut capture = desktop.open_capture(&options, true).unwrap();
    for round in 0..8_u32 {
        let last = 0x10_10_10 * (round + 1);
        let painter = std::thread::scope(|scope| {
            let painting = scope.spawn(|| {
                for step in 0..15 + round {
                    window.fill(step);
                    std::thread::sleep(Duration::from_millis(9));
                }
                window.fill(last);
            });
            let mut shown = 0;
            while let Some(frame) = capture.next_frame(Duration::from_millis(200)).unwrap() {
                shown = pixel(&frame, 320, 240);
            }
            painting.join().unwrap();
            shown
        });
        assert_eq!(painter, last, "round {round}");
    }
}

#[test]
fn pictures_dont_come_faster_than_asked() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 640x480@60Hz");
    let desktop = sway.desktop();
    let mut window = Window::open(&sway.place, "HEADLESS-1");
    for (max_fps, about) in [(60, 60.0), (25, 25.0)] {
        let options = options(&desktop, "HEADLESS-1", max_fps);
        let mut capture = desktop.open_capture(&options, true).unwrap();
        capture.next_frame(SOON).unwrap().unwrap();
        let done = AtomicBool::new(false);
        let (count, seconds) = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut step = 0;
                while !done.load(Ordering::Relaxed) {
                    step += 1;
                    window.fill(step);
                    std::thread::sleep(Duration::from_millis(3));
                }
            });
            let started = Instant::now();
            let mut count = 0;
            while started.elapsed() < Duration::from_secs(2) {
                count += u32::from(capture.next_frame(SOON).unwrap().is_some());
            }
            done.store(true, Ordering::Relaxed);
            (count, started.elapsed().as_secs_f64())
        });
        let speed = f64::from(count) / seconds;
        println!("asked for {max_fps}, got {speed:.1} pictures a second");
        assert!(speed <= about * 1.05, "{speed}");
        // A busy test machine draws slowly.
        assert!(speed > about * 0.5, "{speed}");
    }
}

#[test]
fn held_pictures_stay_as_they_were() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 640x480");
    let desktop = sway.desktop();
    let mut window = Window::open(&sway.place, "HEADLESS-1");
    let options = options(&desktop, "HEADLESS-1", 60);
    let mut capture = desktop.open_capture(&options, true).unwrap();
    settled(&mut capture);
    let mut held = Vec::new();
    for colour in 1..=super::MOST_BUFFERS as u32 {
        window.fill(colour);
        if let Some(frame) = capture.next_frame(Duration::from_millis(300)).unwrap() {
            held.push((pixel(&frame, 9, 9), frame));
        }
    }
    // Every buffer is held now, so no picture can come and nothing breaks.
    window.fill(99);
    assert!(
        capture
            .next_frame(Duration::from_millis(100))
            .unwrap()
            .is_none()
    );
    assert!(held.len() >= super::MOST_BUFFERS - 1);
    for (was, frame) in &held {
        assert_eq!(pixel(frame, 9, 9), *was);
    }
    // They work again when the encoder lets go.
    held.clear();
    assert_eq!(pixel(&capture.next_frame(SOON).unwrap().unwrap(), 9, 9), 99);
}

#[test]
fn a_new_mode_changes_the_picture_and_an_unplugged_screen_ends_it() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 1280x720");
    sway.tell("create_output");
    sway.tell("output HEADLESS-2 mode 800x600 transform 90");
    let desktop = sway.desktop();
    let mut first = Window::open(&sway.place, "HEADLESS-1");
    let mut second = Window::open(&sway.place, "HEADLESS-2");
    first.fill(RED);
    second.fill(GREEN);
    let (one, two) = (
        options(&desktop, "HEADLESS-1", 60),
        options(&desktop, "HEADLESS-2", 60),
    );
    let mut one = desktop.open_capture(&one, true).unwrap();
    let mut two = desktop.open_capture(&two, true).unwrap();
    assert_eq!(pixel(&settled(&mut one), 5, 5), RED);
    let frame = settled(&mut two);
    assert_eq!((frame.width, frame.height), (600, 800));
    assert_eq!(pixel(&frame, 5, 5), GREEN);

    sway.tell("output HEADLESS-2 mode 1024x768 transform 0");
    let frame = settled(&mut two);
    assert_eq!((frame.width, frame.height), (1024, 768));
    assert_eq!(two.size(), (1024, 768));

    sway.tell("output HEADLESS-2 unplug");
    let lost = two.next_frame(SOON).unwrap_err();
    assert!(
        matches!(&lost, Error::Lost(why) if why.contains("unplugged")),
        "{lost:?}"
    );
    let first_goes_on = one.next_frame(Duration::from_millis(50));
    assert!(first_goes_on.is_ok());
}

#[test]
fn the_pointer_is_drawn_until_someone_says_otherwise() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 640x480");
    let desktop = sway.desktop();
    let _window = Window::open(&sway.place, "HEADLESS-1");
    let mut input = desktop.open_input().unwrap();
    let options = options(&desktop, "HEADLESS-1", 60);
    farhand_platform::InputSink::send(
        &mut input,
        &farhand_proto::InputEvent::PointerTo {
            screen: options.screen,
            x: 0.5,
            y: 0.5,
        },
    )
    .unwrap();
    let mut capture = desktop.open_capture(&options, true).unwrap();
    let frame = settled(&mut capture);
    let around = |n: u32| n - 40..n + 40;
    let seen = around(320)
        .flat_map(|x| around(240).map(move |y| (x, y)))
        .any(|(x, y)| pixel(&frame, x, y) != WHITE);
    assert!(seen);
    // A switch gives a picture of a still screen, and saying it twice none. That it
    // lacks the pointer can't be seen here: without a graphics card, Sway
    // draws it into the screen itself.
    for shown in [false, true] {
        capture.set_pointer(shown);
        assert!(capture.next_frame(SOON).unwrap().is_some());
        capture.set_pointer(shown);
        let rest = capture.next_frame(Duration::from_millis(300)).unwrap();
        assert!(rest.is_none());
    }
}

#[test]
fn without_a_graphics_card_pictures_come_through_memory() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 640x480");
    let desktop = sway.desktop();
    let options = options(&desktop, "HEADLESS-1", 60);
    let mut capture = desktop.open_capture(&options, false).unwrap();
    assert_eq!(capture.render_node(), None);
    assert!(matches!(settled(&mut capture).pixels, Pixels::Cpu(_)));
}

#[test]
fn an_unknown_screen_is_an_error_and_not_another_one() {
    need!("sway", "swaymsg");
    let sway = Sway::start("");
    let options = CaptureOptions {
        screen: ScreenId(77),
        max_fps: 60,
    };
    let error = sway.desktop().open_capture(&options, true).err().unwrap();
    assert!(matches!(error, Error::Lost(_)), "{error:?}");
}

/// Not a test but a measurement:
/// `cargo test --release -p farhand-linux -- --ignored --nocapture speed`
#[test]
#[ignore = "measures, and takes a while"]
fn speed() {
    use rustix::time::{ClockId, clock_gettime};
    let cpu = || Duration::try_from(clock_gettime(ClockId::ThreadCPUTime)).unwrap();
    for (mode, turn) in [
        ("1920x1080", "normal"),
        ("2560x1440", "normal"),
        ("2560x1440", "90"),
    ] {
        let sway = Sway::start(&format!(
            "output HEADLESS-1 mode {mode}@60Hz transform {turn}"
        ));
        let desktop = sway.desktop();
        let mut window = Window::open(&sway.place, "HEADLESS-1");
        let options = options(&desktop, "HEADLESS-1", 60);
        let mut capture = desktop.open_capture(&options, true).unwrap();
        capture.next_frame(SOON).unwrap().unwrap();
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for step in 0.. {
                    if done.load(Ordering::Relaxed) {
                        break;
                    }
                    window.fill(step);
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            let (started, busy) = (Instant::now(), cpu());
            let mut late: Vec<Duration> = Vec::new();
            while started.elapsed() < Duration::from_secs(4) {
                if let Some(frame) = capture.next_frame(SOON).unwrap() {
                    late.push(frame.captured.elapsed());
                }
            }
            let (time, busy) = (started.elapsed(), cpu() - busy);
            done.store(true, Ordering::Relaxed);
            late.sort();
            println!(
                "{mode} {turn}: {:.1} pictures a second, {:.2} ms of CPU each, \
                 {:.2} ms from the desktop's time to ours ({:.2} at worst)",
                late.len() as f64 / time.as_secs_f64(),
                busy.as_secs_f64() * 1000.0 / late.len() as f64,
                late[late.len() / 2].as_secs_f64() * 1000.0,
                late[late.len() - 1].as_secs_f64() * 1000.0,
            );
        });
    }
}
