//! A PC of its own: a desktop, a message bus, sound, and the real farhand.

use std::fs::{self, File};
use std::net::UdpSocket;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use farhand_core::{Event, Events, Node, NodeConfig, Settings};
use farhand_linux::LinuxDesktop;
use farhand_linux::testing::{FakeHyprland, Speakers, Sway, Version, eventually};
use farhand_platform::HostBackend;
use farhand_proto::Platform;

const HYPRLAND: &str = "played";

pub struct Pc {
    pub name: &'static str,
    pub desktop: LinuxDesktop,
    pub farhand: Option<Child>,
    pub speakers: Option<Speakers>,
    pub sway: Sway,
    /// Farhand takes the desktop for this one, if there is one.
    pub hyprland: Option<FakeHyprland>,
    bus: Child,
    pub home: PathBuf,
}

impl Pc {
    pub fn new(name: &'static str, config: &str) -> Self {
        let sway = Sway::start(config);
        let home = sway.folder.join("home");
        fs::create_dir_all(home.join("data/farhand")).unwrap();
        let address = format!("unix:path={}", sway.folder.join("bus").display());
        let bus = Command::new("dbus-daemon")
            .args([
                "--session",
                "--nofork",
                "--nopidfile",
                "--address",
                &address,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        eventually("the bus starts", || {
            sway.folder.join("bus").exists().then_some(())
        });
        Self {
            name,
            desktop: sway.desktop(),
            farhand: None,
            speakers: None,
            sway,
            hyprland: None,
            bus,
            home,
        }
    }

    /// Gives it a stand-in for Hyprland's own socket. It says yes to a
    /// screen, and Sway knows nothing of that.
    pub fn play_hyprland(&mut self, version: Version) -> &FakeHyprland {
        let folder = self.sway.folder.join("hypr").join(HYPRLAND);
        let hyprland = FakeHyprland::start(&folder, version, &["HEADLESS-1"]);
        self.hyprland.insert(hyprland)
    }

    pub fn bus_address(&self) -> String {
        format!("unix:path={}", self.sway.folder.join("bus").display())
    }

    pub fn data(&self) -> PathBuf {
        self.home.join("data/farhand")
    }

    pub fn log(&self) -> String {
        fs::read_to_string(self.home.join("farhand.log")).unwrap_or_default()
    }

    /// A program on this PC.
    pub fn program(&self, name: impl AsRef<Path>) -> Command {
        let mut command = self.sway.program(&name.as_ref().to_string_lossy());
        command
            .env("HOME", &self.home)
            .env("XDG_DATA_HOME", self.home.join("data"))
            .env("XDG_CONFIG_HOME", self.home.join("config"))
            .env("DBUS_SESSION_BUS_ADDRESS", self.bus_address())
            // What of the whole PC a test needs, it plays on the same one.
            .env("DBUS_SYSTEM_BUS_ADDRESS", self.bus_address())
            .env_remove("DISPLAY")
            // Without sound of its own, a PC must not find the one outside.
            .env("PIPEWIRE_RUNTIME_DIR", self.sway.folder.join("no-sound"));
        let own = self.home.join("bin");
        if own.is_dir() {
            let rest = std::env::var("PATH").unwrap();
            command.env("PATH", format!("{}:{rest}", own.display()));
        }
        if self.hyprland.is_some() {
            command.env("HYPRLAND_INSTANCE_SIGNATURE", HYPRLAND);
        }
        if let Some(speakers) = &self.speakers {
            command.env("PIPEWIRE_RUNTIME_DIR", &speakers.folder);
        }
        command
    }

    pub fn start(&mut self, args: &[&str]) {
        let log = File::options()
            .create(true)
            .append(true)
            .open(self.home.join("farhand.log"))
            .unwrap();
        let farhand = self
            .program(env!("CARGO_BIN_EXE_farhand"))
            .args(args)
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        self.farhand = Some(farhand);
        eventually("farhand answers", || self.ask(&["status"]).ok());
    }

    /// Puts a script in the place of a program that must not really run.
    pub fn play_program(&self, name: &str, script: &str) {
        let file = self.home.join("bin").join(name);
        fs::create_dir_all(self.home.join("bin")).unwrap();
        fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    pub fn forget_program(&self, name: &str) {
        fs::remove_file(self.home.join("bin").join(name)).unwrap();
    }

    /// Runs `farhand` a second time, as a person does in a terminal.
    pub fn ask(&self, args: &[&str]) -> Result<String, String> {
        let output = self
            .program(env!("CARGO_BIN_EXE_farhand"))
            .args(args)
            .output()
            .unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        if output.status.success() {
            Ok(text(&output.stdout))
        } else {
            Err(text(&output.stderr))
        }
    }

    pub fn pid(&self) -> u32 {
        self.farhand.as_ref().unwrap().id()
    }

    pub fn signal(&self, name: &str) {
        let done = Command::new("kill")
            .args([format!("-{name}"), self.pid().to_string()])
            .status();
        assert!(done.unwrap().success());
    }

    /// Ends farhand at once, as a crash or a power cut would.
    pub fn kill(&mut self) {
        if let Some(mut farhand) = self.farhand.take() {
            _ = farhand.kill();
            _ = farhand.wait();
        }
    }

    /// Where the window whose `app_id` this is lies, in pixels of its only
    /// screen.
    pub fn window(&self, app_id: &str) -> Option<Rect> {
        let output = self
            .program("swaymsg")
            .args(["-r", "-t", "get_tree"])
            .output()
            .unwrap();
        let tree: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let screen = &self.desktop.screens().unwrap()[0];
        let units = tree["rect"]["width"].as_f64().unwrap();
        let scale = f64::from(screen.width) / units;
        find(&tree, app_id).map(|window| window.scaled(scale))
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.kill();
        _ = self.bus.kill();
        _ = self.bus.wait();
        if std::thread::panicking() {
            eprintln!("--- {}'s farhand said:\n{}", self.name, self.log());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub focused: bool,
}

impl Rect {
    fn scaled(self, scale: f64) -> Self {
        // Half a pixel at the far edge isn't there.
        let pixels = |side: i64| (side as f64 * scale).floor() as i64;
        Self {
            x: pixels(self.x),
            y: pixels(self.y),
            width: pixels(self.width),
            height: pixels(self.height),
            focused: self.focused,
        }
    }
}

fn find(node: &serde_json::Value, app_id: &str) -> Option<Rect> {
    if node["app_id"] == app_id {
        let rect = &node["rect"];
        let side = |name: &str| rect[name].as_i64().unwrap_or(0);
        return Some(Rect {
            x: side("x"),
            y: side("y"),
            width: side("width"),
            height: side("height"),
            focused: node["focused"] == true,
        });
    }
    let nodes = ["nodes", "floating_nodes"].into_iter();
    nodes
        .filter_map(|list| node[list].as_array())
        .flatten()
        .find_map(|node| find(node, app_id))
}

pub struct Nothing;
impl HostBackend for Nothing {}

struct Told(mpsc::Sender<Event>);
impl Events for Told {
    fn event(&self, event: Event) {
        _ = self.0.send(event);
    }
}

fn free_port() -> u16 {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    socket.local_addr().unwrap().port()
}

/// The core alone, on a PC where farhand doesn't run or as another device.
pub struct Core {
    pub node: Node,
    told: mpsc::Receiver<Event>,
}

impl Core {
    pub fn start(
        name: &str,
        platform: Platform,
        home: &Path,
        backend: Arc<dyn HostBackend>,
        change: &dyn Fn(&mut Settings),
    ) -> Self {
        let (send, told) = mpsc::channel();
        let downloads = home.join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        let mut first = Settings {
            device_name: name.into(),
            port: free_port(),
            download_dir: downloads,
            // Other tests run beside this one.
            discoverable: false,
            ..Settings::default()
        };
        change(&mut first);
        let node = Node::start(NodeConfig {
            data_dir: home.join("data/farhand"),
            platform,
            app_version: "0.1.0".into(),
            first_settings: first,
            backend,
            events: Arc::new(Told(send)),
        })
        .unwrap();
        // Only this writes them down. Later on they are there already.
        let mut settings = node.settings();
        change(&mut settings);
        node.set_settings(settings).unwrap();
        Self { node, told }
    }

    pub fn of(pc: &Pc, change: &dyn Fn(&mut Settings)) -> Self {
        Self::start(
            pc.name,
            Platform::Linux,
            &pc.home,
            Arc::new(Nothing),
            change,
        )
    }

    fn wait_for_pairing(&self) {
        loop {
            let event = self.told.recv_timeout(Duration::from_secs(20)).unwrap();
            if let Event::PairingFailed(why) = &event {
                panic!("{why}");
            }
            if matches!(event, Event::Paired(_)) {
                return;
            }
        }
    }
}

/// Changes a PC's settings while farhand doesn't run there.
pub fn settings(pc: &Pc, change: &dyn Fn(&mut Settings)) {
    drop(Core::of(pc, change));
}

/// Two PCs that know each other, before farhand runs on them. One test pairs
/// through the windows.
pub fn pair(host: &Pc, viewer: &Pc, change: &dyn Fn(&mut Settings)) {
    pair_with(&Core::of(host, change), viewer, change);
}

/// The same with a device that already runs.
pub fn pair_with(host: &Core, viewer: &Pc, change: &dyn Fn(&mut Settings)) {
    join(host, &Core::of(viewer, change));
}

/// The same with two of them.
pub fn join(host: &Core, viewer: &Core) {
    let offer = host.node.open_pairing().unwrap();
    viewer.node.pair_with_link(&offer.link).unwrap();
    host.wait_for_pairing();
    viewer.wait_for_pairing();
}
