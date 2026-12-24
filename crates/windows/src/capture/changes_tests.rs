use super::*;

const LONG: Duration = Duration::from_secs(9);

fn drawn(ticks: i64) -> Report {
    Report {
        drawn: ticks,
        ..Report::default()
    }
}

fn pointer(ticks: i64, corner: Option<(i32, i32)>) -> Report {
    Report {
        pointed: ticks,
        corner,
        ..Report::default()
    }
}

#[test]
fn a_picture_that_was_drawn_counts_at_once() {
    let now = Instant::now();
    let mut changes = Changes::new();
    assert!(changes.is_new(&drawn(7)));
    assert_eq!(changes.note(&drawn(7), now), Some(When::Ticks(7)));
    assert_eq!(changes.wait(LONG, now), LONG);
}

#[test]
fn a_first_picture_that_was_not_drawn_waits_for_a_better_one() {
    let now = Instant::now();
    let mut changes = Changes::new();
    let moved = pointer(5, Some((1, 2)));
    assert!(changes.is_new(&moved));
    assert_eq!(changes.note(&moved, now), None);
    assert!(!changes.is_new(&moved));
    assert_eq!(changes.note(&moved, now), None);
    assert_eq!(changes.wait(LONG, now), DOUBT);
    assert!(!changes.settle(now + DOUBT / 2));
    // Nothing better came, so the screen just stands still.
    assert!(changes.settle(now + DOUBT));
    assert!(!changes.settle(now + DOUBT));
    assert_eq!(changes.pointer(), Some((1, 2)));
    // Or it came.
    changes.restart();
    assert_eq!(changes.note(&moved, now), None);
    assert_eq!(changes.note(&drawn(9), now), Some(When::Ticks(9)));
    assert!(!changes.settle(now + DOUBT));
}

#[test]
fn a_moving_pointer_is_a_change_only_where_it_shows() {
    let now = Instant::now();
    for wanted in [true, false] {
        let mut changes = Changes::new();
        changes.set_pointer(wanted);
        changes.note(&drawn(1), now);
        let mut note = |report| changes.note(&report, now).filter(|_| wanted);
        let when = |ticks| wanted.then_some(When::Ticks(ticks));
        assert_eq!(note(pointer(2, None)), None);
        assert_eq!(note(pointer(3, Some((4, 4)))), when(3));
        // It left for another screen, so it has to go from this one.
        assert_eq!(note(pointer(5, None)), when(5));
        assert_eq!(note(pointer(6, None)), None);
    }
    let mut changes = Changes::new();
    changes.set_pointer(false);
    changes.note(&drawn(1), now);
    assert_eq!(changes.note(&pointer(3, Some((4, 4))), now), None);
    assert_eq!(changes.pointer(), None);
}

#[test]
fn a_new_shape_shows_even_if_the_pointer_stays() {
    let now = Instant::now();
    let mut changes = Changes::new();
    changes.note(&drawn(1), now);
    changes.note(&pointer(2, Some((4, 4))), now);
    let shape = Report {
        new_shape: true,
        ..Report::default()
    };
    assert_eq!(changes.note(&shape, now), Some(When::Now));
    assert_eq!(changes.pointer(), Some((4, 4)));
    // The place in a report without a time means nothing.
    let stale = Report {
        corner: Some((9, 9)),
        ..drawn(3)
    };
    changes.note(&stale, now);
    assert_eq!(changes.pointer(), Some((4, 4)));
}

#[test]
fn switching_the_pointer_is_a_change_of_its_own() {
    let now = Instant::now();
    let mut changes = Changes::new();
    changes.set_pointer(false);
    // There is nothing to draw it over yet.
    assert!(!changes.redraw());
    changes.note(&drawn(1), now);
    changes.drawn();
    assert!(!changes.redraw());
    changes.set_pointer(false);
    assert!(!changes.redraw());
    changes.set_pointer(true);
    assert!(changes.redraw());
    changes.drawn();
    assert!(!changes.redraw());
}
