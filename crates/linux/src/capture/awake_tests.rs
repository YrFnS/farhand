use farhand_platform::CaptureOptions;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

use super::*;
use crate::testing::{Sway, need};

fn options(sway: &Sway) -> CaptureOptions {
    CaptureOptions {
        screen: sway.desktop().screens().unwrap()[0].id,
        max_fps: 60,
        pointer: false,
    }
}

#[test]
fn a_dark_screen_comes_on() {
    need!("sway", "swaymsg");
    let sway = Sway::start("output HEADLESS-1 mode 640x360");
    let options = options(&sway);
    sway.tell("output HEADLESS-1 power off");
    let lit = || {
        let mut ask = sway.program("swaymsg");
        let answer = ask.args(["-t", "get_outputs"]).output().unwrap().stdout;
        String::from_utf8(answer)
            .unwrap()
            .contains("\"power\": true")
    };
    assert!(!lit());
    // Without a graphics card, Sway 1.9 gives nobody a picture of a screen
    // that was off, so only the light is looked at.
    let _capture = sway.desktop().open_capture(&options, true).unwrap();
    assert!(lit());
}

/// What the programs that turn screens off, lock and suspend go by.
#[derive(Default)]
struct Idle(bool);

ignore_events!(Idle: WlSeat, ExtIdleNotifierV1);

impl Dispatch<ExtIdleNotificationV1, ()> for Idle {
    fn event(
        idle: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        idle.0 = matches!(event, ext_idle_notification_v1::Event::Idled);
    }
}

#[test]
fn nobody_is_idle_while_the_screen_is_looked_at() {
    need!("sway", "swaymsg");
    let sway = Sway::start("");
    let mut link = Link::open(&sway.place, Idle::default()).unwrap();
    let notifier: ExtIdleNotifierV1 = link.bind(1).unwrap();
    let seat: WlSeat = link.bind(1).unwrap();
    notifier.get_idle_notification(200, &seat, &link.handle(), ());
    let mut turns = |idle, millis| {
        let end = Instant::now() + Duration::from_millis(millis);
        link.wait(end, |now| now.0 == idle).unwrap()
    };
    assert!(turns(true, 5_000));
    let capture = sway.desktop().open_capture(&options(&sway), true).unwrap();
    assert!(turns(false, 5_000));
    assert!(!turns(true, 1_000));
    drop(capture);
    assert!(turns(true, 5_000));
}
