//! The settings page, to and from the core's settings and this app's own.

use std::path::PathBuf;

use farhand_core::{RelayMode, Settings};
use farhand_proto::{Codec, Rights};

use crate::Options;
use crate::prefs::{Language, Prefs, Size, Theme};

const THEMES: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];
const LANGUAGES: [Language; 3] = [Language::System, Language::English, Language::Arabic];

fn place<T: PartialEq>(all: &[T], one: &T) -> i32 {
    all.iter().position(|each| each == one).unwrap_or(0) as i32
}

fn at<T: Copy>(all: &[T], place: i32) -> T {
    let place = usize::try_from(place).unwrap_or(0);
    all[place.min(all.len() - 1)]
}

pub fn theme(prefs: &Prefs) -> i32 {
    place(&THEMES, &prefs.theme)
}

/// The settings hold steps finer than the page shows. What the page didn't
/// change keeps them.
fn whole(shown: i32, old: u32, unit: u32) -> u32 {
    if shown == shows(old, unit) {
        old
    } else {
        u32::try_from(shown).unwrap_or(0).saturating_mul(unit)
    }
}

fn shows(value: u32, unit: u32) -> i32 {
    i32::try_from(value.div_ceil(unit)).unwrap_or(i32::MAX)
}

const MBIT: u32 = 1000;
const MB: u32 = 1024 * 1024;

pub fn to_page(settings: &Settings, prefs: &Prefs, start_at_login: bool) -> Options {
    let rights = settings.new_device_rights;
    let (relay, relays) = match &settings.relay {
        RelayMode::Off => (0, String::new()),
        RelayMode::Public => (1, String::new()),
        RelayMode::Own(list) => (2, list.join(" ")),
    };
    #[cfg(windows)]
    let stop_key = prefs.stop_key.as_str();
    #[cfg(target_os = "linux")]
    let stop_key = crate::sys::hyprland::Line::Stop.here().1;
    let hevc = settings.codecs.first() == Some(&Codec::Hevc);
    Options {
        device_name: settings.device_name.as_str().into(),
        theme: theme(prefs),
        language: place(&LANGUAGES, &prefs.language),
        start_at_login,
        keep_running: prefs.keep_running,
        as_administrator: prefs.as_administrator,
        lid_closed: prefs.lid_closed,
        notify: prefs.notify,
        stop_key: stop_key.into(),
        port: settings.port.into(),
        discoverable: settings.discoverable,
        relay,
        own_relays: relays.into(),
        view: rights.view,
        control: rights.control,
        clipboard: rights.clipboard,
        files: rights.files,
        unattended: rights.unattended,
        browse: rights.browse,
        pairing_seconds: shows(settings.pairing_seconds, 1),
        approval_seconds: shows(settings.approval_seconds, 1),
        max_fps: settings.max_fps.into(),
        max_mbps: shows(settings.max_kbps, MBIT),
        min_mbps: shows(settings.min_kbps, MBIT),
        codec: i32::from(!hevc),
        in_flight: settings.frames_in_flight.into(),
        sync_clipboard: settings.sync_clipboard,
        clipboard_mb: shows(settings.clipboard_max_bytes, MB),
        download_dir: settings.download_dir.display().to_string().into(),
        viewer_sound: prefs.viewer_sound,
        viewer_stats: prefs.viewer_stats,
        viewer_grab: prefs.viewer_grab,
        viewer_pointer: prefs.viewer_pointer,
        viewer_size: place(&Size::ALL, &prefs.viewer_size),
    }
}

/// `old` gives what the page doesn't show.
pub fn from_page(page: &Options, old: &Settings, old_prefs: &Prefs) -> (Settings, Prefs) {
    let relay = match page.relay {
        1 => RelayMode::Public,
        // Chosen, and not one typed yet.
        2 if page.own_relays.trim().is_empty() => old.relay.clone(),
        2 => {
            let list = page.own_relays.split_whitespace().map(str::to_owned);
            RelayMode::Own(list.collect())
        }
        _ => RelayMode::Off,
    };
    let codecs = if page.codec == 0 {
        vec![Codec::Hevc, Codec::H264]
    } else {
        vec![Codec::H264, Codec::Hevc]
    };
    let settings = Settings {
        device_name: page.device_name.trim().to_owned(),
        port: u16::try_from(page.port).unwrap_or(old.port),
        discoverable: page.discoverable,
        relay,
        new_device_rights: Rights {
            view: page.view,
            control: page.control,
            clipboard: page.clipboard,
            files: page.files,
            unattended: page.unattended,
            browse: page.browse,
        },
        pairing_seconds: whole(page.pairing_seconds, old.pairing_seconds, 1),
        approval_seconds: whole(page.approval_seconds, old.approval_seconds, 1),
        max_fps: u16::try_from(page.max_fps).unwrap_or(old.max_fps),
        max_kbps: whole(page.max_mbps, old.max_kbps, MBIT),
        min_kbps: whole(page.min_mbps, old.min_kbps, MBIT),
        codecs,
        frames_in_flight: u8::try_from(page.in_flight).unwrap_or(old.frames_in_flight),
        sync_clipboard: page.sync_clipboard,
        clipboard_max_bytes: whole(page.clipboard_mb, old.clipboard_max_bytes, MB),
        download_dir: PathBuf::from(page.download_dir.as_str()),
    };
    let prefs = Prefs {
        theme: at(&THEMES, page.theme),
        language: at(&LANGUAGES, page.language),
        keep_running: page.keep_running,
        as_administrator: page.as_administrator,
        lid_closed: page.lid_closed,
        notify: page.notify,
        stop_key: if cfg!(windows) {
            page.stop_key.trim().to_owned()
        } else {
            old_prefs.stop_key.clone()
        },
        viewer_sound: page.viewer_sound,
        viewer_stats: page.viewer_stats,
        viewer_grab: page.viewer_grab,
        viewer_pointer: page.viewer_pointer,
        viewer_size: at(&Size::ALL, page.viewer_size),
        viewer_fps: old_prefs.viewer_fps,
        viewer_kbps: old_prefs.viewer_kbps,
    };
    (settings, prefs)
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod tests;
