use std::sync::Arc;

use farhand_platform::HostBackend;
use farhand_proto::{DeviceId, DeviceInfo, Platform};
use iroh::Endpoint;
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::RelayMode;
use crate::clock::Clock;
use crate::dark_screen::DarkScreens;
use crate::events::EventSender;
use crate::guard::Guard;
use crate::kind::Kind;
use crate::knock::Knocks;
use crate::nearby::Nearby;
use crate::own_screen::OwnScreens;
use crate::pairing::Offers;
use crate::session::Sessions;
use crate::session::approval::Approvals;
use crate::store::Store;
use crate::sync::Clipboards;
use crate::transfers::Transfers;
use crate::video::looks::Looks;

/// Everything the node's tasks and threads work with.
pub(crate) struct Shared {
    pub kind: Kind,
    pub id: DeviceId,
    pub platform: Platform,
    pub app_version: String,
    pub clock: Clock,
    pub store: Arc<Store>,
    pub endpoint: Endpoint,
    /// The relays in use. Turning them on or off waits for a restart.
    pub relay: watch::Sender<RelayMode>,
    /// What the network was started with. A change waits for a restart.
    pub port: u16,
    pub backend: Arc<dyn HostBackend>,
    pub events: EventSender,
    pub nearby: Nearby,
    pub knocks: Knocks,
    pub offers: Offers,
    pub approvals: Approvals,
    pub sessions: Sessions,
    pub guard: Guard,
    pub own_screens: OwnScreens,
    pub dark_screens: DarkScreens,
    pub looks: Arc<Looks>,
    pub transfers: Arc<Transfers>,
    pub clipboards: Clipboards,
    pub runtime: Handle,
    /// The node is being dropped.
    pub stop: CancellationToken,
    /// What the node waits for then.
    pub tasks: TaskTracker,
}

impl Shared {
    /// What this device says about itself to one it is paired with.
    pub(crate) fn info(&self) -> DeviceInfo {
        DeviceInfo {
            name: self.store.settings().device_name,
            platform: self.platform,
            app_version: self.app_version.clone(),
        }
    }

    pub(crate) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.tasks.spawn_on(task, &self.runtime);
    }
}
