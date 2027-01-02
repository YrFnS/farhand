//! Brings a node up, and takes it down again.

use std::sync::Arc;
use std::time::Duration;

use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::clock::Clock;
use crate::dark_screen::DarkScreens;
use crate::events::EventThread;
use crate::guard::Guard;
use crate::kind::Kind;
use crate::knock::Knocks;
use crate::nearby::Nearby;
use crate::own_screen::OwnScreens;
use crate::pairing::Offers;
use crate::session::Sessions;
use crate::session::approval::Approvals;
use crate::shared::Shared;
use crate::store::Store;
use crate::sync::Clipboards;
use crate::transfers::Transfers;
use crate::{Error, NodeConfig, Result, accept, disk, endpoint, identity, knock, relays};

pub(crate) struct Running {
    pub shared: Arc<Shared>,
    events: EventThread,
    /// `None` only while this is being dropped.
    runtime: Option<Runtime>,
}

/// How long to wait for the system or another task. None of them should ever
/// come close.
const MOMENT: Duration = Duration::from_secs(1);

impl Running {
    pub(crate) fn start(config: NodeConfig, kind: Kind, adjust: endpoint::Adjust) -> Result<Self> {
        disk::private_dir(&config.data_dir)?;
        let key = identity::load(&config.data_dir)?;
        let id = identity::device_id(&key);
        let (store, notices) = Store::open(&config.data_dir, config.first_settings, kind)?;
        crate::files::forget(&config.data_dir);
        let settings = store.settings();
        let no_threads =
            |error| Error::Network(format!("the system gave farhand no threads: {error}"));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("farhand-net")
            .enable_all()
            .build()
            .map_err(no_threads)?;
        let events = EventThread::start(config.events).map_err(no_threads)?;

        let (endpoint, nearby) = runtime.block_on(async {
            let endpoint = endpoint::bind(key, &settings, kind, adjust).await?;
            let port = endpoint::port(&endpoint).unwrap_or(settings.port);
            let nearby = match kind {
                Kind::Device => {
                    let nearby = Nearby::start(id, port, events.sender());
                    if settings.discoverable {
                        nearby.announce(Some(&settings.device_name));
                    }
                    nearby
                }
                Kind::Door => Nearby::silent(id, port, events.sender()),
            };
            Ok::<_, Error>((endpoint, nearby))
        })?;

        let shared = Arc::new(Shared {
            kind,
            id,
            platform: config.platform,
            app_version: config.app_version,
            clock: Clock::new(),
            store: Arc::new(store),
            endpoint,
            relay: watch::Sender::new(settings.relay),
            port: settings.port,
            backend: config.backend,
            events: events.sender(),
            nearby,
            knocks: Knocks::default(),
            offers: Offers::default(),
            approvals: Approvals::default(),
            sessions: Sessions::default(),
            guard: Guard::default(),
            own_screens: OwnScreens::default(),
            dark_screens: DarkScreens::default(),
            looks: Arc::default(),
            transfers: Arc::new(Transfers::default()),
            clipboards: Clipboards::new(),
            runtime: runtime.handle().clone(),
            stop: CancellationToken::new(),
            tasks: TaskTracker::new(),
        });
        for notice in notices {
            shared.events.notice(notice);
        }
        shared.spawn(accept::run(Arc::clone(&shared)));
        shared.spawn(relays::run(Arc::clone(&shared)));
        match kind {
            Kind::Device => shared.spawn(knock::run(Arc::clone(&shared))),
            // Nobody has to call it back, for it calls no device.
            Kind::Door => {}
        }
        Ok(Self {
            shared,
            events,
            runtime: Some(runtime),
        })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.shared.offers.close();
        self.shared.stop.cancel();
        self.shared.tasks.close();
        let Some(runtime) = self.runtime.take() else {
            return;
        };
        let shared = Arc::clone(&self.shared);
        let stop = move || {
            runtime.block_on(async {
                // Sessions let go of what they hold and say goodbye first.
                // Only then the connections may go.
                let _ = timeout(MOMENT * 3, shared.tasks.wait()).await;
                let _ = timeout(MOMENT, shared.endpoint.close()).await;
            });
            shared.nearby.stop();
            runtime.shutdown_timeout(MOMENT);
        };
        // An app may be on a thread of a runtime of its own, where waiting
        // for this one isn't allowed. So another thread does it.
        let thread = std::thread::Builder::new()
            .name(String::from("farhand-stop"))
            .spawn(stop);
        if let Ok(thread) = thread {
            // An error says that something in there panicked, and then there
            // is nothing left to wait for.
            let _ = thread.join();
        }
        self.events.stop();
    }
}
