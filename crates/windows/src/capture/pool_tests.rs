use std::cell::Cell;

use super::*;

#[test]
fn what_is_dropped_is_lent_again() {
    let pool = Pool::default();
    let made = Cell::new(0);
    let take = || {
        pool.take(|| {
            made.set(made.get() + 1);
            Ok::<_, ()>(made.get())
        })
        .unwrap()
    };
    let (first, second) = (take(), take());
    assert_eq!((*first, *second), (1, 2));
    drop(first);
    assert_eq!(*take(), 1);
    drop((second, (0..9).map(|_| take()).collect::<Vec<_>>()));
    assert_eq!(shelf(&pool.spare).len(), SPARES);
}

#[test]
fn a_borrower_may_outlive_the_pool() {
    let pool = Pool::default();
    let lent = pool.take(|| Ok::<_, ()>(vec![1_u8, 2])).unwrap();
    drop(pool);
    assert_eq!(lent.as_ref(), [1, 2]);
}

#[test]
fn a_failure_to_make_one_is_passed_on() {
    let pool: Pool<u8> = Pool::default();
    assert_eq!(pool.take(|| Err("full")).err(), Some("full"));
}
