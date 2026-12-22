use std::time::Duration;

use super::*;

fn ip(last: u16) -> IpAddr {
    IpAddr::from([0x2001, 0xDB8, 0, 0, 0, 0, 0, last])
}

#[test]
fn ten_strikes_and_a_second_each() {
    let start = Instant::now();
    let mut strikes = Strikes::default();
    for _ in 0..10 {
        assert!(strikes.may_try(ip(1), start));
        strikes.strike(ip(1), start);
    }
    assert!(!strikes.may_try(ip(1), start));
    assert!(strikes.may_try(ip(2), start));
    let later = start + Duration::from_secs(1);
    assert!(strikes.may_try(ip(1), later));
    strikes.strike(ip(1), later);
    assert!(!strikes.may_try(ip(1), later));
    assert!(strikes.may_try(ip(1), start + Duration::from_secs(60)));
}

#[test]
fn it_never_grows_without_end() {
    let start = Instant::now();
    let mut strikes = Strikes::default();
    for number in 0..5000 {
        strikes.strike(ip(number), start + Duration::from_micros(number.into()));
    }
    assert_eq!(strikes.list.len(), ADDRESSES);
    assert!(strikes.list.contains_key(&ip(4999)));
}
