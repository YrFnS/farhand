//! What a network that loses packets does to a click. It needs root and an
//! empty network, so it runs only when asked to:
//!
//! `unshare --net cargo test -p farhand-core away::loss -- --ignored
//! --nocapture`

use std::process::Command;
use std::time::{Duration, Instant};

use farhand_proto::{InputEvent, PointerButton};

use crate::tests::setup::pair;

fn run(line: &str) {
    let mut words = line.split_whitespace();
    let program = words.next().unwrap();
    assert!(
        Command::new(program)
            .args(words)
            .status()
            .unwrap()
            .success(),
        "{line}"
    );
}

#[test]
#[ignore = "needs root and a network of its own"]
fn a_lost_click_comes_again_soon() {
    run("ip link set lo up");
    let (host, viewer) = pair();
    let (looking, _view) = viewer.look_at(&host);
    run("iptables -A INPUT -p udp -m statistic --mode random --probability 0.1 -j DROP");
    let mut took: Vec<Duration> = (0..400)
        .map(|number| {
            let start = Instant::now();
            looking.input(InputEvent::Button {
                button: PointerButton::Left,
                down: number % 2 == 0,
            });
            while host.system.inputs().len() <= number {
                assert!(start.elapsed() < Duration::from_secs(5), "it never came");
                std::thread::sleep(Duration::from_micros(200));
            }
            let took = start.elapsed();
            std::thread::sleep(Duration::from_millis(40));
            took
        })
        .collect();
    took.sort();
    let part = |share: usize| took[(took.len() * share / 100).min(took.len() - 1)];
    println!(
        "one packet in ten lost: {:?} typical, {:?} for the slowest twentieth, {:?} at worst",
        part(50),
        part(95),
        part(100)
    );
    assert!(part(95) < Duration::from_millis(25), "{:?}", part(95));
}
