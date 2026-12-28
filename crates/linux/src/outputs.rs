//! The desktop's screens, kept up to date on any connection.

use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, PoisonError};

use farhand_platform::Result;
use farhand_proto::ScreenId;
use wayland_client::backend::protocol::Message;
use wayland_client::backend::{Backend, ObjectData, ObjectId};
use wayland_client::protocol::wl_output::{self, Transform, WlOutput};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Proxy, WEnum};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_manager_v1::{
    self as manager, ZxdgOutputManagerV1,
};
use wayland_protocols::xdg::xdg_output::zv1::client::zxdg_output_v1::{self, ZxdgOutputV1};

use crate::wire::{Global, Globals, Link, gone};

#[derive(Debug, Clone, PartialEq)]
pub struct OutputInfo {
    pub name: String,
    /// In pixels, before rotation.
    pub mode: (u32, u32),
    /// In thousandths of a hertz, or 0 where the desktop doesn't say.
    pub refresh: u32,
    pub transform: Transform,
    /// In the units pointers move in, after rotation.
    pub logical: Option<(u32, u32)>,
    /// The top left corner on the whole desktop, in the same units.
    pub position: (i32, i32),
}

impl OutputInfo {
    pub fn is_sideways(&self) -> bool {
        matches!(
            self.transform,
            Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
        )
    }

    /// In pixels, the way a person sees it.
    pub fn size(&self) -> (u32, u32) {
        let (width, height) = self.mode;
        if self.is_sideways() {
            (height, width)
        } else {
            (width, height)
        }
    }

    /// How many pixels one unit of pointer movement is.
    pub fn scale(&self) -> f64 {
        match self.logical {
            Some((width, _)) if width > 0 => f64::from(self.size().0) / f64::from(width),
            _ => 1.0,
        }
    }
}

struct Told {
    building: OutputInfo,
    /// What the last complete description said, and how many came.
    current: OutputInfo,
    count: u32,
}

struct Listener(Mutex<Told>);

impl Listener {
    fn change(&self, change: impl FnOnce(&mut Told)) {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// Hears both of the objects that describe one screen.
impl ObjectData for Listener {
    fn event(
        self: Arc<Self>,
        backend: &Backend,
        message: Message<ObjectId, OwnedFd>,
    ) -> Option<Arc<dyn ObjectData>> {
        let connection = Connection::from_backend(backend.clone());
        if message.sender_id.interface().name == WlOutput::interface().name {
            if let Ok((_, event)) = WlOutput::parse_event(&connection, message) {
                self.change(|told| told.hear(event));
            }
        } else if let Ok((_, event)) = ZxdgOutputV1::parse_event(&connection, message) {
            self.change(|told| told.hear_place(&event));
        }
        None
    }

    fn destroyed(&self, _: ObjectId) {}
}

impl Told {
    fn hear_place(&mut self, event: &zxdg_output_v1::Event) {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "the rest says nothing farhand uses"
        )]
        match event {
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                self.building.logical = Some((positive(*width), positive(*height)));
            }
            zxdg_output_v1::Event::LogicalPosition { x, y } => self.building.position = (*x, *y),
            _ => {}
        }
    }

    fn hear(&mut self, event: wl_output::Event) {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "the rest says nothing farhand uses"
        )]
        match event {
            wl_output::Event::Geometry {
                transform: WEnum::Value(transform),
                ..
            } => self.building.transform = transform,
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                refresh,
            } if flags.contains(wl_output::Mode::Current) => {
                self.building.mode = (positive(width), positive(height));
                self.building.refresh = positive(refresh);
            }
            wl_output::Event::Name { name } => self.building.name = name,
            wl_output::Event::Done if self.current != self.building => {
                self.current = self.building.clone();
                self.count = self.count.wrapping_add(1);
            }
            _ => {}
        }
    }
}

fn positive(n: i32) -> u32 {
    n.try_into().unwrap_or(0)
}

#[derive(Clone)]
pub struct Output {
    global: u32,
    pub proxy: WlOutput,
    listener: Arc<Listener>,
}

impl Output {
    pub fn info(&self) -> OutputInfo {
        self.told(|told| told.current.clone())
    }

