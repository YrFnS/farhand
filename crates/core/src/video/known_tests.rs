use super::*;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// Right after the start the mean is mostly the handshake, for which a slow
/// phone takes tens of milliseconds even on the same network.
#[test]
fn a_slow_handshake_doesn_t_make_a_home_network_a_far_one() {
    let home = Route {
        round_trip: ms(40),
        quickest: ms(3),
        relayed: false,
    };
    assert!(near(home));
    assert!(!near(Route {
        relayed: true,
        ..home
    }));
    assert!(!near(Route {
        quickest: ms(30),
        ..home
    }));
}
