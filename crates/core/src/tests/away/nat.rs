//! Two homes behind routers, and what becomes of a session between them. They
//! need root, an empty network and some time, so they run only when asked to:
//!
//! `unshare --net cargo test -p farhand-core away::nat -- --ignored
//! --test-threads=1 --nocapture`

use std::net::UdpSocket;
use std::sync::Arc;
use std::time::{Duration, Instant};

use farhand_proto::{MacAddress, WakeTarget};
use iroh::endpoint::Builder;
use iroh_relay::tls::CaTlsConfig;

use super::lab::{Home, Lab, Nat, Place, RELAY, slow_way};
use super::own;
use super::relay::Relay;
use crate::tests::setup::{Device, Seen, View, join, request};
use crate::util::lock;
use crate::{Stats, Viewer, wake};

/// The relay's port behind the slow way, where there is one.
const HIDDEN: u16 = 4430;

struct World {
    _relay: Relay,
    url: String,
    lab: Lab,
}

impl World {
    /// `delay` is what the relay adds in each direction of each device.
    fn new(delay: Duration) -> Self {
        let lab = Lab::new();
        let relay = lab.relay.within(|| {
            if delay.is_zero() {
                return Relay::whole(RELAY, 443);
            }
            let relay = Relay::whole(RELAY, HIDDEN);
            relay.block_on(slow_way((RELAY, 443).into(), (RELAY, HIDDEN).into(), delay));
            relay
        });
        Self {
            _relay: relay,
            url: String::from("https://203.0.113.1/"),
            lab,
        }
    }

    fn device(&self, place: &Place, name: &str) -> Device {
        place.within(|| Device::adjusted(own(name, &[&self.url]), trusting))
    }
}

/// The relay's certificate is a made-up one.
fn trusting(builder: Builder) -> Builder {
    builder.ca_tls_config(CaTlsConfig::insecure_skip_verify())
}

/// The offer names the addresses of the network that asks for it.
fn join_from(place: &Place, host: &Device, viewer: &Device) {
    place.within(|| join(host, viewer));
}

struct Looking {
    _viewer: Viewer,
    view: Arc<View>,
}

/// What a session looks like once it goes the way it should.
#[derive(Debug)]
#[expect(dead_code, reason = "it is printed")]
struct Way {
    after: Duration,
    /// The longest time without a picture meanwhile.
    frozen: Duration,
    stats: Stats,
}

