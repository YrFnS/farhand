//! What a viewer asks of the other device beside its picture.

use farhand_proto::{ClipboardContent, PowerAct, Rights};

use super::fake::Done;
use super::log::eventually;
use super::setup::{Device, Seen, View, pair};
use super::transfers::downloads;
use crate::{Direction, Event, TransferState};

fn refusal(view: &View) -> String {
    view.log.wait(|seen| match seen {
        Seen::Refused(why) => Some(why.clone()),
        _ => None,
    })
}

fn wanted(host: &Device) -> bool {
    let events = host.events.all();
    events
        .iter()
        .any(|event| matches!(event, Event::FilesWanted(_)))
}

fn clipboard_of(device: &Device) -> Option<ClipboardContent> {
    device
        .system
        .log
        .all()
        .into_iter()
        .find_map(|done| match done {
            Done::ClipboardSet(content) => Some(content),
            _ => None,
        })
}

#[test]
fn files_are_picked_at_the_host_and_come_to_the_viewer() {
    let (host, viewer) = pair();
    downloads(&viewer);
    let (looks, _view) = viewer.look_at(&host);
    looks.pick_files();
    let by = host.events.wait(|event| match event {
        Event::FilesWanted(device) => Some(*device),
        _ => None,
    });
    assert_eq!(by, viewer.id());
    // What the app does with the answer of the person at either end.
    let file = host.dir.path().join("holiday.txt");
    std::fs::write(&file, "sun").unwrap();
    host.node.send_files(by, vec![file]).unwrap();
    let saved = viewer.events.wait(|event| match event {
        Event::Transfer(status) if status.direction == Direction::Receiving => {
            match &status.state {
                TransferState::Done(Some(place)) => Some(place.clone()),
                _ => None,
            }
        }
        _ => None,
    });
    assert_eq!(std::fs::read(saved).unwrap(), b"sun");
}

#[test]
fn who_cannot_see_or_press_gets_no_window_to_pick_files_in() {
    let (host, viewer) = pair();
    for (view, control) in [(true, false), (false, true)] {
        let rights = Rights {
            view,
            control,
            ..Rights::FIRST
        };
        host.wait_alone();
        host.node.set_rights(viewer.id(), rights).unwrap();
        let (looks, view) = viewer.look_at(&host);
        looks.pick_files();
        assert!(refusal(&view).contains("see its screen"));
    }
    assert!(!wanted(&host));
}

#[test]
fn a_viewer_puts_the_host_to_sleep_and_hears_why_it_does_not_restart() {
    let (host, viewer) = pair();
    let (looks, view) = viewer.look_at(&host);
    looks.power(PowerAct::Sleep);
    looks.power(PowerAct::Restart);
    assert_eq!(refusal(&view), "Someone else is signed in.");
    let done = host.system.log.all();
    assert!(done.contains(&Done::Power(PowerAct::Sleep)));
}

#[test]
fn the_right_to_control_counts_at_the_moment_of_the_press() {
    let (host, viewer) = pair();
    let (looks, view) = viewer.look_at(&host);
    let rights = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), rights).unwrap();
    looks.power(PowerAct::Sleep);
    assert!(refusal(&view).contains("control"));
    let done = host.system.log.all();
    assert!(!done.iter().any(|done| matches!(done, Done::Power(_))));
}

#[test]
fn a_copy_goes_out_without_a_session_and_nothing_stays_open() {
    let (host, viewer) = pair();
    let copy = ClipboardContent::text("a word for later");
    viewer.node.send_clipboard(host.id(), &copy).unwrap();
    assert_eq!(clipboard_of(&host), Some(copy), "it said so too early");
    eventually(|| viewer.node.sessions().is_empty());
}

#[test]
fn a_copy_that_the_other_device_does_not_take_says_so() {
    let (host, viewer) = pair();
    let copy = ClipboardContent::text("not for you");
    let rights = Rights {
        clipboard: false,
        ..Rights::FIRST
    };
    host.wait_alone();
    host.node.set_rights(viewer.id(), rights).unwrap();
    let why = viewer.node.send_clipboard(host.id(), &copy).unwrap_err();
    assert!(why.to_string().contains("doesn't take copies"), "{why}");
    // The person there switched copies off for all devices.
    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    host.change(|settings| settings.sync_clipboard = false);
    for copy in [copy, ClipboardContent::text("x".repeat(4_000_000))] {
        let why = viewer.node.send_clipboard(host.id(), &copy).unwrap_err();
        assert!(why.to_string().contains("doesn't take copies"), "{why}");
    }
    assert_eq!(clipboard_of(&host), None);
}

#[test]
fn a_copy_over_an_open_session_needs_no_sharing_here() {
    let (host, viewer) = pair();
    viewer.change(|settings| settings.sync_clipboard = false);
    let (_looks, _view) = viewer.look_at(&host);
    let copy = ClipboardContent::text("this one all the same");
    viewer.node.send_clipboard(host.id(), &copy).unwrap();
    assert_eq!(clipboard_of(&host), Some(copy));
    assert_eq!(viewer.node.sessions().len(), 1);
}

#[test]
fn a_copy_that_does_not_fit_there_says_so() {
    let (host, viewer) = pair();
    host.change(|settings| settings.clipboard_max_bytes = 70_000);
    let copy = ClipboardContent::text("x".repeat(80_000));
    let why = viewer.node.send_clipboard(host.id(), &copy).unwrap_err();
    assert!(why.to_string().contains("too large"), "{why}");
}

#[test]
fn a_file_that_failed_is_sent_again_by_its_number() {
    let (host, viewer) = pair();
    let file = viewer.dir.path().join("late.txt");
    std::fs::write(&file, "still here").unwrap();
    let rights = Rights {
        files: false,
        ..Rights::FIRST
    };
    host.wait_alone();
    host.node.set_rights(viewer.id(), rights).unwrap();
    let first = viewer.node.send_files(host.id(), vec![file]).unwrap()[0];
    viewer.events.wait(|event| match event {
        Event::Transfer(status) if status.id == first => {
            matches!(status.state, TransferState::Failed(_)).then_some(())
        }
        _ => None,
    });
    downloads(&host);
    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    let second = viewer.node.send_again(first).unwrap();
    assert_ne!(first, second);
    viewer.events.wait(|event| match event {
        Event::Transfer(status) if status.id == second => {
            matches!(status.state, TransferState::Done(_)).then_some(())
        }
        _ => None,
    });
    assert!(viewer.node.send_again(first).is_err(), "it went through");
}
