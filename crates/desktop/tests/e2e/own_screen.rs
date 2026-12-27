//! A phone that asks this PC for a screen in its own shape, and every way in
//! which that can end. Hyprland is played, as it needs a graphics card. The
//! farhand here, its helper and the network are real.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use farhand_core::{Stats, ViewerEvents};
use farhand_linux::testing::{Version, eventually};
use farhand_proto::{
    AudioParams, DeviceInfo, EndReason, PacketHeader, Platform, PointerLook, PointerPicture,
    Rights, Screen, ScreenId, ScreenShape, VideoParams,
};

use crate::alone;
use crate::pc::{Core, Nothing, Pc, join};

/// Where the phone that is a process of its own keeps its things.
const HOME: &str = "FARHAND_E2E_PHONE";

const SHAPE: ScreenShape = ScreenShape {
    width: 1080,
    height: 2400,
    scale: 200,
    fps: 60,
};

/// Hears only that the PC can make a screen.
struct Ears(mpsc::Sender<()>);

impl ViewerEvents for Ears {
    fn own_screen(&self, _: Option<ScreenId>) {
        _ = self.0.send(());
    }
    fn dark_screen(&self, _: bool) {}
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
    fn refused(&self, reason: &str) {
        eprintln!("the phone was refused: {reason}");
    }
    fn ended(&self, _: EndReason) {}
}

fn phone(home: &Path) -> Core {
    Core::start("phone", Platform::Android, home, Arc::new(Nothing), &|_| {})
}

/// Not a check. The checks below run it as a second process, which they can
/// end without a goodbye.
#[test]
#[ignore = "it is the phone of the others"]
fn the_phone() {
    let Some(home) = std::env::var_os(HOME) else {
        return;
    };
    let phone = phone(Path::new(&home));
    let (told, hears) = mpsc::channel();
    let pc = phone.node.devices()[0].id;
    let viewer = phone.node.connect(pc, Arc::new(Ears(told))).unwrap();
    hears.recv().unwrap();
    viewer.set_own_screen(Some(SHAPE));
    // Until it is killed.
    loop {
        std::thread::park();
    }
}

struct Phone(Child);

impl Phone {
    fn connect(pc: &Pc) -> Self {
        let phone = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "own_screen::the_phone",
                "--ignored",
                "--nocapture",
            ])
            .env(HOME, pc.sway.folder.join("phone"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn();
        let phone = Self(phone.unwrap());
        eventually("all is on the phone", || {
            let now = picture(pc);
            now.contains("farhand* shows 2").then_some(())
        });
        phone
    }

    fn kill(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.kill();
    }
}

fn picture(pc: &Pc) -> String {
    pc.hyprland.as_ref().unwrap().picture()
}

const AT_WORK: &str = "HEADLESS-1* shows 2\n1 on HEADLESS-1: 0xa\n2 on HEADLESS-1: 0xb";
const ON_THE_PHONE: &str = "HEADLESS-1 shows name:farhand-HEADLESS-1\nfarhand* shows 2\n\
     1 on farhand: 0xa\n2 on farhand: 0xb\nname:farhand-HEADLESS-1 on HEADLESS-1:";

fn desk(version: Version) -> Pc {
    let mut host = Pc::new("desk", "output HEADLESS-1 mode 1280x720");
    let phone = phone(&host.sway.folder.join("phone"));
    join(&Core::of(&host, &|_| {}), &phone);
    drop(phone);
    let hyprland = host.play_hyprland(version);
    hyprland.open("1", "0xa");
    hyprland.open("2", "0xb");
    host.start(&["--background"]);
    assert_eq!(picture(&host), AT_WORK);
    host
}

/// Waits until every window is back, and says how long that took.
fn back(host: &Pc, what: &str) {
    let start = Instant::now();
    eventually(what, || (picture(host) == AT_WORK).then_some(()));
    println!("{what}: back after {} ms", start.elapsed().as_millis());
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn the_windows_come_back_however_it_ends() {
    let _alone = alone();
    for version in [Version::Words, Version::Lua] {
        let mut host = desk(version);
        let mut phone = Phone::connect(&host);
        assert_eq!(picture(&host), ON_THE_PHONE);
        let hyprland = host.hyprland.as_ref().unwrap();
        let size = hyprland.size_of("farhand");
        assert_eq!(size, Some(((1080, 2400), "2".into())));

        // The phone's battery is empty, or its network is gone.
        phone.kill();
        back(&host, "a lost connection");

        let _phone = Phone::connect(&host);
        host.ask(&["stop"]).unwrap();
        back(&host, "the stop command");

        // Farhand crashes.
        let _phone = Phone::connect(&host);
        host.kill();
        back(&host, "a crash");

        host.start(&["--background"]);
        let _phone = Phone::connect(&host);
        host.signal("TERM");
        back(&host, "a logout");
        host.kill();
    }
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn a_helper_that_was_killed_too_is_made_up_for_at_the_next_start() {
    let _alone = alone();
    let mut host = desk(Version::Lua);
    let phone = Phone::connect(&host);
    let helper = helper_of(host.pid());
    let done = Command::new("kill").args(["-KILL", &helper]).status();
    assert!(done.unwrap().success());
    host.kill();
    drop(phone);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(picture(&host), ON_THE_PHONE, "nobody is left to do it");
    host.start(&["--background"]);
    back(&host, "the next start");
}

/// The one process that farhand has started, from whichever of its threads.
fn helper_of(farhand: u32) -> String {
    let tasks = std::fs::read_dir(format!("/proc/{farhand}/task")).unwrap();
    tasks
        .flatten()
        .filter_map(|task| std::fs::read_to_string(task.path().join("children")).ok())
        .find(|child| !child.trim().is_empty())
        .expect("farhand has a helper")
        .trim()
        .to_owned()
}