fn look(host: &Device, viewer: &Device) -> Looking {
    let (looking, view) = viewer.look_at(host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(3);
    Looking {
        _viewer: looking,
        view,
    }
}

impl Looking {
    /// Waits until the way is the one asked for and pictures come over it.
    fn until(&self, relayed: bool, most: Duration) -> Way {
        let start = Instant::now();
        let mut read = self.view.log.all().len();
        let (mut last_picture, mut frozen) = (start, Duration::ZERO);
        loop {
            for seen in self.view.log.all().split_off(read) {
                read += 1;
                match seen {
                    Seen::Picture(..) => {
                        frozen = frozen.max(last_picture.elapsed());
                        last_picture = Instant::now();
                    }
                    Seen::Stats(stats) if stats.relayed == relayed && stats.fps > 5.0 => {
                        return Way {
                            after: start.elapsed(),
                            frozen,
                            stats,
                        };
                    }
                    Seen::Ended(reason) => panic!("the session ended: {reason:?}"),
                    _ => {}
                }
            }
            assert!(start.elapsed() < most, "still not relayed: {relayed}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The numbers of a while from now.
    fn stats_over(&self, seconds: usize) -> Vec<Stats> {
        self.view.log.clear();
        self.view.log.until(|seen| {
            let stats: Vec<Stats> = seen
                .iter()
                .filter_map(|seen| match seen {
                    Seen::Stats(stats) => Some(*stats),
                    _ => None,
                })
                .collect();
            (stats.len() >= seconds).then_some(stats)
        })
    }
}

fn homes(world: &World, one: Nat, other: Nat) -> (Home, Home) {
    (world.lab.home(11, one), world.lab.home(12, other))
}

#[test]
#[ignore = "needs root and an empty network"]
fn a_session_moves_to_the_direct_way_and_back() {
    let world = World::new(Duration::ZERO);
    let (at_host, at_viewer) = homes(&world, Nat::Same, Nat::Same);
    at_host.close(&at_viewer);
    let host = world.device(&at_host.device, "host");
    let viewer = world.device(&at_viewer.device, "viewer");
    join_from(&at_host.device, &host, &viewer);
    let looking = look(&host, &viewer);
    looking.until(true, Duration::from_secs(20));

    for round in 1..=2 {
        at_host.open(&at_viewer);
        let way = looking.until(false, Duration::from_secs(90));
        println!("round {round}, direct: {way:?}");
        at_host.close(&at_viewer);
        let way = looking.until(true, Duration::from_secs(20));
        println!("round {round}, back at the relay: {way:?}");
    }
}

#[test]
#[ignore = "needs root and an empty network"]
fn ordinary_routers_let_the_direct_way_through() {
    let world = World::new(Duration::ZERO);
    let (at_host, at_viewer) = homes(&world, Nat::Same, Nat::Same);
    let host = world.device(&at_host.device, "host");
    let viewer = world.device(&at_viewer.device, "viewer");
    join_from(&at_host.device, &host, &viewer);
    let start = Instant::now();
    let looking = look(&host, &viewer);
    let first = start.elapsed();
    let way = looking.until(false, Duration::from_secs(20));
    println!("first picture after {first:?}, then {way:?}");
}

#[test]
#[ignore = "needs root and an empty network"]
fn random_ports_leave_the_relay() {
    let world = World::new(Duration::ZERO);
    let (at_host, at_viewer) = homes(&world, Nat::Random, Nat::Random);
    let host = world.device(&at_host.device, "host");
    let viewer = world.device(&at_viewer.device, "viewer");
    join_from(&at_host.device, &host, &viewer);
    let looking = look(&host, &viewer);
    for stats in looking.stats_over(12) {
        assert!(stats.relayed && stats.fps > 5.0, "{stats:?}");
    }
}

#[test]
#[ignore = "needs root and an empty network"]
fn what_a_far_relay_costs() {
    for delay in [0, 10, 40] {
        let world = World::new(Duration::from_millis(delay));
        let (at_host, at_viewer) = homes(&world, Nat::Random, Nat::Random);
        let host = world.device(&at_host.device, "host");
        let viewer = world.device(&at_viewer.device, "viewer");
        join_from(&at_host.device, &host, &viewer);
        let looking = look(&host, &viewer);
        let _ = looking.stats_over(4);
        let stats = looking.stats_over(5);
        let last = stats.last().unwrap();
        assert!(last.relayed && last.round_trip_us >= 4_000 * u32::try_from(delay).unwrap());
        println!("{delay} ms on each leg: {last:?}");
    }
}

/// From the Wi-Fi at home to the mobile network, without the app's help.
#[test]
#[ignore = "needs root and an empty network"]
fn a_session_survives_another_network() {
    let world = World::new(Duration::ZERO);
    let (at_host, at_viewer) = homes(&world, Nat::Same, Nat::Same);
    let mobile = world.lab.home(13, Nat::Random);
    mobile.unplug();
    let host = world.device(&at_host.device, "host");
    let viewer = world.device(&at_viewer.device, "viewer");
    join_from(&at_host.device, &host, &viewer);
    let looking = look(&host, &viewer);
    looking.until(false, Duration::from_secs(20));

    at_viewer.unplug();
    mobile.plug_in(&at_viewer.device);
    let way = looking.until(true, Duration::from_secs(20));
    println!("on the mobile network: {way:?}");
    for stats in looking.stats_over(8) {
        assert!(stats.fps > 5.0, "{stats:?}");
    }
}

#[test]
#[ignore = "needs root and an empty network"]
fn a_wake_up_packet_arrives_at_home() {
    let world = World::new(Duration::ZERO);
    let home = world.lab.home(11, Nat::Same);
    let desk = world.device(&home.device, "desk");
    let mac = MacAddress([2, 0, 0, 0, 0, 7]);
    *lock(&desk.system.wake) = vec![WakeTarget {
        mac,
        // As the desk's own system says, and one from another time.
        broadcast: vec![[192, 168, 11, 255].into(), [10, 99, 0, 255].into()],
    }];
    let phone = home
        .router
        .within(|| Device::adjusted(own("phone", &[&world.url]), trusting));
    join_from(&home.device, &desk, &phone);
    let id = desk.id();
    drop(desk);
    // The sleeping computer's card sees what this socket does.
    let card = home
        .device
        .within(|| UdpSocket::bind(("192.168.11.255", wake::PORT)).unwrap());
    card.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    home.router.within(|| phone.node.wake(id)).unwrap();
    let mut bytes = [0; 200];
    for _ in 0..3 {
        let (len, from) = card.recv_from(&mut bytes).unwrap();
        assert_eq!(bytes[..len], wake::packet(mac));
        println!("{len} bytes from {from}");
    }
}
