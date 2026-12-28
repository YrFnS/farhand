//! farhand in another language, and its windows the other way round.

use std::fs;
use std::time::Duration;

use farhand_linux::testing::eventually;
use farhand_proto::Key;

use crate::alone;
use crate::eyes::{apart, keep, look, pixel};
use crate::input::Hands;
use crate::pc::Pc;
use crate::picture::{VIEWER, paired, prefs};

const DESK: &str = "output HEADLESS-1 mode 1000x700";

/// Gives a window time to show what came of a click.
fn moment() {
    std::thread::sleep(Duration::from_millis(500));
}

/// What is at the left edge of the window and what at the right, far from
/// anything that changes there.
fn sides(pc: &Pc) -> (u32, u32) {
    let frame = look(pc, 0);
    (pixel(&frame, 6, 400), pixel(&frame, 993, 400))
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn arabic_is_picked_in_the_settings_and_turns_every_page_round() {
    let _alone = alone();
    let mut session = paired(DESK, DESK, &|_| {});
    prefs(
        &session.viewer,
        r#"{ "viewer_sound": false, "language": "english" }"#,
    );
    prefs(&session.host, r#"{ "language": "arabic" }"#);
    session.viewer.start(&[]);
    session.host.start(&["--background"]);
    let pc = &session.viewer;
    eventually("the window", || pc.window("farhand"));
    moment();
    let mut hands = Hands::at(pc);
    let (side, page) = sides(pc);
    assert!(apart(side, page) > 5, "{side:x} {page:x}");
    keep("english-devices", &look(pc, 0));

    // "Settings", and the third choice under "Language".
    hands.click(60.0, 163.0);
    moment();
    keep("english-settings", &look(pc, 0));
    hands.click(880.0, 245.0);
    moment();
    for key in [Key::ARROW_DOWN, Key::ENTER] {
        hands.tap(key);
        moment();
    }
    keep("arabic-settings", &look(pc, 0));
    assert_eq!(sides(pc), (page, side));
    let saved = fs::read_to_string(pc.data().join("desktop.json")).unwrap();
    assert!(saved.contains(r#""language": "arabic""#), "{saved}");

    // Everything is where it was, seen in a mirror.
    let mut page = |name: &str, clicks: &[(f32, f32)]| {
        for (x, y) in clicks {
            hands.click(1000.0 - x, *y);
            moment();
        }
        keep(&format!("arabic-{name}"), &look(pc, 0));
    };
    page("about", &[(60.0, 669.0)]);
    page("transfers", &[(60.0, 121.0)]);
    page("devices", &[(60.0, 79.0)]);
    page("details", &[(945.0, 107.0)]);
    page("pair", &[(60.0, 79.0), (906.0, 41.0), (283.0, 197.0)]);

    pc.ask(&["connect", "desk"]).unwrap();
    eventually("the viewer's window", || pc.window(VIEWER));
    eventually("the session", || {
        let said = session.host.ask(&["status"]).unwrap();
        said.contains("Controls this PC").then_some(())
    });
    std::thread::sleep(Duration::from_secs(1));
    let mut hands = Hands::at(pc);
    // It has the right half of the screen.
    hands.click(750.0, 7.0);
    moment();
    for (name, x) in [("quality", 841.0), ("power", 624.0)] {
        hands.click(x, 22.0);
        moment();
        keep(&format!("arabic-{name}"), &look(pc, 0));
    }
    keep("arabic-strip", &look(&session.host, 0));
}
