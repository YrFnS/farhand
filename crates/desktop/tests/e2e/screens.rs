//! A host with two monitors.

use std::time::Duration;

use farhand_linux::testing::{Seen, Window, eventually, near};

use crate::alone;
use crate::eyes::{Eyes, apart, keep, look, pixel};
use crate::input::Hands;
use crate::picture::paired;

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_other_monitor_can_be_looked_at_and_controlled() {
    let _alone = alone();
    let host = "output HEADLESS-1 mode 1280x720";
    let mut session = paired(host, "output HEADLESS-1 mode 1000x700", &|_| {});
    let sway = &session.host.sway;
    sway.tell("create_output");
    sway.tell("output HEADLESS-2 mode 1000x700");
    let mut first = Window::open(&sway.place, "HEADLESS-1");
    first.fill(0x20_60_A0);
    let mut second = Window::open(&sway.place, "HEADLESS-2");
    second.fill(0xA0_60_20);
    session.start();
    session.connect();
    let mut hands = Hands::at(&session.viewer);
    let shows = |what: &str, colour: u32| {
        let mut eyes = Eyes::on(&session.viewer.desktop, 0);
        eyes.until(what, |frame| apart(pixel(frame, 200, 400), colour) < 12);
    };
    // Whichever has the keyboard is shown first, so each is asked for.
    // The grip, "Screens" and the second or the first of the list.
    let mut pick = |row: f32| {
        hands.click(500.0, 7.0);
        std::thread::sleep(Duration::from_millis(300));
        hands.click(355.0, 22.0);
        std::thread::sleep(Duration::from_millis(300));
        keep("screens", &look(&session.viewer, 0));
        hands.click(500.0, 44.0 + 36.0 * row);
        std::thread::sleep(Duration::from_millis(300));
        // "Hide this bar".
        hands.click(689.0, 22.0);
    };
    eventually("a picture", || {
        let seen = pixel(&look(&session.viewer, 0), 200, 400);
        (apart(seen, 0x20_60_A0) < 12 || apart(seen, 0xA0_60_20) < 12).then_some(())
    });
    pick(1.0);
    shows("the first", 0x20_60_A0);
    pick(2.0);
    shows("the second", 0xA0_60_20);
    second.seen();
    let mut hands = Hands::at(&session.viewer);
    hands.to(250.0, 350.0);
    second.see(|seen| seen.iter().any(|s| near(s, 250.0, 350.0)));

    // Pulled out, the one that is left is shown.
    session.host.sway.tell("output HEADLESS-2 unplug");
    shows("the one that is left", 0x20_60_A0);
    hands.to(500.0, 350.0);
    first.see(|seen| {
        seen.iter()
            .any(|s| matches!(s, Seen::Motion(x, _) if (x - 640.0).abs() < 2.0))
    });
}
