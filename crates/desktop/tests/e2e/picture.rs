//! The host's screen in the viewer's window.

use std::time::{Duration, Instant};

use farhand_core::Settings;
use farhand_linux::testing::{Window, eventually};
use farhand_platform::Frame;

use crate::alone;
use crate::eyes::{apart, difference, keep, look, pixel};
use crate::pc::{Pc, Rect, pair};

pub struct Session {
    // Dropped first, so that a test's end looks like a person closing it.
    pub viewer: Pc,
    pub host: Pc,
}

pub const VIEWER: &str = "farhand-viewer";

/// What the PC app keeps beside the core's settings.
pub fn prefs(pc: &Pc, json: &str) {
    std::fs::write(pc.data().join("desktop.json"), json).unwrap();
}

pub fn paired(host: &str, viewer: &str, change: &dyn Fn(&mut Settings)) -> Session {
    let session = Session {
        viewer: Pc::new("laptop", viewer),
        host: Pc::new("desk", host),
    };
    pair(&session.host, &session.viewer, change);
    // Without PipeWire the viewer would say so over the picture.
    prefs(&session.viewer, r#"{ "viewer_sound": false }"#);
    session
}

/// What encoding and scaling may cost, out of 255. The viewer's grip is in it.
const SAME: f64 = 2.5;

pub const FULL_HD: &str = "output HEADLESS-1 mode 1920x1080@60Hz";

impl Session {
    /// Both run in the background.
    pub fn start(&mut self) {
        self.host.start(&["--background"]);
        self.viewer.start(&["--background"]);
    }

    pub fn connect(&self) -> Rect {
        let said = self.viewer.ask(&["connect", "desk"]).unwrap();
        assert_eq!(said, "Connecting to desk.");
        eventually("the viewer's window", || self.viewer.window(VIEWER))
    }

    /// Until the viewer shows what the host's first screen shows.
    pub fn wait_for_picture(&self) -> f64 {
        self.wait_for_screen(0, Duration::from_secs(15))
    }

    /// The mean difference between that screen and what is shown of it.
    pub fn wait_for_screen(&self, screen: usize, most: Duration) -> f64 {
        let end = Instant::now() + most;
        loop {
            let host = look(&self.host, screen);
            let viewer = look(&self.viewer, 0);
            let window = self.viewer.window(VIEWER).unwrap();
            let at = shown(&host, window);
            let off = difference(&host, &viewer, at);
            if off < SAME {
                return off;
            }
            if Instant::now() > end {
                keep("failed-host", &host);
                keep("failed-viewer", &viewer);
                panic!("the picture is off by {off:.1}");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Where the whole of `host` belongs in a window: as large as it fits, in
/// the middle.
fn shown(host: &Frame, window: Rect) -> Rect {
    let (w, h) = (f64::from(host.width), f64::from(host.height));
    let scale = (window.width as f64 / w).min(window.height as f64 / h);
    let (width, height) = ((w * scale).round() as i64, (h * scale).round() as i64);
    Rect {
        x: window.x + (window.width - width) / 2,
        y: window.y + (window.height - height) / 2,
        width,
        height,
        focused: window.focused,
    }
}

/// A different colour in each corner region, and a slope between.
pub fn pattern(size: (i32, i32)) -> impl Fn(i32, i32) -> u32 {
    move |x, y| {
        let edge = 24;
        let (right, down) = (x >= size.0 - edge, y >= size.1 - edge);
        match (x < edge, y < edge, right, down) {
            (true, true, ..) => 0xE0_20_20,
            (_, true, true, _) => 0x20_E0_20,
            (true, _, _, true) => 0x20_20_E0,
            (_, _, true, true) => 0xE0_E0_20,
            _ => {
                let part = |n: i32, side: i32| (n * 200 / side + 20) as u32;
                part(x, size.0) << 16 | part(y, size.1) << 8 | 0x60
            }
        }
    }
}

/// The host's window fills its screen with a pattern that shows each edge.
fn opened(host: &str, viewer: &str) -> (Session, Window) {
    let mut session = paired(host, viewer, &|_| {});
    let mut window = Window::open(&session.host.sway.place, "HEADLESS-1");
    window.paint(pattern(window.size()));
    session.start();
    session.connect();
    session.wait_for_picture();
    (session, window)
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_whole_screen_is_in_the_window() {
    let _alone = alone();
    let (session, _window) = opened(FULL_HD, FULL_HD);
    std::thread::sleep(Duration::from_secs(1));
    let off = session.wait_for_picture();
    keep("whole-host", &look(&session.host, 0));
    keep("whole-viewer", &look(&session.viewer, 0));
    println!("mean difference {off:.2} of 255");
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn nothing_is_cut_off_where_the_shapes_differ() {
    let _alone = alone();
    for (host, viewer) in [
        (
            "output HEADLESS-1 mode 1366x768",
            "output HEADLESS-1 mode 1000x900",
        ),
        (
            "output HEADLESS-1 mode 2560x1080",
            "output HEADLESS-1 mode 1280x720",
        ),
        (
            "output HEADLESS-1 mode 1080x1920",
            "output HEADLESS-1 mode 1280x720",
        ),
        (
            "output HEADLESS-1 mode 1280x800 scale 2",
            "output HEADLESS-1 mode 1600x900 scale 1.5",
        ),
    ] {
        let (session, _window) = opened(host, viewer);
        std::thread::sleep(Duration::from_secs(1));
        // The grip that opens the viewer's bar, also on a screen with
        // larger units.
        let seen = look(&session.viewer, 0);
        let (middle, scale) = (
            i64::from(seen.width) / 2,
            if viewer.ends_with("1.5") { 1.5 } else { 1.0 },
        );
        assert!(
            apart(pixel(&seen, middle, (7.0 * scale) as i64), 0xC8_C8_C8) < 60,
            "no grip"
        );
        keep(
            &format!("shape-{}", &host[23..27]),
            &look(&session.viewer, 0),
        );
    }
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_picture_follows_the_hosts_screen() {
    let _alone = alone();
    let (session, mut window) = opened("output HEADLESS-1 mode 1280x720", FULL_HD);
    for (mode, size) in [
        ("mode 1920x1080", (1920, 1080)),
        ("mode 1024x768", (1024, 768)),
        ("mode 1280x720 transform 90", (720, 1280)),
        ("transform normal", (1280, 720)),
    ] {
        let start = Instant::now();
        session.host.sway.tell(&format!("output HEADLESS-1 {mode}"));
        window.wait_for_size(size);
        window.paint(pattern(window.size()));
        session.wait_for_screen(0, Duration::from_secs(10));
        println!("{mode}: there after {} ms", start.elapsed().as_millis());
    }
}
