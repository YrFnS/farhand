use super::*;

const NEVER: fn() -> Result<Option<u32>, ()> = || panic!("it is changed already");

#[test]
fn the_last_one_puts_back_what_the_first_one_found() {
    let mut loan = Loan::new();
    assert_eq!(loan.take(|| Ok::<_, ()>(Some(7))), Ok(()));
    assert_eq!(loan.take(NEVER), Ok(()));
    assert_eq!(loan.give_back(), None);
    assert_eq!(loan.take(NEVER), Ok(()));
    assert_eq!(loan.give_back(), None);
    assert_eq!(loan.give_back(), Some(7));
    // The person may have changed it since, so the next one asks again.
    assert_eq!(loan.take(|| Ok::<_, ()>(Some(8))), Ok(()));
    assert_eq!(loan.give_back(), Some(8));
}

#[test]
fn what_was_right_or_couldnt_be_changed_isnt_put_back() {
    let mut loan = Loan::<u32>::new();
    assert_eq!(loan.take(|| Ok::<_, ()>(None)), Ok(()));
    assert_eq!(loan.give_back(), None);
    assert_eq!(loan.take(|| Err("no")), Err("no"));
    assert_eq!(loan.take(|| Ok::<_, ()>(Some(9))), Ok(()));
    assert_eq!(loan.give_back(), Some(9));
}
