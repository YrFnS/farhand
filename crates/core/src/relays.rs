//! Keeps to the relays that the settings name, and says so when none of them
//! can be used.

use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::RelayStatus;
use iroh::{Endpoint, RelayConfig, Watcher};
use tokio::time::{Instant, sleep_until};

use crate::endpoint::{own_addresses, own_relays};
use crate::shared::Shared;
use crate::{RelayMode, Settings};

/// A relay may be out of reach for this long before anyone hears of it. A
/// phone that changes its network needs a few seconds.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });
/// How often to look whether this device is on a network again.
const OFFLINE: Duration = Duration::from_secs(30);

/// Whether the running network can take the relays over without a restart.
/// Between modes it can't: `Off` leaves out all that could ask a server.
pub(crate) fn can_follow(running: &RelayMode, settings: &Settings) -> bool {
    *running == settings.relay
        || matches!(
            (running, &settings.relay),
            (RelayMode::Own(_), RelayMode::Own(_))
        )
}

/// Runs for as long as the node does.
pub(crate) async fn run(shared: Arc<Shared>) {
    let mut wanted = shared.relay.subscribe();
    let mut using = wanted.borrow_and_update().clone();
    if using == RelayMode::Off {
        return;
    }
    let mut status = shared.endpoint.home_relay_status();
    let mut trouble = Trouble::default();
    loop {
        let now = status.get();
        let next = if now.iter().any(RelayStatus::is_connected) {
            trouble = Trouble::default();
            None
        } else if own_addresses(&shared.endpoint)
            .iter()
            .all(|address| address.ip().is_loopback())
        {
            // Without any network the relay isn't what is wrong.
            trouble.since = None;
            Some(Instant::now() + OFFLINE)
        } else {
            let (due, text) = trouble.look(&using, now.first(), Instant::now());
            if let Some(text) = text {
                shared.events.notice(text.for_device(&shared));
            }
            due
        };
        let wait = async {
            match next {
                Some(at) => sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = shared.stop.cancelled() => return,
            changed = wanted.changed() => {
                if changed.is_err() {
                    return;
                }
                let now = wanted.borrow_and_update().clone();
                follow(&shared.endpoint, &using, &now).await;
                using = now;
                trouble = Trouble::default();
            }
            updated = status.updated() => {
                if updated.is_err() {
                    return;
                }
            }
            () = wait => {}
        }
    }
}

/// Adds before it removes, so that there is always one to wait at.
async fn follow(endpoint: &Endpoint, before: &RelayMode, now: &RelayMode) {
    // The settings were checked when they were saved.
    let before = own_relays(before).unwrap_or_default();
    let now = own_relays(now).unwrap_or_default();
    for relay in now.iter().filter(|relay| !before.contains(relay)) {
        let config = Arc::new(RelayConfig::from(relay.clone()));
        endpoint.insert_relay(relay.clone(), config).await;
    }
    for relay in before.iter().filter(|relay| !now.contains(relay)) {
        endpoint.remove_relay(relay).await;
    }
}

#[derive(Default)]
struct Trouble {
    since: Option<Instant>,
    /// The same thing isn't said twice.
    said: Option<Why>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    NotAllowed,
    Version,
    Unreachable,
}

struct Said {
    why: Why,
    relay: String,
    detail: String,
}

impl Trouble {
    /// When to look again, and what to say now.
    fn look(
        &mut self,
        using: &RelayMode,
        status: Option<&RelayStatus>,
        now: Instant,
    ) -> (Option<Instant>, Option<Said>) {
        let due = *self.since.get_or_insert(now) + PATIENCE;
        if now < due {
            return (Some(due), None);
        }
        let error = status.and_then(RelayStatus::last_error);
        let why = match status {
            Some(status) if status.auth_denied_reason().is_some() => Why::NotAllowed,
            Some(status) if status.is_protocol_incompatible() => Why::Version,
            Some(_) | None => Why::Unreachable,
        };
        if self.said == Some(why) {
            return (None, None);
        }
        self.said = Some(why);
        let said = Said {
            why,
            relay: status.map_or_else(|| name(using), |status| status.url().to_string()),
            detail: error.map_or_else(
                || String::from("it doesn't answer"),
                |error| format!("{error:#}"),
            ),
        };
        (None, Some(said))
    }
}

fn name(using: &RelayMode) -> String {
    match using {
        RelayMode::Off | RelayMode::Public => String::from("the free relays"),
        RelayMode::Own(urls) => urls.join(", "),
    }
}

impl Said {
    fn for_device(&self, shared: &Shared) -> String {
        let relay = &self.relay;
        match self.why {
            Why::NotAllowed => format!(
                "The relay {relay} doesn't let this device in. Add this device's id to the \
                 relay's list: {}",
                shared.id
            ),
            Why::Version => format!(
                "The relay {relay} runs a version that can't talk to this farhand. Update both."
            ),
            Why::Unreachable => format!(
                "The relay {relay} can't be reached, so devices away from this network can't \
                 connect. Check its address in the settings and that it runs. ({})",
                self.detail
            ),
        }
    }
}
