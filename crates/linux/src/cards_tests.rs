use std::os::unix::fs::symlink;

use super::*;

/// A folder like `/sys/class/net`, which is gone when this is dropped.
struct Cards(std::path::PathBuf);

impl Cards {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("farhand-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn add(&self, name: &str, mac: &str, real: bool) {
        let card = self.0.join(name);
        fs::create_dir_all(&card).unwrap();
        fs::write(card.join("type"), "1\n").unwrap();
        fs::write(card.join("address"), format!("{mac}\n")).unwrap();
        if real {
            fs::create_dir_all(card.join("device")).unwrap();
        }
    }
}

impl Drop for Cards {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_real_cards_in_a_network_count() {
    let cards = Cards::new("cards");
    cards.add("wlan0", "02:00:00:00:00:02", true);
    cards.add("eth0", "02:00:00:00:00:01", true);
    cards.add("unplugged", "02:00:00:00:00:03", true);
    cards.add("docker0", "02:00:00:00:00:04", false);
    cards.add("odd", "00:00:00:00:00:00", true);
    let networks = ["wlan0", "eth0", "docker0", "odd", "lo"]
        .map(|name| (String::from(name), Ipv4Addr::new(192, 168, 1, 255)));
    let found = targets(&cards.0, &networks);
    let macs: Vec<String> = found.iter().map(|target| target.mac.to_string()).collect();
    assert_eq!(macs, ["02:00:00:00:00:01", "02:00:00:00:00:02"]);
    assert_eq!(found[0].broadcast, [Ipv4Addr::new(192, 168, 1, 255)]);
}

#[test]
fn a_card_in_a_bridge_has_the_bridges_network() {
    let cards = Cards::new("bridge");
    cards.add("eth0", "02:00:00:00:00:01", true);
    cards.add("br0", "02:00:00:00:00:01", false);
    symlink(cards.0.join("br0"), cards.0.join("eth0/master")).unwrap();
    let networks = [(String::from("br0"), Ipv4Addr::new(10, 0, 0, 255))];
    let found = targets(&cards.0, &networks);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].broadcast, [Ipv4Addr::new(10, 0, 0, 255)]);
}

/// Whatever this machine has, reading it works and gives nothing silly.
#[test]
fn this_pcs_own_cards() {
    let found = wake_targets();
    println!("{found:?}");
    assert!(found.iter().all(|target| target.mac.is_of_one_card()));
    assert!(found.iter().all(|target| !target.broadcast.is_empty()));
}
