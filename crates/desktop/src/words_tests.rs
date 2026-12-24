use std::path::PathBuf;

use farhand_core::TransferId;

use super::*;

#[test]
fn times_are_said_the_way_people_do() {
    assert_eq!(ago(100, 70), "just now");
    assert_eq!(ago(200, 100), "1 minute ago");
    assert_eq!(ago(8000, 0), "2 hours ago");
    assert_eq!(ago(200_000, 0), "2 days ago");
    assert_eq!(ago(0, 50), "just now");
    assert_eq!(left(119), "Works for 1:59 more");
}

#[test]
fn sizes_never_show_a_thousand_of_a_unit() {
    assert_eq!(bytes(999), "999 B");
    assert_eq!(bytes(1000), "1.0 KB");
    assert_eq!(bytes(999_999), "1.0 MB");
    assert_eq!(bytes(4_700_000_000), "4.7 GB");
}

#[test]
fn codes_are_shown_in_halves_and_read_without_them() {
    assert_eq!(code("12345678"), "1234 5678");
    assert_eq!(code("ab"), "ab");
    assert_eq!(plain_code(" 1234-56 78 "), "12345678");
}

#[test]
fn everyone_who_controls_is_counted() {
    let names = |n: usize| -> Vec<String> { (0..n).map(|i| format!("Phone {i}")).collect() };
    assert_eq!(controlled_by(&names(0)), "");
    assert_eq!(controlled_by(&names(1)), "Phone 0 controls this PC");
    assert_eq!(
        controlled_by(&names(3)),
        "Phone 0 and 2 more control this PC"
    );
}

#[test]
fn only_a_broken_connection_is_tried_again() {
    let again = |reason| ended(reason, "Desk").2;
    assert!(again(EndReason::Failed));
    for reason in [
        EndReason::Closed,
        EndReason::Stopped,
        EndReason::NotAllowed,
        EndReason::Unpaired,
        EndReason::Version,
    ] {
        assert!(!again(reason), "{reason:?}");
    }
}

#[test]
fn a_transfer_says_where_it_goes() {
    let mut status = TransferStatus {
        id: TransferId(1),
        device: DeviceId([0; 32]),
        direction: Direction::Sending,
        name: "a.zip".into(),
        size: 2_000_000,
        done: 500_000,
        state: TransferState::Running,
    };
    assert_eq!(transfer(&status, "Phone"), "500.0 KB of 2.0 MB to Phone");
    status.direction = Direction::Receiving;
    status.state = TransferState::Done(Some(PathBuf::from("/a.zip")));
    assert_eq!(transfer(&status, "Phone"), "Received from Phone, 2.0 MB");
}

#[test]
fn files_that_ended_are_told_of_together() {
    let file = |name: &str, state: TransferState| TransferStatus {
        id: TransferId(1),
        device: DeviceId([0; 32]),
        direction: Direction::Receiving,
        name: name.into(),
        size: 1,
        done: 1,
        state,
    };
    let done = |name| file(name, TransferState::Done(None));
    let failed = |name| file(name, TransferState::Failed("The disk is full.".into()));
    assert_eq!(files_ended(&[done("a.jpg")]), "a.jpg arrived");
    assert_eq!(files_ended(&[done("a"), done("b")]), "2 files arrived");
    assert_eq!(
        files_ended(&[done("a"), failed("b"), done("c")]),
        "2 files arrived\nb didn't get through: The disk is full."
    );
}

#[test]
fn a_reason_starts_like_a_sentence() {
    assert_eq!(sentence("that screen is off"), "That screen is off");
    assert_eq!(sentence("هذه شاشة"), "هذه شاشة");
    assert_eq!(sentence(""), "");
}
