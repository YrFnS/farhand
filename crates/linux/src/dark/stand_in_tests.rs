//! Stands in for the desktop where Sway can't: without a graphics card its
//! screens have no colours to change. It answers as Hyprland's code does.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use wayland_protocols_wlr::gamma_control::v1::server::zwlr_gamma_control_manager_v1::{
    self as manager, ZwlrGammaControlManagerV1,
};
use wayland_protocols_wlr::gamma_control::v1::server::zwlr_gamma_control_v1::{
    self as control, ZwlrGammaControlV1,
};
use wayland_server::backend::{ClientId, GlobalId};
use wayland_server::protocol::wl_output::{self, Mode, Subpixel, Transform, WlOutput};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New,
    Resource,
};

const LEVELS: u32 = 256;

/// One screen, and what its colours become.
#[derive(Default)]
struct Screen {
    /// `None` while they are as they always are.
    ramp: Option<Vec<u8>>,
    /// Another program has them.
    refuses: bool,
    /// The last ramp it was given, also when that is gone.
    last: Vec<u8>,
    control: Option<ZwlrGammaControlV1>,
}

#[derive(Default)]
struct Scene {
    /// By name. What was plugged in or out shows in the globals a moment
    /// later.
    screens: BTreeMap<String, Screen>,
}

type Shared = Arc<Mutex<Scene>>;

struct Desktop(Shared);

pub struct StandIn {
    pub socket: PathBuf,
    scene: Shared,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn lock(scene: &Shared) -> MutexGuard<'_, Scene> {
    scene.lock().unwrap_or_else(PoisonError::into_inner)
}

impl StandIn {
    pub fn start(name: &str, screens: &[&str]) -> Self {
        let socket = std::env::temp_dir().join(format!("fh-dark-{}-{name}", std::process::id()));
        let scene = Shared::default();
        let (stop, shared) = (Arc::<AtomicBool>::default(), scene.clone());
        let listening = ListeningSocket::bind_absolute(socket.clone()).unwrap();
        let ends = stop.clone();
        let stand_in = Self {
            socket,
            scene,
            stop,
            thread: Some(std::thread::spawn(move || run(&listening, shared, &ends))),
        };
        for screen in screens {
            stand_in.plug(screen);
        }
        stand_in
    }

    pub fn plug(&self, screen: &str) {
        let screens = &mut lock(&self.scene).screens;
        screens.insert(screen.into(), Screen::default());
    }

    /// First it loses its colours, then it goes.
    pub fn unplug(&self, screen: &str) {
        self.fail(screen);
        lock(&self.scene).screens.remove(screen);
    }

    /// Takes the colours from whoever has them.
    pub fn fail(&self, screen: &str) {
        let mut scene = lock(&self.scene);
        let screen = scene.screens.get_mut(screen).unwrap();
        screen.ramp = None;
        if let Some(control) = screen.control.take() {
            control.failed();
        }
    }

    pub fn refuse(&self, screen: &str) {
        lock(&self.scene).screens.get_mut(screen).unwrap().refuses = true;
    }

    /// What it was given last for the darkest, a middle and the brightest red.
    pub fn last(&self, screen: &str) -> [u16; 3] {
        let last = &lock(&self.scene).screens[screen].last;
        [0, 128, 255].map(|level| u16::from_ne_bytes([last[level * 2], last[level * 2 + 1]]))
    }

    /// The names of the screens that show nothing.
    pub fn dark(&self) -> Vec<String> {
        let scene = lock(&self.scene);
        let black = |screen: &Screen| {
            let ramp = screen.ramp.as_ref();
            ramp.is_some_and(|ramp| ramp.iter().all(|byte| *byte == 0))
        };
        let dark = scene.screens.iter().filter(|(_, screen)| black(screen));
        dark.map(|(name, _)| name.clone()).collect()
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        _ = self.thread.take().map(JoinHandle::join);
    }
}

fn run(listening: &ListeningSocket, scene: Shared, ends: &AtomicBool) {
    let mut display = Display::<Desktop>::new().unwrap();
    let mut handle = display.handle();
    handle.create_global::<Desktop, ZwlrGammaControlManagerV1, _>(1, ());
    let mut offered: BTreeMap<String, GlobalId> = BTreeMap::new();
    let mut desktop = Desktop(scene.clone());
    while !ends.load(Ordering::Relaxed) {
        let here: Vec<String> = lock(&scene).screens.keys().cloned().collect();
        offered.retain(|name, global| {
            let stays = here.contains(name);
            if !stays {
                handle.disable_global::<Desktop>(global.clone());
            }
            stays
        });
        for name in here {
            offered.entry(name.clone()).or_insert_with(|| {
                handle.create_global::<Desktop, WlOutput, String>(4, name.clone())
            });
        }
        if let Some(stream) = listening.accept().unwrap() {
            handle.insert_client(stream, Arc::new(())).unwrap();
        }
        display.dispatch_clients(&mut desktop).unwrap();
        display.flush_clients().unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
}

impl GlobalDispatch<WlOutput, String> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        name: &String,
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(new, name.clone());
        let (make, model) = (String::new(), String::new());
        output.geometry(
            0,
            0,
            0,
            0,
            Subpixel::Unknown,
            make,
            model,
            Transform::Normal,
        );
        output.mode(Mode::Current, 1920, 1080, 60_000);
        output.name(name.clone());
        output.done();
    }
}

impl Dispatch<WlOutput, String> for Desktop {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &String,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl GlobalDispatch<ZwlrGammaControlManagerV1, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZwlrGammaControlManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<ZwlrGammaControlManagerV1, ()> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        _: &ZwlrGammaControlManagerV1,
        request: manager::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::GetGammaControl { id, output } = request {
            let name = output.data::<String>().unwrap().clone();
            let control = init.init(id, name.clone());
            let mut scene = lock(&desktop.0);
            match scene.screens.get_mut(&name) {
                Some(screen) if !screen.refuses && screen.control.is_none() => {
                    control.gamma_size(LEVELS);
                    screen.control = Some(control);
                }
                _ => control.failed(),
            }
        }
    }
}

impl Dispatch<ZwlrGammaControlV1, String> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        control: &ZwlrGammaControlV1,
        request: control::Request,
        name: &String,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let control::Request::SetGamma { fd } = request {
            let mut ramp = Vec::new();
            File::from(fd).read_to_end(&mut ramp).unwrap();
            assert_eq!(ramp.len(), LEVELS as usize * 6);
            let mut scene = lock(&desktop.0);
            if let Some(screen) = scene.screens.get_mut(name)
                && screen.control.as_ref() == Some(control)
            {
                screen.last.clone_from(&ramp);
                screen.ramp = Some(ramp);
            }
        }
    }

    /// Also when its program is gone.
    fn destroyed(desktop: &mut Self, _: ClientId, control: &ZwlrGammaControlV1, name: &String) {
        let mut scene = lock(&desktop.0);
        if let Some(screen) = scene.screens.get_mut(name)
            && screen.control.as_ref() == Some(control)
        {
            screen.control = None;
            screen.ramp = None;
        }
    }
}
