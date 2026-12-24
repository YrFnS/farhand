use super::*;

const A: ApprovalId = ApprovalId(1);
const B: ApprovalId = ApprovalId(2);

fn two(now: Instant) -> Questions {
    let mut questions = Questions::default();
    questions.ask(A, "a".into(), 10, now);
    assert_eq!(questions.first(now).unwrap().name, "a");
    questions.ask(B, "b".into(), 30, now);
    assert_eq!(questions.first(now).unwrap().name, "a");
    questions
}

#[test]
fn a_yes_is_for_the_device_on_the_screen() {
    let now = Instant::now();
    let mut questions = two(now);
    assert_eq!(questions.answer(true, now), Some(A));
    // The window still shows the first one.
    assert_eq!(questions.answer(true, now), None);
    assert_eq!(questions.first(now).unwrap().name, "b");
}

#[test]
fn a_yes_just_after_a_question_ended_is_for_nobody() {
    // It gave up, and the window hasn't been drawn since.
    let now = Instant::now();
    let mut questions = two(now);
    questions.over(A);
    assert_eq!(questions.answer(true, now), None);

    // Its time was over, and another took its place under the hand.
    let mut questions = two(now);
    let later = now + Duration::from_secs(11);
    assert_eq!(questions.first(later).unwrap().name, "b");
    let click = later + Duration::from_millis(200);
    assert_eq!(questions.answer(true, click), None);
    assert_eq!(questions.waiting(), 1);
    // Looking again doesn't start the time over.
    questions.first(later + NOTICED / 2);
    assert_eq!(questions.answer(true, later + NOTICED), Some(B));
}

#[test]
fn a_no_is_taken_at_once() {
    let now = Instant::now();
    let mut questions = two(now);
    questions.over(A);
    questions.first(now);
    assert_eq!(questions.answer(false, now), Some(B));
    assert!(questions.first(now).is_none());
    // The next one is not in anybody's place.
    questions.ask(A, "a".into(), 10, now);
    questions.first(now);
    assert_eq!(questions.answer(true, now), Some(A));
}
