//! A small internet on one computer: a public network with a relay in it,
//! and homes behind routers that translate addresses. Each place is a network
//! namespace of Linux's, and a device lives in one because all of its threads
//! come from a thread in there.

use std::fs::File;
use std::net::SocketAddr;
use std::os::fd::AsFd;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use rustix::thread::{LinkNameSpaceType, move_into_link_name_space};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

pub(super) const RELAY: [u8; 4] = [203, 0, 113, 1];

pub(super) struct Place {
    name: String,
}

/// How a home's router picks the port that a device shows outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Nat {
    /// The same one towards everyone, as most routers at home do.
    Same,
    /// Another one for each address it talks to, as many mobile networks do.
    /// Nobody can guess it.
    Random,
}

impl Place {
    fn new(name: &str) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("fh{}-{number}-{name}", std::process::id());
        run("ip", &["netns", "add", &name]);
        let place = Self { name };
        place.sh("ip link set lo up");
        place
    }

    /// Runs a program's command line in there.
    pub(super) fn sh(&self, line: &str) {
        let mut args = vec!["netns", "exec", &self.name];
        args.extend(line.split_whitespace());
        run("ip", &args);
    }

    /// Runs `work` in there. Threads and sockets that it makes stay.
    pub(super) fn within<T: Send>(&self, work: impl FnOnce() -> T + Send) -> T {
        let result = std::thread::scope(|scope| {
            let inside = scope.spawn(|| {
                let space = File::open(format!("/run/netns/{}", self.name)).unwrap();
                move_into_link_name_space(space.as_fd(), Some(LinkNameSpaceType::Network)).unwrap();
                work()
            });
            inside.join()
        });
        result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    /// A cable from here to there.
    fn cable(&self, card: &str, other: &Self, other_card: &str) {
        let line = format!(
            "link add {card} netns {} type veth peer name {other_card} netns {}",
            self.name, other.name
        );
        run("ip", &line.split(' ').collect::<Vec<_>>());
        self.sh(&format!("ip link set {card} up"));
        other.sh(&format!("ip link set {other_card} up"));
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // It may be gone already, and then there is nothing to do.
        let _ = Command::new("ip")
            .args(["netns", "del", &self.name])
            .status();
    }
}

fn run(program: &str, args: &[&str]) {
    let output = Command::new(program).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{program} {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
}

pub(super) struct Lab {
    /// Joins all that is public.
    net: Place,
    pub relay: Place,
}

pub(super) struct Home {
    pub device: Place,
    pub router: Place,
    number: u8,
}

impl Lab {
    pub(super) fn new() -> Self {
        // What Linux says about its routes comes from the whole program's
        // network, whatever a thread is in. So that one has to be empty.
        let routes = std::fs::read_to_string("/proc/net/route").unwrap();
        assert!(
            routes.lines().count() <= 1,
            "run this as root in an empty network: unshare --net cargo test -p farhand-core \
             away::nat -- --ignored --test-threads=1"
        );
        let net = Place::new("net");
        net.sh("ip link add br0 type bridge");
        net.sh("ip link set br0 up");
        let relay = Place::new("relay");
        relay.cable("wan", &net, "relay");
        net.sh("ip link set relay master br0");
        relay.sh("ip addr add 203.0.113.1/24 dev wan");
        Self { net, relay }
    }

    /// A device at 192.168.`number`.10 behind a router at 203.0.113.`number`.
    pub(super) fn home(&self, number: u8, nat: Nat) -> Home {
        let router = Place::new("router");
        router.cable("wan", &self.net, &format!("home{number}"));
        self.net.sh(&format!("ip link set home{number} master br0"));
        router.sh(&format!("ip addr add 203.0.113.{number}/24 dev wan"));
        router.sh("sysctl -q -w net.ipv4.ip_forward=1");
        let random = match nat {
            Nat::Same => "",
            Nat::Random => "--random-fully",
        };
        router.sh(&format!(
            "iptables -t nat -A POSTROUTING -o wan -j MASQUERADE {random}"
        ));
        // Only answers come in.
        for chain in ["INPUT", "FORWARD"] {
            router.sh(&format!(
                "iptables -A {chain} -i wan -m conntrack --ctstate ESTABLISHED,RELATED -j ACCEPT"
            ));
            router.sh(&format!("iptables -A {chain} -i wan -j DROP"));
        }
        let device = Place::new("device");
        let home = Home {
            device,
            router,
            number,
        };
        home.plug_in(&home.device);
        home
    }
}

impl Home {
    /// Puts a device into this home's network.
    pub(super) fn plug_in(&self, device: &Place) {
        let (card, n) = (format!("lan{}", self.number), self.number);
        self.router.cable("lan", device, &card);
        self.router
            .sh(&format!("ip addr add 192.168.{n}.1/24 dev lan"));
        device.sh(&format!(
            "ip addr add 192.168.{n}.10/24 broadcast 192.168.{n}.255 dev {card}"
        ));
        device.sh(&format!("ip route add default via 192.168.{n}.1"));
    }

    /// Pulls the cable out.
    pub(super) fn unplug(&self) {
        self.router.sh("ip link del lan");
    }

    /// Lets nothing through to another home but what goes over the relay.
    pub(super) fn close(&self, other: &Self) {
        self.towards("-I", other);
    }

    pub(super) fn open(&self, other: &Self) {
        self.towards("-D", other);
    }

    fn towards(&self, change: &str, other: &Self) {
        let other = other.number;
        self.router.sh(&format!(
            "iptables {change} FORWARD -d 203.0.113.{other} -j DROP"
        ));
        self.router.sh(&format!(
            "iptables {change} FORWARD -s 203.0.113.{other} -j DROP"
        ));
    }
}

/// Passes everything on `delay` later, in both directions. It makes the way
/// over the relay a long one, which the kernel here can't do by itself.
pub(super) async fn slow_way(from: SocketAddr, to: SocketAddr, delay: Duration) {
    let listener = TcpListener::bind(from).await.unwrap();
    tokio::spawn(async move {
        while let Ok((caller, _)) = listener.accept().await {
            tokio::spawn(async move {
                let Ok(answerer) = TcpStream::connect(to).await else {
                    return;
                };
                let _ = caller.set_nodelay(true);
                let _ = answerer.set_nodelay(true);
                let (caller_from, caller_to) = caller.into_split();
                let (answerer_from, answerer_to) = answerer.into_split();
                tokio::join!(
                    later(caller_from, answerer_to, delay),
                    later(answerer_from, caller_to, delay)
                );
            });
        }
    });
}

async fn later(
    mut from: impl AsyncReadExt + Unpin,
    mut to: impl AsyncWriteExt + Unpin,
    delay: Duration,
) {
    let (send, mut receive) = mpsc::channel::<(Instant, Vec<u8>)>(10_000);
    let read = async move {
        let mut bytes = vec![0; 64 * 1024];
        while let Ok(len @ 1..) = from.read(&mut bytes).await {
            if send
                .send((Instant::now(), bytes[..len].to_vec()))
                .await
                .is_err()
            {
                return;
            }
        }
    };
    let write = async move {
        while let Some((came, bytes)) = receive.recv().await {
            tokio::time::sleep_until((came + delay).into()).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(read, write);
}
