use super::*;

fn plain(report: &[Finger]) -> Vec<(u32, (i32, i32), Contact)> {
    report.iter().map(|f| (f.slot, f.at, f.contact)).collect()
}

#[test]
fn every_report_holds_every_finger() {
    let mut fingers = Fingers::default();
    let report = fingers.report(7, TouchPhase::Down, (1, 1));
    assert_eq!(plain(&report), [(0, (1, 1), Contact::Down)]);
    let report = fingers.report(9, TouchPhase::Down, (5, 5));
    assert_eq!(
        plain(&report),
        [(0, (1, 1), Contact::Held), (1, (5, 5), Contact::Down)]
    );
    let report = fingers.report(7, TouchPhase::Move, (2, 1));
    let held = [(0, (2, 1), Contact::Held), (1, (5, 5), Contact::Held)];
    assert_eq!(plain(&report), held);
    assert_eq!(plain(&fingers.still_there()), held);
    // It leaves from where it was, and its number is free again.
    let report = fingers.report(7, TouchPhase::Up, (90, 90));
    assert_eq!(
        plain(&report),
        [(0, (2, 1), Contact::Up), (1, (5, 5), Contact::Held)]
    );
    let report = fingers.report(8, TouchPhase::Down, (3, 3));
    assert_eq!(
        plain(&report),
        [(1, (5, 5), Contact::Held), (0, (3, 3), Contact::Down)]
    );
    let report = fingers.cancel_all();
    assert!(report.iter().all(|f| f.contact == Contact::Cancelled));
    assert!(fingers.still_there().is_empty() && fingers.cancel_all().is_empty());
}

#[test]
fn fingers_that_make_no_sense_are_left_out() {
    let mut fingers = Fingers::default();
    for phase in [TouchPhase::Move, TouchPhase::Up, TouchPhase::Cancel] {
        assert!(fingers.report(1, phase, (0, 0)).is_empty());
    }
    for id in 0..12 {
        let report = fingers.report(id, TouchPhase::Down, (0, 0));
        assert_eq!(report.is_empty(), id >= 10);
    }
    // A second press without a release is only a movement.
    let report = fingers.report(3, TouchPhase::Down, (4, 4));
    assert_eq!(report.len(), 10);
    assert_eq!(plain(&report)[3], (3, (4, 4), Contact::Held));
}
