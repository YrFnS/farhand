//! A phone that makes this PC's screen dark, and every way in which that can
//! end. Hyprland's answers are played, and so is the lock screen; the black
//! on the screen has tests of its own in `farhand-linux`. The farhand here,
//! the program that holds the screens and the network are real.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use farhand_core::{Stats, Viewer, ViewerEvents};
use farhand_linux::testing::{LOCK_SCREEN, Version, eventually};
use farhand_proto::{
    AudioParams, DeviceInfo, EndReason, PacketHeader, Platform, PointerLook, PointerPicture,
    Rights, Screen, ScreenId, VideoParams,
};

use crate::alone;
use crate::pc::{Core, Nothing, Pc, join};

#[derive(Debug, PartialEq)]
enum Heard {
    Dark(bool),
    Refused(String),
    Ended,
}

struct Ears(mpsc::Sender<Heard>);

impl ViewerEvents for Ears {
    fn dark_screen(&self, on: bool) {
        _ = self.0.send(Heard::Dark(on));
    }
    fn refused(&self, reason: &str) {
        _ = self.0.send(Heard::Refused(reason.into()));
    }
    fn ended(&self, _: EndReason) {
        _ = self.0.send(Heard::Ended);
    }
    fn own_screen(&self, _: Option<ScreenId>) {}
    fn welcome(&self, _: &DeviceInfo, _: &Rights, _: &[Screen]) {}
    fn screens(&self, _: &[Screen]) {}
    fn rights(&self, _: &Rights) {}
    fn video(&self, _: &VideoParams) {}
    fn picture(&self, _: &PacketHeader, _: &[u8]) {}
    fn video_stopped(&self, _: &str) {}
    fn audio(&self, _: &AudioParams) {}
    fn audio_packet(&self, _: &[u8]) {}
    fn audio_stopped(&self, _: &str) {}
    fn stats(&self, _: &Stats) {}
    fn pointer(&self, _: PointerLook) {}
    fn pointer_picture(&self, _: &PointerPicture) {}
}

struct Phone {
    core: Core,
    viewer: Option<Viewer>,
    hears: mpsc::Receiver<Heard>,
}

impl Phone {
    fn paired(pc: &Pc) -> Core {
        let phone = start(&pc.sway.folder.join("phone"));
        join(&Core::of(pc, &|_| {}), &phone);
        phone
    }

    /// Connects and asks for it.
    fn darkens(core: Core) -> Self {
        let (told, hears) = mpsc::channel();
        let pc = core.node.devices()[0].id;
        let viewer = core.node.connect(pc, Arc::new(Ears(told))).unwrap();
        let phone = Self {
            core,
            viewer: Some(viewer),
            hears,
        };
        assert_eq!(phone.next(), Heard::Dark(false));
        phone.ask(true);
        assert_eq!(phone.next(), Heard::Dark(true));
        phone
    }

    fn ask(&self, on: bool) {
        self.viewer.as_ref().unwrap().set_dark_screen(on);
    }

    fn next(&self) -> Heard {
        self.hears.recv_timeout(Duration::from_secs(10)).unwrap()
    }
}

/// Where the phone that is a process of its own keeps its things.
const HOME: &str = "FARHAND_E2E_DARK_PHONE";

/// Not a check. One below runs it as a second process, which it can end
/// without a goodbye.
#[test]
#[ignore = "it is the phone of another"]
fn the_phone() {
    let Some(home) = std::env::var_os(HOME) else {
        return;
    };
    let _phone = Phone::darkens(start(Path::new(&home)));
    loop {
        std::thread::park();
    }
}

fn start(home: &Path) -> Core {
    Core::start("phone", Platform::Android, home, Arc::new(Nothing), &|_| {})
}

/// The lock screen of a PC, which `loginctl` or `hyprlock` puts up.
struct Lock(PathBuf);

impl Lock {
    fn of(pc: &Pc) -> Self {
        let socket = &pc.hyprland.as_ref().unwrap().socket;
        Self(socket.with_file_name(LOCK_SCREEN))
    }

    fn puts_up(&self) -> String {
        // It takes a moment, as a real one does.
        format!("sleep 0.3; touch '{}'", self.0.display())
    }

    fn is_up(&self) -> bool {
        self.0.exists()
    }

    /// Hyprland shows what was there before until the lock screen has drawn.
    fn has_drawn(&self) -> bool {
        let up = fs::metadata(&self.0).and_then(|about| about.modified());
        up.is_ok_and(|up| up.elapsed().unwrap() >= Duration::from_secs(1))
    }

    fn open(&self) {
        _ = fs::remove_file(&self.0);
    }
}

