//! What happens when something goes wrong, or someone says stop.

use std::time::{Duration, Instant};

use farhand_linux::testing::{Window, eventually};
use farhand_proto::Rights;

use crate::alone;
use crate::eyes::{keep, look, pixel};
use crate::input::{Hands, controlled};
use crate::pc::Pc;
use crate::picture::{Session, VIEWER, paired, pattern};

const SMALL: &str = "output HEADLESS-1 mode 1280x720";
const APPROVAL: &str = "farhand-approval";

fn is_controlled(host: &Pc) -> bool {
    let said = host.ask(&["status"]).unwrap();
    said.contains("Controls this PC")
}

/// The red strip in the middle of the top edge.
fn has_strip(pc: &Pc) -> bool {
    let frame = look(pc, 0);
    let middle = i64::from(frame.width) / 2;
    (middle - 150..middle + 150).any(|x| pixel(&frame, x, 8) == 0xA5_2A_22)
}

fn wait_for_end(session: &Session) {
    eventually("the session ends", || {
        (!is_controlled(&session.host) && !has_strip(&session.host)).then_some(())
    });
}

/// Ends farhand with a signal, and says how long that took.
fn ends(pc: &mut Pc, signal: &str) -> Duration {
    let start = Instant::now();
    pc.signal(signal);
    let farhand = pc.farhand.as_mut().unwrap();
    let status = eventually("farhand ends", || farhand.try_wait().unwrap());
    assert!(status.success(), "{status}");
    pc.farhand = None;
    start.elapsed()
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_strip_shows_over_a_full_screen_program_and_stops_the_session() {
    let _alone = alone();
    let (session, mut window, mut hands) = controlled(SMALL, SMALL);
    eventually("the strip", || has_strip(&session.host).then_some(()));
    keep("strip-host", &look(&session.host, 0));
    // The program below it kept the keyboard.
    hands.tap(farhand_proto::Key::A);
    window.see(|seen| !seen.is_empty());

    // The person at the host presses Stop.
    let mut own = Hands::at(&session.host);
    let frame = look(&session.host, 0);
    let right = (640..1000)
        .rev()
        .find(|x| pixel(&frame, *x, 20) == 0xA5_2A_22);
    own.click(right.unwrap() as f32 - 30.0, 20.0);
    wait_for_end(&session);
    std::thread::sleep(Duration::from_secs(3));
    keep("stopped-viewer", &look(&session.viewer, 0));
    assert!(!is_controlled(&session.host), "it came back by itself");

    // Again, by the command that a key is bound to.
    session.viewer.ask(&["connect", "desk"]).unwrap();
    assert!(session.viewer.window(VIEWER).is_some());
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_stop_command_ends_it() {
    let _alone = alone();
    let (session, _window, _hands) = controlled(SMALL, SMALL);
    let start = Instant::now();
    let said = session.host.ask(&["stop"]).unwrap();
    assert_eq!(said, "Nobody controls this PC now.");
    println!("stopped in {} ms", start.elapsed().as_millis());
    wait_for_end(&session);
    std::thread::sleep(Duration::from_secs(3));
    assert!(!is_controlled(&session.host), "it came back by itself");
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_host_that_dies_or_stalls_comes_back() {
    let _alone = alone();
    let (mut session, _window, _hands) = controlled(SMALL, SMALL);
    // The network is gone for a while.
    session.host.signal("STOP");
    std::thread::sleep(Duration::from_secs(12));
    keep("stalled-viewer", &look(&session.viewer, 0));
    let start = Instant::now();
    session.host.signal("CONT");
    session.wait_for_screen(0, Duration::from_secs(20));
    println!(
        "back {:.1} s after the stall",
        start.elapsed().as_secs_f32()
    );

    session.host.kill();
    std::thread::sleep(Duration::from_secs(8));
    keep("dead-viewer", &look(&session.viewer, 0));
    let start = Instant::now();
    session.host.start(&["--background"]);
    session.wait_for_screen(0, Duration::from_secs(40));
    println!(
        "back {:.1} s after the start",
        start.elapsed().as_secs_f32()
    );
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn quitting_while_connected_is_quick_on_both_sides() {
    let _alone = alone();
    let (mut session, _window, _hands) = controlled(SMALL, SMALL);
    let time = ends(&mut session.viewer, "TERM");
    println!("the viewer ended in {} ms", time.as_millis());
    assert!(time < Duration::from_secs(2), "{time:?}");
    wait_for_end(&session);
    session.viewer.start(&["--background"]);
    session.connect();
    session.wait_for_picture();
    let time = ends(&mut session.host, "INT");
    println!("the host ended in {} ms", time.as_millis());
    assert!(time < Duration::from_secs(2), "{time:?}");
    // It said goodbye, so the viewer doesn't look at a still picture until the
    // silence is long enough.
    let start = Instant::now();
    eventually("the viewer hears of it", || {
        let said = session.viewer.ask(&["status"]).unwrap();
        said.contains("Nothing is connected").then_some(())
    });
    let time = start.elapsed();
    println!("the viewer knew after {} ms", time.as_millis());
    assert!(time < Duration::from_secs(1), "{time:?}");
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_device_that_must_ask_waits_for_a_yes() {
    let _alone = alone();
    let mut session = paired(SMALL, SMALL, &|settings| {
        settings.new_device_rights = Rights {
            unattended: false,
            ..Rights::ALL
        };
        settings.approval_seconds = 10;
    });
    let mut window = Window::open(&session.host.sway.place, None);
    window.paint(pattern(window.size()));
    session.start();
    session.connect();
    let mut hands = Hands::at(&session.host);
    let ask = || eventually("the question", || session.host.window(APPROVAL));
    let at = ask();
    std::thread::sleep(Duration::from_millis(500));
    keep("approval-host", &look(&session.host, 0));
    keep("approval-viewer", &look(&session.viewer, 0));
    assert!(!is_controlled(&session.host));
    // Deny is on the left, Allow on the right.
    let middle = |part: f32| {
        (
            at.x as f32 + at.width as f32 * part,
            (at.y + at.height) as f32 - 40.0,
        )
    };
    let (deny, allow) = (middle(0.27), middle(0.73));
    hands.click(deny.0, deny.1);
    eventually("the window goes", || {
        session.host.window(APPROVAL).is_none().then_some(())
    });
    std::thread::sleep(Duration::from_secs(1));
    keep("denied-viewer", &look(&session.viewer, 0));
    assert!(!is_controlled(&session.host));

    // Closed and opened again, it asks again.
    session.viewer.sway.tell("[app_id=farhand-viewer] kill");
    eventually("the viewer closes", || {
        session.viewer.window(VIEWER).is_none().then_some(())
    });
    session.connect();
    ask();
    std::thread::sleep(Duration::from_millis(300));
    hands.click(allow.0, allow.1);
    session.wait_for_picture();
    assert!(is_controlled(&session.host));
}

/// Looking through a large folder takes a moment, in which the windows and
/// the button that stops a session have to go on.
#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_large_folder_holds_up_nothing() {
    let _alone = alone();
    let (session, _window, _hands) = controlled(SMALL, SMALL);
    let folder = session.host.sway.folder.join("large");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("real"), "").unwrap();
    // Just too many, so that none is sent. A link takes longer to look at.
    for number in 0..100_000 {
        std::os::unix::fs::symlink("real", folder.join(number.to_string())).unwrap();
    }
    std::thread::scope(|scope| {
        let sending = scope.spawn(|| {
            let start = Instant::now();
            let said = session
                .host
                .ask(&["send", "laptop", folder.to_str().unwrap()]);
            (said, start.elapsed())
        });
        std::thread::sleep(Duration::from_millis(200));
        let start = Instant::now();
        assert!(is_controlled(&session.host));
        let time = start.elapsed();
        let (said, all) = sending.join().unwrap();
        println!("asked for {time:?} while it looked for {all:?}");
        assert!(said.unwrap_err().contains("more than 100000 files"));
        let soon = Duration::from_millis(150);
        assert!(time < soon.max(all / 4), "{time:?} of {all:?}");
    });
}
