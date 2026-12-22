use std::sync::mpsc;

use super::*;
use crate::Events;
use crate::events::EventThread;

struct Tell(Mutex<mpsc::Sender<Event>>);

impl Events for Tell {
    fn event(&self, event: Event) {
        let _ = lock(&self.0).send(event);
    }
}

fn events() -> (EventThread, mpsc::Receiver<Event>) {
    let (sender, receiver) = mpsc::channel();
    let thread = EventThread::start(Arc::new(Tell(Mutex::new(sender)))).unwrap();
    (thread, receiver)
}

#[tokio::test]
async fn a_made_up_crowd_is_limited_and_changes_are_told_once() {
    let (thread, receiver) = events();
    let found = Found {
        devices: Mutex::new(HashMap::new()),
        changed: watch::Sender::new(()),
        events: thread.sender(),
    };
    let seen = |name: &str| Seen {
        name: name.into(),
        service: name.into(),
        addresses: vec![],
    };
    for number in 0..200 {
        found.add(DeviceId([number; 32]), seen(&format!("d{number}")));
    }
    assert_eq!(lock(&found.devices).len(), MOST);
    found.add(DeviceId([0; 32]), seen("d0"));
    found.remove("d0");
    found.remove("d0");
    assert_eq!(lock(&found.devices).len(), MOST - 1);
    thread.stop();
    assert_eq!(receiver.try_iter().count(), MOST + 1);
}

/// Two devices on this computer's own network. Some build machines have none
/// that passes multicast on, and then there is nothing to test with.
#[tokio::test(flavor = "multi_thread")]
async fn devices_find_each_other_and_say_goodbye() {
    let (thread, _receiver) = events();
    let (a, b) = (DeviceId([0xA1; 32]), DeviceId([0xB2; 32]));
    let first = Nearby::start(a, 47_801, thread.sender());
    let second = Nearby::start(b, 47_802, thread.sender());
    first.announce(Some("desk"));
    let addresses = second.wait_for(a, Duration::from_secs(5)).await;
    if addresses.is_empty() {
        eprintln!("no multicast here, so mDNS was not tested");
        return;
    }
    assert!(addresses.iter().all(|address| address.port() == 47_801));
    assert!(second.devices().contains(&(a, "desk".into())));
    assert!(first.addresses(a).is_empty(), "it found itself");

    first.announce(Some("new name"));
    wait(|| second.devices().contains(&(a, "new name".into()))).await;
    first.announce(None);
    wait(|| second.devices().iter().all(|(id, _)| *id != a)).await;
    tokio::task::spawn_blocking(move || {
        first.stop();
        second.stop();
    })
    .await
    .unwrap();
}

async fn wait(until: impl Fn() -> bool) {
    for _ in 0..500 {
        if until() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it never happened");
}
