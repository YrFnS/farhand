//! What the viewer's bar asks of the other PC.

use std::fs;
use std::time::Duration;

use farhand_linux::testing::eventually;

use crate::alone;
use crate::dark::holder;
use crate::eyes::{keep, look};
use crate::input::Hands;
use crate::picker::Picker;
use crate::picture::paired;

fn soon() {
    std::thread::sleep(Duration::from_millis(300));
}

/// Where the buttons are in a viewer that is 1000 pixels wide, over a Linux PC
/// with one monitor.
const GRIP: f32 = 500.0;
const FILES: f32 = 428.0;
const STATS: f32 = 536.0;
const DARK: f32 = 608.0;
const POWER: f32 = 644.0;

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_viewer_gets_files_and_locks_sleeps_and_restarts_the_other_pc() {
    let _alone = alone();
    let config = "output HEADLESS-1 mode 1000x700";
    let mut session = paired(config, config, &|_| {});
    let host = &session.host;
    let asked = host.home.join("asked");
    for name in ["systemctl", "loginctl"] {
        let script = format!("echo {name} \"$@\" >> '{}'", asked.display());
        host.play_program(name, &script);
    }
    // Without a lock screen it can't be made dark.
    host.play_program("hyprlock", "exit 1");
    let holiday = host.home.join("holiday photo.txt");
    fs::write(&holiday, "sun").unwrap();
    let picker = Picker::on(host, holiday);
    session.start();
    session.connect();
    eventually("the session", || {
        let said = session.host.ask(&["status"]).unwrap();
        said.contains("laptop: Controls this PC").then_some(())
    });
    soon();
    let mut hands = Hands::at(&session.viewer);
    hands.click(GRIP, 7.0);
    soon();
    keep("bar", &look(&session.viewer, 0));
    hands.click(FILES, 22.0);
    soon();
    keep("files", &look(&session.viewer, 0));
    // "Get files from there", under the two that send.
    hands.click(500.0, 44.0 + 36.0 * 3.0);
    picker.wait_for("Files for laptop");
    let saved = session.viewer.home.join("Downloads/holiday photo.txt");
    eventually("the file here", || {
        (fs::read_to_string(&saved).ok()? == "sun").then_some(())
    });
    // Off is on the left, and on beside it.
    hands.click(DARK, 22.0);
    soon();
    keep("dark", &look(&session.viewer, 0));
    assert!(holder().is_none(), "it is off at first");
    hands.click(610.0, 104.0);
    eventually("the dark", holder);
    hands.click(390.0, 104.0);
    eventually("the light", || holder().is_none().then_some(()));
    assert!(!asked.exists(), "it was locked");
    hands.click(POWER, 22.0);
    soon();
    keep("power", &look(&session.viewer, 0));
    let has = |line: &str| {
        let said = fs::read_to_string(&asked).unwrap_or_default();
        said.lines().any(|one| one == line)
    };
    hands.click(500.0, 44.0 + 36.0);
    eventually("the lock", || has("loginctl lock-session").then_some(()));
    // Once isn't enough for these two.
    hands.click(POWER, 22.0);
    soon();
    hands.click(500.0, 44.0 + 36.0 * 2.0);
    soon();
    keep("sure", &look(&session.viewer, 0));
    assert!(
        !has("systemctl suspend --no-ask-password"),
        "it went to sleep at once"
    );
    hands.click(500.0, 44.0 + 36.0 * 2.0);
    eventually("sleep", || {
        has("systemctl suspend --no-ask-password").then_some(())
    });
    hands.click(POWER, 22.0);
    soon();
    for _ in 0..2 {
        hands.click(500.0, 44.0 + 36.0 * 3.0);
        soon();
    }
    eventually("a restart", || {
        has("systemctl reboot --no-ask-password").then_some(())
    });
    // What was picked in this viewer is there for the next one.
    let prefs = session.viewer.data().join("desktop.json");
    hands.click(STATS, 22.0);
    eventually("the numbers are remembered", || {
        let prefs = fs::read_to_string(&prefs).ok()?;
        prefs.contains("\"viewer_stats\": true").then_some(())
    });
}

/// Where things are in a main window that is 1000 pixels wide.
const TRANSFERS: (f32, f32) = (60.0, 121.0);

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_list_sends_a_failed_file_again_and_opens_one_that_arrived() {
    let _alone = alone();
    let config = "output HEADLESS-1 mode 1000x700";
    let mut session = paired(config, config, &|_| {});
    let opened = session.host.home.join("opened");
    let script = format!("echo \"$1\" >> '{}'", opened.display());
    session.host.play_program("xdg-open", &script);
    session.start();
    let (host, viewer) = (&session.host, &session.viewer);
    let to = host.home.join("Downloads");
    fs::remove_dir_all(&to).unwrap();
    fs::write(&to, "in the way").unwrap();
    let file = viewer.home.join("late.txt");
    fs::write(&file, "still here").unwrap();
    viewer
        .ask(&["send", "desk", &file.display().to_string()])
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    fs::remove_file(&to).unwrap();
    fs::create_dir(&to).unwrap();
    viewer.ask(&[]).unwrap();
    let mut hands = Hands::at(viewer);
    std::thread::sleep(Duration::from_secs(1));
    hands.click(TRANSFERS.0, TRANSFERS.1);
    soon();
    keep("again", &look(viewer, 0));
    hands.click(920.0, 105.0);
    eventually("the file there", || {
        (fs::read_to_string(to.join("late.txt")).ok()? == "still here").then_some(())
    });
    soon();
    keep("sent-again", &look(viewer, 0));
    host.ask(&[]).unwrap();
    let mut hands = Hands::at(host);
    std::thread::sleep(Duration::from_secs(1));
    hands.click(TRANSFERS.0, TRANSFERS.1);
    soon();
    keep("arrived", &look(host, 0));
    hands.click(880.0, 105.0);
    eventually("the file opens", || {
        let said = fs::read_to_string(&opened).ok()?;
        said.contains("Downloads/late.txt").then_some(())
    });
}
