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

#[test]
fn a_way_that_looks_far_is_measured_again_only_after_a_handshake() {
    let handshake = Route {
        round_trip: ms(18),
        quickest: ms(18),
        relayed: false,
    };
    assert!(only_handshake(handshake));
    for known in [
        Route {
            quickest: ms(3),
            ..handshake
        },
        Route {
            quickest: ms(17),
            ..handshake
        },
        Route {
            relayed: true,
            ..handshake
        },
    ] {
        assert!(!only_handshake(known), "{known:?}");
    }
}
