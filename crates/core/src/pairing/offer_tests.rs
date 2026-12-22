use super::*;

const LONG: Duration = Duration::from_secs(60);

fn attempt(offers: &Offers) -> Option<Try<'_>> {
    if let Begin::Try(attempt) = offers.begin() {
        Some(attempt)
    } else {
        None
    }
}

#[test]
fn nothing_is_open_by_itself() {
    assert!(matches!(Offers::default().begin(), Begin::Closed));
}

#[test]
fn secrets_are_new_each_time_and_the_code_has_eight_digits() {
    let offers = Offers::default();
    let (_, first) = offers.open(LONG).unwrap();
    let (_, second) = offers.open(LONG).unwrap();
    assert_ne!(first.secret, second.secret);
    for code in [first.code, second.code] {
        assert_eq!(code.len(), 8);
        assert!(code.bytes().all(|b| b.is_ascii_digit()));
    }
}

#[test]
fn three_wrong_tries_burn_it() {
    let offers = Offers::default();
    offers.open(LONG).unwrap();
    assert!(!attempt(&offers).unwrap().wrong());
    assert!(!attempt(&offers).unwrap().wrong());
    assert!(attempt(&offers).unwrap().wrong());
    assert!(matches!(offers.begin(), Begin::Closed));
}

#[test]
fn one_at_a_time_and_only_one() {
    let offers = Offers::default();
    offers.open(LONG).unwrap();
    let first = attempt(&offers).unwrap();
    assert!(matches!(offers.begin(), Begin::Busy));
    drop(first);
    let second = attempt(&offers).unwrap();
    assert!(second.accept());
    assert!(!second.accept());
    drop(second);
    assert!(matches!(offers.begin(), Begin::Closed));
}

#[test]
fn an_offer_that_was_replaced_or_ran_out_accepts_nobody() {
    let offers = Offers::default();
    let (old, _) = offers.open(LONG).unwrap();
    let late = attempt(&offers).unwrap();
    offers.open(LONG).unwrap();
    assert!(!late.accept());
    assert!(!late.wrong());
    assert!(!offers.close_number(old));
    drop(late);
    assert!(attempt(&offers).is_some());

    offers.open(Duration::from_millis(1)).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    assert!(matches!(offers.begin(), Begin::Closed));
}

#[test]
fn tries_that_prove_nothing_run_out_too() {
    let offers = Offers::default();
    offers.open(LONG).unwrap();
    for _ in 0..TRIES {
        assert!(attempt(&offers).is_some());
    }
    assert!(attempt(&offers).is_none());
}
