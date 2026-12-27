//! Keeps a laptop on when its lid is closed during a session or a file. What
//! closing the lid does is up to systemd or elogind, and either can be asked
//! to leave it.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

const LOGIN: &str = "org.freedesktop.login1";

/// The laptop sleeps as always once this is dropped, or farhand has crashed.
#[derive(Default)]
pub struct Lid {
    wanted: bool,
    /// The bus can take its time, so a thread talks to it.
    helper: Option<Sender<bool>>,
}

impl Lid {
    /// Whether closing the lid is to do nothing for now.
    pub fn ignore(&mut self, wanted: bool) {
        if std::mem::replace(&mut self.wanted, wanted) == wanted {
            return;
        }
        let sent = |helper: &Sender<bool>| helper.send(wanted).is_ok();
        if !self.helper.as_ref().is_some_and(sent) && wanted {
            let (helper, wishes) = channel();
            _ = helper.send(wanted);
            let started = thread::Builder::new()
                .name("lid".into())
                .spawn(move || follow(&wishes));
            self.helper = started.is_ok().then_some(helper);
        }
    }
}

fn follow(wishes: &Receiver<bool>) {
    // The promise lasts for as long as this is open.
    let mut promise: Option<OwnedFd> = None;
    while let Ok(wanted) = wishes.recv() {
        // Many a PC has no lid, or nothing that would look at one.
        promise = if wanted {
            promise.or_else(|| ask().ok())
        } else {
            None
        };
    }
}

fn ask() -> zbus::Result<OwnedFd> {
    let words = (
        "handle-lid-switch",
        "farhand",
        "A device is connected",
        "block",
    );
    Connection::system()?
        .call_method(
            Some(LOGIN),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &words,
        )?
        .body()
        .deserialize()
}
