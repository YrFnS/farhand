//! The running app. It lives on the thread of the windows, and other threads
//! reach it with [`post`].

#[cfg(target_os = "linux")]
mod above;
mod acts;
#[cfg(windows)]
mod admin;
mod browse;
mod events;
mod hosting;
mod news;
mod questions;
mod requests;
mod strip;
mod ui;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(windows)]
use std::sync::Weak;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use farhand_core::{Events, NodeConfig, PairingOffer, SessionStatus, Settings, TransferStatus};
use farhand_platform::HostBackend;
use farhand_proto::{Codec, Platform};
use slint::{Timer, TimerMode};
use winit::window::WindowId;

use crate::backend::Pc;
use crate::control::Instance;
use crate::lang::tr;
use crate::net::Net;
use crate::prefs::{Prefs, Store};
use crate::viewer::{Viewers, Wants, make_window};
use crate::{MainWindow, Tray, shell};

pub struct App {
    /// Nothing when the network part didn't start, and why.
    net: Result<Arc<Net>, String>,
    pc: Arc<Pc>,
    prefs: Prefs,
    store: Store,
    main: Option<MainWindow>,
    rows: ui::Rows,
    tray: Option<Tray>,
    hosting: hosting::Hosting,
    pub viewers: Viewers,
    offer: Option<(PairingOffer, Instant)>,
    sessions: Vec<SessionStatus>,
    transfers: Vec<TransferStatus>,
    dropped: Vec<PathBuf>,
    browsing: Option<browse::Browsing>,
    #[cfg(target_os = "linux")]
    lid: crate::sys::lid::Lid,
    /// A window to pick files for another device is open.
    picking: Arc<AtomicBool>,
    /// What to say once there is a window.
    notice: Option<(String, bool)>,
    news: news::News,
    ticker: Timer,
    // Other farhands find this one until it is dropped.
    _instance: Option<Instance>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs now, on the windows' thread. Nothing happens before the start, after
/// the end, or inside another call: what comes from a window's own callback
/// uses [`post`].
pub fn with(act: impl FnOnce(&mut App)) {
    APP.with(|app| {
        if let Ok(mut app) = app.try_borrow_mut()
            && let Some(app) = app.as_mut()
        {
            act(app);
            // The event loop may go to sleep right after this.
            app.draw();
        }
    });
}

/// Runs soon, on the windows' thread. For any thread.
pub fn post(act: impl FnOnce(&mut App) + Send + 'static) {
    // An error means that the app is closing.
    let _ = slint::invoke_from_event_loop(move || with(act));
}

/// Tells the person something nobody asked about. For any thread.
pub fn say(text: String, bad: bool) {
    post(move |app| app.say(text, bad));
}

/// Something counts down: look at it about once a second until it is over.
pub fn keep_ticking() {
    post(App::start_ticking);
}

thread_local! {
    static CODECS: RefCell<Vec<Codec>> = const { RefCell::new(Vec::new()) };
}

/// The formats to ask for, the one to try first at the front.
pub fn codecs() -> Vec<Codec> {
    CODECS.with_borrow(Clone::clone)
}

struct ToApp;

impl Events for ToApp {
    fn event(&self, event: farhand_core::Event) {
        post(move |app| app.event(event));
    }
}

/// What is read off this PC's clipboard at most. The setting, which the core
/// checks, can't be larger.
const LARGEST_COPY: usize = 256 * 1024 * 1024;

/// Where this app keeps its things.
fn folder(demo: bool) -> Result<PathBuf, String> {
    if demo {
        return Ok(std::env::temp_dir().join("farhand-demo"));
    }
    // Not the roaming folder: the key in it is this PC's alone.
    dirs::data_local_dir()
        .map(|folder| folder.join("farhand"))
        .ok_or_else(|| "This account has no folder for its programs' data.".into())
}

fn device_name() -> String {
    let name = if cfg!(windows) {
        std::env::var("COMPUTERNAME").ok()
    } else {
        std::fs::read_to_string("/proc/sys/kernel/hostname").ok()
    };
    name.map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "PC".into())
}

fn first_settings() -> Settings {
    Settings {
        device_name: device_name(),
        download_dir: dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default(),
        ..Settings::default()
    }
}

