use super::Twins;

fn kept(deltas: &[(f64, f64)]) -> usize {
    let mut twins = Twins::default();
    deltas.iter().filter(|delta| !twins.again(**delta)).count()
}

#[test]
fn the_second_of_each_pair_goes() {
    let a = (1.0, 0.0);
    let b = (2.0, -1.0);
    assert_eq!(kept(&[a, a, b, b, b, b, a, a]), 4);
    // One from before the pointer was held.
    assert_eq!(kept(&[b, a, a, b, b]), 3);
}

#[test]
fn a_server_that_tells_once_loses_nothing_for_long() {
    let steps: Vec<_> = (0..5).map(|n| (f64::from(n), 0.0)).collect();
    assert_eq!(kept(&steps), 5);
    let mut same = steps;
    same.extend([(1.0, 0.0); 100]);
    assert_eq!(kept(&same), 105);
}
