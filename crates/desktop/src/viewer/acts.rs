//! What a press on the overlay does. Each runs a moment later, when the
//! event that caused it is over.

use farhand_proto::{InputEvent, PowerAct, SystemKey};
use winit::window::WindowId;

use super::screen::Screen;
use crate::input::router::Local;
use crate::{ViewerUi, app, files};

pub fn connect(ui: &ViewerUi, id: WindowId) {
    let act = move |act: Box<dyn FnOnce(&mut Screen) + Send>| {
        app::post(move |app| app.viewers.with(id, act));
    };
    ui.on_pick_screen(move |screen| {
        act(Box::new(move |viewer| viewer.pick_screen(screen as u32)));
    });
    ui.on_quality(move || {
        act(Box::new(|viewer| {
            let ui = &viewer.overlay.ui;
            let (size, fps, mbps) = (ui.get_size_choice(), ui.get_fps(), ui.get_mbps());
            viewer.set_quality(usize::try_from(size).unwrap_or(0), fps, mbps);
        }));
    });
    ui.on_toggle(move |what| {
        act(Box::new(move |viewer| match what.as_str() {
            "sound" => viewer.set_sound(),
            "grab" => viewer.local(Local::Grab),
            "pointer" => viewer.local(Local::GameMouse),
            "stats" => viewer.local(Local::Stats),
            "dark" => viewer.set_dark(),
            "full" => viewer.local(Local::FullScreen),
            other => debug_assert!(false, "no such switch: {other}"),
        }));
    });
    ui.on_system(move |key| {
        let Some(key) = system_key(&key) else {
            return;
        };
        act(Box::new(move |viewer| viewer.send(InputEvent::System(key))));
    });
    ui.on_files(move |what| {
        let send = move |paths| app::post(move |app| app.viewer_sends(id, paths));
        match what.as_str() {
            "send" => files::pick_files(send),
            "folder" => files::pick_folders(send),
            _ => app::post(move |app| app.viewer_gets(id)),
        }
    });
    ui.on_power(move |what| {
        let power = if what == "sleep" {
            PowerAct::Sleep
        } else {
            PowerAct::Restart
        };
        act(Box::new(move |viewer| {
            viewer.with_peer(|peer| peer.power(power))
        }));
    });
    ui.on_retry(move || app::post(move |app| app.viewer_connects(id)));
    ui.on_leave(move || app::post(move |app| app.viewers.close(id)));
}

fn system_key(name: &str) -> Option<SystemKey> {
    match name {
        "back" => Some(SystemKey::Back),
        "home" => Some(SystemKey::Home),
        "recents" => Some(SystemKey::Recents),
        "power" => Some(SystemKey::Power),
        "lock" => Some(SystemKey::Lock),
        "attention" => Some(SystemKey::SecureAttention),
        _ => None,
    }
}
