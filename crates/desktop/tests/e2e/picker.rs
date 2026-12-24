//! A desktop's window to pick files in, as far as farhand uses one. The person
//! in front of it picks what the test says, at once.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use farhand_linux::testing::eventually;
use zbus::blocking::{Connection, connection};
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::pc::Pc;

type Titles = Arc<Mutex<Vec<String>>>;

pub struct Picker {
    asked: Titles,
    _bus: Connection,
}

struct Portal {
    asked: Titles,
    picks: PathBuf,
}

#[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
impl Portal {
    async fn open_file(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        _parent: &str,
        title: String,
        options: HashMap<String, OwnedValue>,
    ) -> OwnedObjectPath {
        self.asked.lock().unwrap().push(title);
        // The answer goes to a place that both sides can work out.
        let sender = header
            .sender()
            .unwrap()
            .trim_start_matches(':')
            .replace('.', "_");
        let token = String::try_from(options["handle_token"].try_clone().unwrap()).unwrap();
        let place = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        let place = ObjectPath::try_from(place).unwrap();
        let uri = format!("file://{}", self.picks.display());
        let results = HashMap::from([("uris", Value::from(vec![uri]))]);
        let to = SignalEmitter::new(bus, place.clone()).unwrap();
        to.emit(
            "org.freedesktop.portal.Request",
            "Response",
            &(0_u32, results),
        )
        .await
        .unwrap();
        place.into()
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        4
    }
}

impl Picker {
    pub fn on(pc: &Pc, picks: PathBuf) -> Self {
        let asked = Titles::default();
        let portal = Portal {
            asked: Arc::clone(&asked),
            picks,
        };
        let address = format!("unix:path={}", pc.sway.folder.join("bus").display());
        let bus = connection::Builder::address(address.as_str())
            .and_then(|bus| bus.name("org.freedesktop.portal.Desktop"))
            .and_then(|bus| bus.serve_at("/org/freedesktop/portal/desktop", portal))
            .and_then(connection::Builder::build);
        Self {
            asked,
            _bus: bus.unwrap(),
        }
    }

    pub fn wait_for(&self, title: &str) {
        eventually(&format!("a window called {title}"), || {
            let asked = self.asked.lock().unwrap();
            asked.iter().any(|one| one == title).then_some(())
        });
    }
}
