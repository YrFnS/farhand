use super::*;

#[test]
fn it_slows_down_and_gives_up() {
    let mut backoff = Backoff::default();
    let waits: Vec<_> = std::iter::from_fn(|| backoff.next()).collect();
    assert_eq!(waits.len(), WAITS.len());
    assert!(waits.is_sorted());
    assert_eq!(backoff.next(), None);
    backoff.worked();
    assert_eq!(backoff.next(), Some(Duration::from_secs(1)));
}
