//! Who draws the pointer, seen on the viewer's own screen.

use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_linux::testing::{Window, eventually};
use farhand_media::PipelineSource;
use farhand_platform::{
    Frame, HostBackend, InputSink, PointerShape, Result, ScreenCapture, VideoSource,
};
use farhand_proto::{InputEvent, Platform, PointerPicture, Screen, ScreenId, VideoRequest};

use crate::alone;
use crate::eyes::{Eyes, apart, keep, look, pixel};
use crate::input::Hands;
use crate::pc::{Core, Pc, pair_with};
use crate::phone::{SIZE, Still};
use crate::picture::{Session, VIEWER, paired, prefs};

const GREY: u32 = 0x80_80_80;
const DESK: &str = "output HEADLESS-1 mode 1280x720";

/// The host shows one grey window over all of its screen.
fn on_grey(drawn_here: bool) -> (Session, Window, Hands) {
    let mut session = paired(DESK, DESK, &|_| {});
    let json = format!(r#"{{ "viewer_sound": false, "viewer_pointer": {drawn_here} }}"#);
    prefs(&session.viewer, &json);
    let mut window = Window::open(&session.host.sway.place, "HEADLESS-1");
    window.fill(GREY);
    session.start();
    session.connect();
    session.wait_for_picture();
    let hands = Hands::at(&session.viewer);
    window.wait_for_input();
    (session, window, hands)
}

/// Whether there is a pointer whose tip is at this place.
fn points_at(frame: &Frame, x: i64, y: i64) -> bool {
    (2..12).any(|by| apart(pixel(frame, x + by / 2, y + by), GREY) > 60)
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_pointer_follows_the_hand_while_the_host_is_stuck() {
    let _alone = alone();
    for drawn_here in [true, false] {
        let (session, _window, mut hands) = on_grey(drawn_here);
        let mut eyes = Eyes::on(&session.viewer.desktop, 0);
        hands.to(300.0, 300.0);
        eyes.until("the pointer", |frame| points_at(frame, 300, 300));
        session.host.signal("STOP");
        hands.to(600.0, 400.0);
        let end = Instant::now() + Duration::from_millis(500);
        let mut seen = false;
        while Instant::now() < end {
            let frame = eyes.next(Duration::from_millis(50));
            seen |= frame.is_some_and(|frame| points_at(&frame, 600, 400));
        }
        session.host.signal("CONT");
        assert_eq!(seen, drawn_here);
    }
}

/// A Linux PC whose pointer is a red square that points with its middle.
struct Hyprland;

impl HostBackend for Hyprland {
    fn screens(&self) -> Result<Vec<Screen>> {
        Ok(vec![Screen {
            id: ScreenId(0),
            name: "DP-1".into(),
            width: SIZE.0,
            height: SIZE.1,
            primary: true,
        }])
    }

    fn open_video(&self, request: &VideoRequest) -> Result<Box<dyn VideoSource>> {
        let open = Box::new(|_| -> Result<Box<dyn ScreenCapture>> {
            Ok(Box::new(Still::new(Arc::default())))
        });
        Ok(Box::new(PipelineSource::new(request, open)?))
    }

    fn open_input(&self) -> Result<Box<dyn InputSink>> {
        Ok(Box::new(Deaf))
    }

    fn pointer_shape(&self) -> Option<PointerShape> {
        Some(PointerShape::Picture(Arc::new(PointerPicture {
            width: 40,
            height: 40,
            hot: (20, 20),
            scale: 200,
            rgba: [255, 0, 0, 255].repeat(40 * 40),
        })))
    }
}

struct Deaf;

impl InputSink for Deaf {
    fn send(&mut self, _: &InputEvent) -> Result<()> {
        Ok(())
    }
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_host_that_only_sees_its_pointer_has_it_drawn_here() {
    let _alone = alone();
    // In the units of the screen it is as large on both.
    for (desk, scale) in [
        ("output HEADLESS-1 mode 1000x700", 1),
        ("output HEADLESS-1 mode 2000x1400 scale 2", 2),
    ] {
        let mut viewer = Pc::new("laptop", desk);
        prefs(&viewer, r#"{ "viewer_sound": false }"#);
        let home = viewer.sway.folder.join("desk");
        let host = Core::start("desk", Platform::Linux, &home, Arc::new(Hyprland), &|_| {});
        pair_with(&host, &viewer, &|_| {});
        viewer.start(&["--background"]);
        viewer.ask(&["connect", "desk"]).unwrap();
        eventually("the viewer's window", || viewer.window(VIEWER));
        let red = |frame: &Frame, x: i64, y: i64| {
            apart(
                pixel(frame, (500 + x) * scale, (350 + y) * scale),
                0xFF_00_00,
            ) < 60
        };
        let mut hands = Hands::at(&viewer);
        hands.to(490.0 * scale as f32, 350.0 * scale as f32);
        hands.to(500.0 * scale as f32, 350.0 * scale as f32);
        // Nothing else on the screen changes, so it is asked for each time.
        let frame = eventually("the pointer", || {
            let frame = look(&viewer, 0);
            let corners = [(-8, -8), (8, 8), (-8, 8), (8, -8)];
            corners
                .iter()
                .all(|(x, y)| red(&frame, *x, *y))
                .then_some(frame)
        });
        keep(&format!("pointer-{scale}"), &frame);
        for (x, y) in [(-12, 0), (12, 0), (0, -12), (0, 12)] {
            assert!(!red(&frame, x, y), "{x} {y} at {scale}");
        }
    }
}

#[test]
#[ignore = "it measures"]
fn speed_of_the_pointer() {
    let _alone = alone();
    for drawn_here in [true, false] {
        let (session, _window, mut hands) = on_grey(drawn_here);
        let mut eyes = Eyes::on(&session.viewer.desktop, 0);
        let mut times = Vec::new();
        for turn in 0..60_i64 {
            // Not in step with the screen's refresh.
            std::thread::sleep(Duration::from_micros(
                200_000 + (turn as u64 * 7919) % 16_667,
            ));
            while eyes.next(Duration::ZERO).is_some() {}
            let at = (300 + turn % 2 * 300, 300);
            let start = Instant::now();
            hands.to(at.0 as f32, at.1 as f32);
            let shown = eyes.until("the pointer", |frame| points_at(frame, at.0, at.1));
            times.push(shown.saturating_duration_since(start).as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let who = if drawn_here { "the viewer" } else { "the host" };
        println!(
            "drawn by {who}: {:.1} / {:.1} / {:.1} ms from the hand to the screen (median / 90 % / worst)",
            times[30], times[54], times[59]
        );
    }
}