    /// Goes up when the mode, the rotation or the scale changes.
    pub fn changes(&self) -> u32 {
        self.told(|told| told.count)
    }

    fn told<T>(&self, read: impl FnOnce(&Told) -> T) -> T {
        read(
            &self
                .listener
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    }
}

/// Every screen this connection has asked about.
#[derive(Default)]
pub struct Outputs {
    known: Vec<Output>,
}

impl Outputs {
    /// Asks about screens that came since the last time, and forgets those
    /// that left.
    pub fn refresh<S: 'static>(&mut self, link: &mut Link<S>) -> Result<&[Output]> {
        let present = link.globals.all(WlOutput::interface().name);
        self.known
            .retain(|output| present.iter().any(|global| global.name == output.global));
        let new: Vec<&Global> = present
            .iter()
            .filter(|global| self.known.iter().all(|output| output.global != global.name))
            .collect();
        if new.is_empty() {
            return Ok(&self.known);
        }
        let logical = logical_sizes(&link.globals);
        for global in new {
            let output = listen(&link.globals, global).ok_or_else(|| gone(&link.connection))?;
            if let Some(sizes) = &logical {
                let request = manager::Request::GetXdgOutput {
                    output: output.proxy.clone(),
                };
                _ = sizes.send_constructor::<ZxdgOutputV1>(request, output.listener.clone());
            }
            self.known.push(output);
        }
        // Whether the objects that give logical sizes come in one round or
        // two is the desktop's choice.
        link.sync()?;
        link.sync()?;
        Ok(&self.known)
    }

    pub fn is_here(output: &Output, globals: &Globals) -> bool {
        globals
            .all(WlOutput::interface().name)
            .iter()
            .any(|global| global.name == output.global)
    }
}

fn listen(globals: &Globals, global: &Global) -> Option<Output> {
    let listener = Arc::new(Listener(Mutex::new(Told {
        building: OutputInfo {
            // Desktops from before screens had names are still told apart.
            name: format!("screen {}", global.name),
            mode: (0, 0),
            refresh: 0,
            transform: Transform::Normal,
            logical: None,
            position: (0, 0),
        },
        current: OutputInfo {
            name: String::new(),
            mode: (0, 0),
            refresh: 0,
            transform: Transform::Normal,
            logical: None,
            position: (0, 0),
        },
        count: 0,
    })));
    let request = wl_registry::Request::Bind {
        name: global.name,
        id: (WlOutput::interface(), global.version.min(4)),
    };
    let proxy = globals
        .registry
        .send_constructor(request, listener.clone())
        .ok()?;
    Some(Output {
        global: global.name,
        proxy,
        listener,
    })
}

fn logical_sizes(globals: &Globals) -> Option<ZxdgOutputManagerV1> {
    let global = globals.find(ZxdgOutputManagerV1::interface().name)?;
    let request = wl_registry::Request::Bind {
        name: global.name,
        id: (ZxdgOutputManagerV1::interface(), global.version.min(3)),
    };
    globals
        .registry
        .send_constructor(request, Arc::new(Silent))
        .ok()
}

/// For objects that never say anything.
pub struct Silent;

impl ObjectData for Silent {
    fn event(
        self: Arc<Self>,
        _: &Backend,
        _: Message<ObjectId, OwnedFd>,
    ) -> Option<Arc<dyn ObjectData>> {
        None
    }

    fn destroyed(&self, _: ObjectId) {}
}

/// Numbers for screens that stay the same while the program runs, also for a
/// monitor that is unplugged and comes back.
#[derive(Default)]
pub struct Names(Mutex<Vec<String>>);

impl Names {
    pub fn id(&self, name: &str) -> ScreenId {
        let mut names = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let at = names.iter().position(|n| n == name).unwrap_or_else(|| {
            names.push(name.to_owned());
            names.len() - 1
        });
        ScreenId(u32::try_from(at + 1).unwrap_or(u32::MAX))
    }

    /// One of `outputs` by its number.
    pub fn find(&self, id: ScreenId, outputs: &[Output]) -> Option<Output> {
        outputs
            .iter()
            .find(|output| self.id(&output.info().name) == id)
            .cloned()
    }
}
