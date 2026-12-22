//! Pairing and forgetting through the windows, as a person does it.
//!
//! The places of the buttons are those in a window of 1000 by 700.

use std::io::Write;
use std::process::Stdio;
use std::time::Duration;

use farhand_linux::testing::{eventually, has};
use farhand_proto::Key;

use crate::alone;
use crate::eyes::{keep, look};
use crate::input::Hands;
use crate::pc::{Pc, settings};
use crate::picture::VIEWER;

fn paste(pc: &Pc) -> String {
    let output = pc.program("wl-paste").arg("--no-newline").output().unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn copy(pc: &Pc, text: &str) {
    let mut program = pc
        .program("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = program.stdin.take().unwrap();
    stdin.write_all(text.as_bytes()).unwrap();
    drop(stdin);
    assert!(program.wait().unwrap().success());
}

/// Gives a window time to show what came of a click.
fn moment() {
    std::thread::sleep(Duration::from_millis(400));
}

#[test]
fn two_pcs_pair_connect_and_forget_through_their_windows() {
    alone!();
    if !has("wl-copy") {
        eprintln!("SKIPPED: wl-copy isn't installed");
        return;
    }
    let mode = "output HEADLESS-1 mode 1000x700";
    let mut host = Pc::new("desk", mode);
    let mut viewer = Pc::new("laptop", mode);
    for pc in [&mut host, &mut viewer] {
        settings(pc, &|_| {});
        pc.start(&[]);
        eventually("the window", || pc.window("farhand"));
    }
    let (mut at_host, mut at_viewer) = (Hands::at(&host), Hands::at(&viewer));
    moment();
    keep("pair-1", &look(&host, 0));
    // "Pair a device", "Show a code", "Copy link".
    for (x, y) in [(906.0, 41.0), (283.0, 197.0), (488.0, 247.0)] {
        at_host.click(x, y);
        moment();
    }
    keep("pair-2", &look(&host, 0));
    let link = eventually("the link", || {
        let text = paste(&host);
        text.starts_with("farhand:").then_some(text)
    });
    copy(&viewer, &link);
    at_viewer.click(906.0, 41.0);
    moment();
    // The field for a link, whether or not a device is nearby.
    at_viewer.click(500.0, 475.0);
    at_viewer.key(Key::CONTROL_LEFT, true);
    at_viewer.tap(Key::V);
    at_viewer.key(Key::CONTROL_LEFT, false);
    moment();
    keep("pair-3", &look(&viewer, 0));
    at_viewer.tap(Key::ENTER);
    for (pc, other) in [(&host, "laptop"), (&viewer, "desk")] {
        eventually("they are paired", || {
            let said = pc.ask(&["status"]).unwrap();
            said.contains(&format!("{other}: Linux PC")).then_some(())
        });
    }
    moment();
    keep("pair-4", &look(&viewer, 0));

    // "Connect", which is on the page that pairing led to.
    at_viewer.click(834.0, 107.0);
    eventually("the viewer's window", || viewer.window(VIEWER));
    let controlled = |pc: &Pc| {
        let said = pc.ask(&["status"]).unwrap();
        said.contains("Controls this PC")
    };
    eventually("the session", || controlled(&host).then_some(()));
    std::thread::sleep(Duration::from_secs(1));
    keep("pair-5", &look(&viewer, 0));

    // The host forgets it: the arrow beside the device, "Forget", and that
    // again where it asks once more.
    for (x, y) in [(945.0, 262.0), (924.0, 622.0), (924.0, 622.0)] {
        at_host.click(x, y);
        moment();
    }
    eventually("the session ends", || (!controlled(&host)).then_some(()));
    assert!(!host.ask(&["status"]).unwrap().contains("laptop"));
    std::thread::sleep(Duration::from_secs(3));
    keep("forgotten", &look(&viewer, 0));
    assert!(!controlled(&host), "it came back");
}
