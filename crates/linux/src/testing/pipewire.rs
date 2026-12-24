use std::fs::{self, DirBuilder, File};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use super::eventually;
use crate::desktop::LinuxDesktop;
use crate::place::Place;

/// PipeWire and its session manager with two outputs, `one` and `two`, that
/// nobody hears.
pub struct Speakers {
    pipewire: Child,
    manager: Child,
    pub folder: PathBuf,
}

/// A session manager without the parts that need real hardware or a login.
const NO_HARDWARE: &str = "alsa_monitor.enabled = false\n\
    v4l2_monitor.enabled = false\nlibcamera_monitor.enabled = false\n";

impl Speakers {
    pub fn start() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("fh-pw-{}-{count}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&folder).unwrap();
        for (part, text) in [
            ("main.lua.d", NO_HARDWARE),
            ("bluetooth.lua.d", "bluez_monitor.enabled = false\n"),
        ] {
            let part = folder.join("wireplumber").join(part);
            fs::create_dir_all(&part).unwrap();
            fs::write(part.join("51-test.lua"), text).unwrap();
        }
        let start = |program: &str| {
            let log = File::create(folder.join(format!("{program}.log"))).unwrap();
            // Both want a message bus, so each gets one of its own.
            in_folder("dbus-run-session", &folder)
                .args(["--", program])
                .stdin(Stdio::null())
                .stdout(log.try_clone().unwrap())
                .stderr(log)
                .spawn()
                .unwrap()
        };
        let pipewire = start("pipewire");
        eventually("pipewire starts", || {
            folder.join("pipewire-0").exists().then_some(())
        });
        let speakers = Self {
            pipewire,
            manager: start("wireplumber"),
            folder,
        };
        for name in ["one", "two"] {
            let node = format!(
                "{{ factory.name=support.null-audio-sink node.name={name} \
                 media.class=Audio/Sink object.linger=true audio.position=[FL FR] }}"
            );
            speakers.run("pw-cli", &["create-node", "adapter", &node]);
        }
        speakers.choose("one");
        speakers
    }

    pub fn place(&self) -> Place {
        Place {
            wayland: PathBuf::new(),
            hyprland: None,
            pipewire: Some(self.folder.join("pipewire-0")),
        }
    }

    pub fn desktop(&self) -> LinuxDesktop {
        LinuxDesktop::at(self.place(), super::LARGEST_COPY)
    }

    fn run(&self, program: &str, args: &[&str]) -> String {
        let output = in_folder(program, &self.folder)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{program}: {output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// Makes an output the default one, as the volume menu does.
    pub fn choose(&self, name: &str) {
        let value = format!("{{ \"name\": \"{name}\" }}");
        let key = "default.configured.audio.sink";
        eventually("the default output changes", || {
            self.run("pw-metadata", &["0", key, &value, "Spa:String:JSON"]);
            let now = self.run("pw-metadata", &["0", "default.audio.sink"]);
            now.contains(&format!("\"{name}\"")).then_some(())
        });
    }

    /// Plays 440 Hz on the left and 880 Hz on the right for `seconds`.
    pub fn play(&self, seconds: u32, output: Option<&str>) -> Child {
        let file = self.folder.join(format!("tone-{seconds}.wav"));
        fs::write(&file, tone(seconds)).unwrap();
        let mut player = in_folder("pw-play", &self.folder);
        if let Some(output) = output {
            player.args(["--target", output]);
        }
        player.arg(&file).spawn().unwrap()
    }

    pub fn stop(&mut self) {
        for process in [&mut self.manager, &mut self.pipewire] {
            // The bus's child ends on this signal, and the bus after it.
            let id = rustix::process::Pid::from_child(process);
            let children = format!("/proc/{}/task/{}/children", process.id(), process.id());
            let children = fs::read_to_string(children).unwrap_or_default();
            for child in children.split_whitespace() {
                let child = child.parse().ok().and_then(rustix::process::Pid::from_raw);
                _ = child.map(|c| rustix::process::kill_process(c, rustix::process::Signal::TERM));
            }
            _ = rustix::process::kill_process(id, rustix::process::Signal::TERM);
            _ = process.wait();
        }
        eventually("pipewire ends", || {
            UnixStream::connect(self.folder.join("pipewire-0"))
                .is_err()
                .then_some(())
        });
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        self.stop();
        _ = fs::remove_dir_all(&self.folder);
    }
}

fn in_folder(program: &str, folder: &PathBuf) -> Command {
    let mut command = Command::new(program);
    command
        .env("XDG_RUNTIME_DIR", folder)
        .env("XDG_CONFIG_HOME", folder)
        .env("XDG_STATE_HOME", folder)
        .env("HOME", folder)
        .env_remove("DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS");
    command
}

/// A wave file at a rate farhand doesn't use, so that it has to be changed.
fn tone(seconds: u32) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let size = RATE * seconds * 4;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 2, 0]);
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 4).to_le_bytes());
    file.extend([4, 0, 16, 0]);
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    for at in 0..RATE * seconds {
        for pitch in [440.0, 880.0] {
            let turn = f64::from(at) / f64::from(RATE) * pitch * std::f64::consts::TAU;
            file.extend(((turn.sin() * 16_000.0) as i16).to_le_bytes());
        }
    }
    file
}
