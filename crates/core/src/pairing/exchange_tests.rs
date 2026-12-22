use std::cell::Cell;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::wire::wire_bytes;

const JOINER: DeviceId = DeviceId([1; 32]);
const OFFERER: DeviceId = DeviceId([2; 32]);

fn binding(session: u8) -> Binding {
    Binding {
        joiner: JOINER,
        offerer: OFFERER,
        session: [session; 32],
    }
}

struct Outcome {
    joined: Result<(), ExchangeError>,
    offered: Result<(), ExchangeError>,
    accepted: bool,
}

async fn run(by: By, password: &[u8], ours: Binding, theirs: Binding) -> Outcome {
    let (a, b) = tokio::io::duplex(4096);
    let (mut a_from, mut a_to) = tokio::io::split(a);
    let (mut b_from, mut b_to) = tokio::io::split(b);
    let accepted = Cell::new(false);
    let passwords = |by| match by {
        By::Link => b"secret".to_vec(),
        By::Code => b"12345678".to_vec(),
    };
    let accept = || {
        accepted.set(true);
        true
    };
    let offered = async {
        let result = offer(&mut b_to, &mut b_from, passwords, &theirs, accept).await;
        // As a connection that is closed.
        let _ = b_to.shutdown().await;
        result
    };
    let (joined, offered) =
        tokio::join!(join(&mut a_to, &mut a_from, by, password, &ours), offered);
    Outcome {
        joined,
        offered,
        accepted: accepted.get(),
    }
}

#[tokio::test]
async fn both_passwords_work() {
    for (by, password) in [(By::Link, &b"secret"[..]), (By::Code, b"12345678")] {
        let outcome = run(by, password, binding(9), binding(9)).await;
        outcome.joined.unwrap();
        outcome.offered.unwrap();
        assert!(outcome.accepted);
    }
}

#[tokio::test]
async fn anything_else_fails_before_the_offer_is_used() {
    let swapped = Binding {
        joiner: OFFERER,
        offerer: JOINER,
        session: [9; 32],
    };
    let stranger = Binding {
        joiner: DeviceId([3; 32]),
        ..binding(9)
    };
    let cases = [
        (By::Code, &b"12345679"[..], binding(9)),
        (By::Link, b"12345678", binding(9)),
        (By::Code, b"secret", binding(9)),
        (By::Code, b"", binding(9)),
        // The right code over another TLS session, or by another key.
        (By::Code, b"12345678", binding(8)),
        (By::Code, b"12345678", swapped),
        (By::Code, b"12345678", stranger),
    ];
    for (by, password, ours) in cases {
        let outcome = run(by, password, ours, binding(9)).await;
        assert!(matches!(outcome.offered, Err(ExchangeError::Wrong)));
        assert!(outcome.joined.is_err());
        assert!(!outcome.accepted);
    }
}

/// The offering side must say nothing that depends on the password until the
/// other side has proven itself, but for the exchange, which hides it.
#[tokio::test]
async fn a_wrong_try_gets_no_proof_to_work_on() {
    let (mut a, b) = tokio::io::duplex(4096);
    let (mut b_from, mut b_to) = tokio::io::split(b);
    let mut offering = Box::pin(async move {
        let password = |_| b"12345678".to_vec();
        let result = offer(&mut b_to, &mut b_from, password, &binding(9), || true).await;
        drop((b_to, b_from));
        result
    });
    let cheat = async {
        let (joiner, offerer) = identities(&binding(9));
        let password = spake_password(By::Code, b"00000000");
        let (_, exchange) = Spake2::<Ed25519Group>::start_a(&password, &joiner, &offerer);
        let start = Start {
            protocol: PROTOCOL,
            by: By::Code,
            exchange,
        };
        write_message(&mut a, &start).await.unwrap();
        let _: Reply = read_message(&mut a).await.unwrap();
        write_message(&mut a, &Proof([0; 32])).await.unwrap();
        let mut rest = Vec::new();
        a.read_to_end(&mut rest).await.unwrap();
        rest
    };
    let (result, rest) = tokio::join!(&mut offering, cheat);
    assert!(matches!(result, Err(ExchangeError::Wrong)));
    assert!(rest.is_empty());
}

#[tokio::test]
async fn a_message_sent_back_proves_nothing() {
    let (a, b) = tokio::io::duplex(4096);
    let (mut a_from, mut a_to) = tokio::io::split(a);
    let (mut b_from, mut b_to) = tokio::io::split(b);
    let echo = async {
        let start: Start = read_message(&mut b_from).await.unwrap();
        let reply = Reply {
            exchange: start.exchange,
        };
        write_message(&mut b_to, &reply).await.unwrap();
    };
    let binding = binding(9);
    let (result, ()) = tokio::join!(join(&mut a_to, &mut a_from, By::Code, b"1", &binding), echo);
    assert!(matches!(result, Err(ExchangeError::Wrong)));
}

#[test]
fn the_messages_are_the_wire() {
    let start = Start {
        protocol: 1,
        by: By::Code,
        exchange: vec![7, 8],
    };
    assert_eq!(wire_bytes(&start), [1, 1, 2, 7, 8]);
    assert_eq!(wire_bytes(&Reply { exchange: vec![9] }), [1, 9]);
    assert_eq!(wire_bytes(&Proof([5; 32])), [5; 32]);
}
