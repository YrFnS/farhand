use farhand_proto::MacAddress;

use super::*;

fn target(mac: [u8; 6], broadcast: &[[u8; 4]]) -> WakeTarget {
    WakeTarget {
        mac: MacAddress(mac),
        broadcast: broadcast.iter().map(|ip| (*ip).into()).collect(),
    }
}

#[test]
fn nonsense_from_another_device_is_dropped() {
    let good = target([2, 0, 0, 0, 0, 1], &[[192, 168, 1, 255]]);
    let reach = cleaned(Reach {
        relays: vec![
            "https://relay.example.org/".into(),
            "file:///etc/passwd".into(),
            format!("https://{}.example.org", "x".repeat(300)),
        ],
        wake: vec![
            target(
                [2, 0, 0, 0, 0, 1],
                &[[0, 0, 0, 0], [192, 168, 1, 255], [224, 0, 0, 1]],
            ),
            target([0; 6], &[[192, 168, 1, 255]]),
            target([0xff; 6], &[[192, 168, 1, 255]]),
            target([2, 0, 0, 0, 0, 2], &[]),
        ],
    });
    assert_eq!(reach.relays, ["https://relay.example.org/"]);
    assert_eq!(reach.wake, [good]);
}

#[test]
fn nobody_can_fill_the_list() {
    let networks = [[10, 0, 0, 255]; 100];
    let reach = cleaned(Reach {
        relays: vec!["https://relay.example.org".into(); 100],
        wake: vec![target([2, 0, 0, 0, 0, 1], &networks); 100],
    });
    assert_eq!(reach.relays.len(), MOST_RELAYS);
    assert_eq!(reach.wake.len(), MOST_CARDS);
    assert!(
        reach
            .wake
            .iter()
            .all(|t| t.broadcast.len() == MOST_NETWORKS)
    );
}
