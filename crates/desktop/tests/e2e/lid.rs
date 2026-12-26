//! What of systemd's login service farhand uses, and when.

use std::io::{ErrorKind, PipeReader, Read, pipe};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use farhand_linux::testing::eventually;
use zbus::blocking::{Connection, connection};
use zbus::zvariant::OwnedFd;

use crate::alone;
use crate::pc::Pc;
use crate::picture::{FULL_HD, paired};

/// Each promise that was given: what it is for, and the end that closes with
/// it.
type Promises = Arc<Mutex<Vec<(String, PipeReader)>>>;

struct Login(Promises);

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Login {
    #[allow(clippy::unused_async, reason = "zbus wants it so")]
    async fn inhibit(&self, what: String, who: &str, _why: &str, mode: &str) -> OwnedFd {
        assert_eq!((who, mode), ("farhand", "block"));
        let (ours, theirs) = pipe().unwrap();
        self.0.lock().unwrap().push((what, ours));
        std::os::fd::OwnedFd::from(theirs).into()
    }
}

fn login(pc: &Pc) -> (Promises, Connection) {
    let promises = Promises::default();
    let bus = connection::Builder::address(pc.bus_address().as_str())
        .and_then(|bus| bus.name("org.freedesktop.login1"))
        .and_then(|bus| bus.serve_at("/org/freedesktop/login1", Login(Arc::clone(&promises))))
        .and_then(connection::Builder::build);
    (promises, bus.unwrap())
}

/// Whether the promise is kept no longer. Waits for that.
fn is_over(promise: PipeReader) -> bool {
    let (sender, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut promise = promise;
        let end = match promise.read(&mut [0]) {
            Ok(count) => count == 0,
            Err(error) => error.kind() != ErrorKind::Interrupted,
        };
        _ = sender.send(end);
    });
    ended.recv_timeout(Duration::from_secs(10)).unwrap_or(false)
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_closed_lid_is_ignored_while_a_device_is_connected() {
    let _alone = alone();
    let mut session = paired(FULL_HD, FULL_HD, &|_| {});
    let (promises, _bus) = login(&session.host);
    session.start();
    std::thread::sleep(Duration::from_millis(500));
    assert!(promises.lock().unwrap().is_empty(), "nobody is connected");
    session.connect();
    let (what, promise) = eventually("a promise", || promises.lock().unwrap().pop());
    assert_eq!(what, "handle-lid-switch");
    session.viewer.kill();
    assert!(is_over(promise), "the laptop may sleep again");
}