/// Runs until the person quits.
pub fn run(instance: Instance, background: bool, demo: bool) -> Result<(), String> {
    shell::install()?;
    let folder = folder(demo)?;
    let store = Store::new(&folder);
    let pc = Arc::new(Pc::new(LARGEST_COPY));
    // The first look also tidies up after a farhand that crashed.
    _ = pc.trouble();
    let (prefs, trouble) = store.load();
    crate::lang::choose(prefs.language);
    let config = NodeConfig {
        data_dir: folder,
        platform: if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        },
        app_version: env!("CARGO_PKG_VERSION").into(),
        first_settings: first_settings(),
        backend: Arc::clone(&pc) as Arc<dyn HostBackend>,
        events: Arc::new(ToApp),
    };
    let net = Net::start(config, demo)
        .map(Arc::new)
        .map_err(|error| tr!("Nothing can connect: {why}", why = error));
    let weak = net.as_ref().ok().map(Arc::downgrade);
    let listening = instance.listen(requests::handler(weak));
    #[cfg(windows)]
    {
        // That thread doesn't keep it either.
        let net = net.as_ref().ok().map(Arc::downgrade);
        crate::sys::keyboard::start(Box::new(move || {
            if let Some(net) = net.as_ref().and_then(Weak::upgrade) {
                net.stop_all();
            }
        }));
    }
    #[cfg(target_os = "linux")]
    crate::sys::signals::listen(quit);
    let mut app = App {
        net,
        pc,
        prefs,
        store,
        main: None,
        rows: ui::Rows::default(),
        tray: None,
        hosting: hosting::Hosting::default(),
        viewers: Viewers::default(),
        offer: None,
        sessions: Vec::new(),
        transfers: Vec::new(),
        dropped: Vec::new(),
        browsing: None,
        #[cfg(target_os = "linux")]
        lid: crate::sys::lid::Lid::default(),
        picking: Arc::default(),
        notice: None,
        news: news::News::default(),
        ticker: Timer::default(),
        _instance: Some(instance),
    };
    app.settings_changed();
    app.start_tray();
    if let Some(trouble) = trouble {
        app.say(trouble, true);
    }
    if let Err(error) = listening {
        app.say(
            tr!("farhand's commands won't work: {why}", why = error),
            true,
        );
    }
    if !background {
        app.show_main();
    }
    APP.set(Some(app));
    #[cfg(windows)]
    with(|app| app.become_administrator(background));
    let result = slint::run_event_loop_until_quit();
    let_go();
    result.map_err(|error| format!("The windows stopped: {error}"))
}

/// Ends everything, and lets another farhand run.
pub fn let_go() {
    // Out of its place first: what is dropped may still ask for the app.
    let app = APP.take();
    drop(app);
    crate::viewer::close_decoders();
}

pub fn quit() {
    // It fails only when the loop has ended already.
    let _ = slint::quit_event_loop();
}

impl App {
    /// What this app draws itself, if anything of it changed.
    pub fn draw(&self) {
        self.viewers.draw_overlays();
        self.hosting.draw();
    }

    fn net(&self) -> Result<&Arc<Net>, String> {
        self.net.as_ref().map_err(Clone::clone)
    }

    fn say(&mut self, text: String, bad: bool) {
        if bad {
            self.tell("farhand".into(), text.clone());
        }
        self.notice = Some((text, bad));
        self.show_notice();
    }

    /// Says what went wrong, if something did.
    fn check<T, E: ToString>(&mut self, result: Result<T, E>) -> Option<T> {
        result
            .map_err(|error| self.say(error.to_string(), true))
            .ok()
    }

    /// What of the settings this app acts on itself.
    fn settings_changed(&mut self) {
        let settings = self.net().map(|net| net.settings());
        CODECS.set(settings.unwrap_or_default().codecs);
        self.stay_awake();
        #[cfg(windows)]
        {
            let result = crate::sys::keyboard::set_stop_key(&self.prefs.stop_key);
            self.check(result);
        }
    }

    // Looking at another device.

    pub fn connect(&mut self, device: farhand_proto::DeviceId) {
        if self.viewers.show(device) {
            return;
        }
        let Some(net) = self.check(self.net().cloned()) else {
            return;
        };
        let wants = Wants {
            quality: self.prefs.quality(&net.settings()),
            sound: self.prefs.viewer_sound,
            stats: self.prefs.viewer_stats,
            grab: self.prefs.viewer_grab,
            pointer: self.prefs.viewer_pointer,
        };
        let name = self.name_of(device);
        // Only inside the event loop can a window be made.
        let asked = i_slint_backend_winit::invoke_from_active_event_loop(move |event_loop| {
            let window = make_window(event_loop, &name);
            with(|app| {
                let opened =
                    window.and_then(|window| app.viewers.open(&net, window, device, name, wants));
                app.check(opened);
            });
        });
        self.check(asked);
    }

    pub fn viewer_connects(&mut self, id: WindowId) {
        if let Ok(net) = &self.net {
            self.viewers.connect(id, net);
        }
    }

    // Time.

    fn start_ticking(&mut self) {
        if !self.ticker.running() {
            self.ticker
                .start(TimerMode::Repeated, Duration::from_millis(500), || {
                    with(App::tick);
                });
        }
    }

    /// The timer stops when nothing counts down, so an idle app doesn't wake
    /// up.
    fn tick(&mut self) {
        let now = Instant::now();
        let (due, waiting) = self.viewers.tick(now);
        for id in due {
            self.viewer_connects(id);
        }
        let offering = self.show_offer(now);
        let asking = self.hosting.tick(now);
        if !waiting && !offering && !asking {
            self.ticker.stop();
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.viewers.close_all();
        if let Some(tray) = &self.tray {
            let _ = tray.hide();
        }
        if let Ok(net) = &self.net {
            net.close_pairing();
        }
    }
}