fn desk() -> (Pc, Lock) {
    let mut host = Pc::new("desk", "output HEADLESS-1 mode 1280x720");
    host.play_hyprland(Version::Lua);
    let lock = Lock::of(&host);
    host.play_program("loginctl", &lock.puts_up());
    // It is there, and nobody needs it.
    host.play_program("hyprlock", "exit 1");
    (host, lock)
}

/// The program that holds the screens, while it runs.
pub fn holder() -> Option<String> {
    let all = fs::read_dir("/proc").unwrap().flatten();
    all.map(|process| process.path()).find_map(|process| {
        let line = fs::read(process.join("cmdline")).ok()?;
        let holds = line
            .split(|byte| *byte == 0)
            .any(|word| word == b"hold-dark");
        // A dead one that nobody has asked about yet has no memory left.
        holds.then(|| name(&process))
    })
}

fn name(process: &Path) -> String {
    process.file_name().unwrap().to_string_lossy().into_owned()
}

/// The screens light up only when the PC is locked.
fn ends_locked(lock: &Lock, what: &str) {
    eventually(what, || {
        let locked = lock.has_drawn();
        let dark = holder().is_some();
        assert!(dark || locked, "{what}: lit and not locked");
        (!dark).then_some(())
    });
    lock.open();
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_dark_screen_ends_with_a_locked_pc_however_it_ends() {
    let _alone = alone();
    let (mut host, lock) = desk();
    let core = Phone::paired(&host);
    host.start(&["--background"]);

    // Switched off by the one who goes on: nothing is locked.
    let mut phone = Phone::darkens(core);
    assert!(holder().is_some());
    phone.ask(false);
    assert_eq!(phone.next(), Heard::Dark(false));
    assert!(holder().is_none() && !lock.is_up());

    phone.ask(true);
    assert_eq!(phone.next(), Heard::Dark(true));
    phone.viewer = None;
    ends_locked(&lock, "a goodbye");

    let phone = Phone::darkens(phone.core);
    // The stop key does the same.
    host.ask(&["stop"]).unwrap();
    ends_locked(&lock, "the stop command");

    // Someone ends the program that holds them, so they light up at once.
    let phone = Phone::darkens(phone.core);
    kill(&holder().unwrap());
    assert_eq!(phone.next(), Heard::Dark(false));
    let Heard::Refused(why) = phone.next() else {
        panic!("it wasn't told why");
    };
    assert!(why.contains("locked"), "{why}");
    assert!(lock.is_up());
    lock.open();
    drop(phone.viewer);

    let phone = Phone::darkens(phone.core);
    // Farhand crashes.
    host.kill();
    ends_locked(&lock, "a crash");
    drop(phone);
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_lock_that_nobody_listens_for_is_put_up_by_farhand() {
    let _alone = alone();
    let (mut host, lock) = desk();
    host.play_program("loginctl", "true");
    host.play_program("hyprlock", &lock.puts_up());
    let core = Phone::paired(&host);
    host.start(&["--background"]);
    let mut phone = Phone::darkens(core);
    phone.viewer = None;
    ends_locked(&lock, "a goodbye");

    // With one that doesn't come up it still never stays dark.
    host.play_program("hyprlock", "true");
    let mut phone = Phone::darkens(phone.core);
    phone.viewer = None;
    eventually("it lights up", || holder().is_none().then_some(()));

    // Without any it wouldn't be locked in the end, so it never gets dark.
    host.forget_program("hyprlock");
    let (told, hears) = mpsc::channel();
    let pc = phone.core.node.devices()[0].id;
    let viewer = phone.core.node.connect(pc, Arc::new(Ears(told))).unwrap();
    let next = || hears.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(next(), Heard::Dark(false));
    viewer.set_dark_screen(true);
    assert_eq!(next(), Heard::Dark(false));
    let Heard::Refused(why) = next() else {
        panic!("it wasn't told why");
    };
    assert!(why.contains("hyprlock"), "{why}");
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_lost_connection_locks_it_too() {
    let _alone = alone();
    let (mut host, lock) = desk();
    drop(Phone::paired(&host));
    host.start(&["--background"]);
    let mut phone = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "dark::the_phone", "--ignored"])
        .env(HOME, host.sway.folder.join("phone"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    eventually("it is dark", holder);
    std::thread::sleep(Duration::from_millis(500));
    _ = phone.kill();
    _ = phone.wait();
    ends_locked(&lock, "a lost connection");
}

fn kill(process: &str) {
    let done = Command::new("kill").args(["-KILL", process]).status();
    assert!(done.unwrap().success());
}
