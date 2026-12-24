//! A PC's program for notifications, as far as farhand uses one.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use farhand_linux::testing::eventually;
use zbus::blocking::{Connection, connection};
use zbus::zvariant::OwnedValue;

use crate::pc::Pc;

type Said = Arc<Mutex<Vec<(String, String)>>>;

pub struct Notes {
    said: Said,
    _bus: Connection,
}

struct Service(Said);

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Service {
    #[expect(clippy::too_many_arguments, reason = "the desktops agreed on it")]
    fn notify(
        &self,
        _program: &str,
        _instead_of: u32,
        _icon: &str,
        title: String,
        text: String,
        _actions: Vec<String>,
        _hints: HashMap<String, OwnedValue>,
        _time: i32,
    ) -> u32 {
        self.0.lock().unwrap().push((title, text));
        1
    }
}

impl Notes {
    pub fn on(pc: &Pc) -> Self {
        let said = Said::default();
        let address = format!("unix:path={}", pc.sway.folder.join("bus").display());
        let bus = connection::Builder::address(address.as_str())
            .and_then(|bus| bus.name("org.freedesktop.Notifications"))
            .and_then(|bus| bus.serve_at("/org/freedesktop/Notifications", Service(said.clone())))
            .and_then(connection::Builder::build);
        Self {
            said,
            _bus: bus.unwrap(),
        }
    }

    pub fn wait_for(&self, title: &str, text: &str) {
        eventually(&format!("\"{title}: {text}\""), || {
            let said = self.said.lock().unwrap();
            let is = |note: &(String, String)| note.0 == title && note.1.contains(text);
            said.iter().any(is).then_some(())
        });
    }
}
