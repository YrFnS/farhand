//! What the main window's buttons do. Each runs a moment later, when the
//! event that caused it is over.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use farhand_core::{Files, TransferId, TransferState};
use farhand_proto::DeviceId;
use slint::ComponentHandle;
use winit::window::WindowId;

use super::{App, post, quit};
use crate::sys::autostart;
use crate::viewer::Wants;
use crate::{Act, Data, files, options, shell, words};

impl App {
    pub(super) fn dropped(&mut self, path: PathBuf) {
        self.dropped.push(path);
        let n = self.dropped.len();
        if let Some(main) = &self.main {
            let text = if n == 1 {
                "Send this file to which device?".into()
            } else {
                format!("Send these {n} files to which device?")
            };
            main.global::<Data>().set_dropped(text.into());
        }
    }

    fn drop_over(&mut self) -> Vec<PathBuf> {
        if let Some(main) = &self.main {
            main.global::<Data>().set_dropped("".into());
        }
        std::mem::take(&mut self.dropped)
    }

    fn send_files(&mut self, device: DeviceId, paths: Vec<PathBuf>) {
        files::find(paths, move |found| {
            post(move |app| {
                let sent = found.and_then(|files| app.send(device, files));
                if app.check(sent).is_some()
                    && let Some(main) = &app.main
                {
                    main.set_page(1);
                }
            });
        });
    }

    /// A device that controls this PC wants files from it. Whoever sits there
    /// picks them in this PC's own window, and one such window is enough.
    pub(super) fn files_wanted(&mut self, device: DeviceId) {
        if self.picking.swap(true, Ordering::Relaxed) {
            return;
        }
        let picking = Picking(Arc::clone(&self.picking));
        files::pick_files_for(&self.name_of(device), move |paths| {
            drop(picking);
            post(move |app| app.send_files(device, paths));
        });
    }

    /// Asks the device in that window for files.
    pub fn viewer_gets(&mut self, id: WindowId) {
        let Ok(net) = self.net().cloned() else { return };
        self.viewers.with(id, |screen| {
            let device = screen.device;
            let devices = net.devices();
            let may = devices
                .iter()
                .any(|one| one.id == device && one.rights.files);
            if may {
                screen.get_files();
            } else {
                screen.toast("Let that device send files here first, under its rights.");
            }
        });
    }

    fn send_again(&mut self, id: TransferId) {
        let again = self
            .net()
            .and_then(|net| net.send_again(id).map_err(|error| error.to_string()));
        if self.check(again).is_some() {
            self.transfers.retain(|transfer| transfer.id != id);
            self.show_transfers();
        }
    }

    /// Keeps what was picked in a viewer for the next one.
    pub fn remember(&mut self, wants: &Wants) {
        let mut prefs = self.prefs.clone();
        prefs.viewer_sound = wants.sound;
        prefs.viewer_stats = wants.stats;
        prefs.viewer_size = wants.quality.size;
        if prefs != self.prefs {
            let saved = self.store.save(&prefs);
            self.check(saved.map_err(|error| format!("The settings can't be saved: {error}")));
            self.prefs = prefs;
        }
        if let Ok(net) = self.net().cloned() {
            let mut settings = net.settings();
            settings.max_fps = wants.quality.fps;
            settings.max_kbps = wants.quality.kbps;
            // Less than the least that is set there. It counts for this
            // session all the same.
            if settings.max_kbps >= settings.min_kbps && settings != net.settings() {
                self.check(net.set_settings(settings));
            }
        }
        self.show_settings();
    }

    pub fn viewer_sends(&mut self, id: WindowId, paths: Vec<PathBuf>) {
        let mut to = None;
        self.viewers.with(id, |screen| to = Some(screen.device));
        let Some(device) = to else { return };
        files::find(paths, move |found| {
            post(move |app| {
                let sent = found.and_then(|files| app.send(device, files));
                let said = sent.map_or_else(|why| why, |()| words::sending(&app.name_of(device)));
                app.viewers.with(id, |screen| screen.toast(&said));
            });
        });
    }

    pub(super) fn send(&self, device: DeviceId, files: Files) -> Result<(), String> {
        let sent = self.net()?.send(device, files);
        sent.map(|_| ()).map_err(|error| error.to_string())
    }

    fn wake(&mut self, device: DeviceId) {
        let woken = self
            .net()
            .and_then(|net| net.wake(device).map_err(|error| error.to_string()));
        if self.check(woken).is_some() {
            self.say(words::waking(&self.name_of(device)), false);
        }
    }

    /// The settings page changed.
    fn apply(&mut self) {
        let Some(main) = &self.main else {
            return;
        };
        let page = main.global::<Data>().get_options();
        let result = self.apply_page(&page);
        self.check(result);
        self.settings_changed();
        // What was refused jumps back to what is true.
        self.show_settings();
    }

    fn apply_page(&mut self, page: &crate::Options) -> Result<(), String> {
        let net = self.net()?.clone();
        let (settings, prefs) = options::from_page(page, &net.settings(), &self.prefs);
        if prefs != self.prefs {
            self.store
                .save(&prefs)
                .map_err(|error| format!("The settings can't be saved: {error}"))?;
            self.prefs = prefs;
        }
        if page.start_at_login != autostart::is_on() {
            if let Some(note) = autostart::set(page.start_at_login)? {
                self.say(note, false);
            }
            #[cfg(windows)]
            crate::sys::restart::after_a_fault(page.start_at_login);
        }
        if settings != net.settings() {
            let restart = net
                .set_settings(settings)
                .map_err(|error| error.to_string())?;
            if restart {
                self.say(
                    "Part of this starts to work when farhand is started again.".into(),
                    false,
                );
            }
        }
        Ok(())
    }

    fn open_pairing(&mut self) {
        let offer = self
            .net()
            .and_then(|net| net.open_pairing().map_err(|error| error.to_string()));
        if let Some(offer) = self.check(offer) {
            let until = Instant::now() + Duration::from_secs(offer.seconds.into());
            self.offer = Some((offer, until));
            self.start_ticking();
            self.show_offer(Instant::now());
        }
    }

    fn pair(&mut self, pair: impl FnOnce(&crate::net::Net) -> farhand_core::Result<()>) {
        self.pairing_busy(true);
        let result = self
            .net()
            .and_then(|net| pair(net).map_err(|error| error.to_string()));
        if self.check(result).is_none() {
            self.pairing_busy(false);
        }
    }

    fn set_right(&mut self, id: DeviceId, which: i32, on: bool) {
        let Ok(net) = self.net().cloned() else {
            return;
        };
        let Some(mut rights) = net
            .devices()
            .into_iter()
            .find_map(|device| (device.id == id).then_some(device.rights))
        else {
            return;
        };
        match which {
            0 => rights.view = on,
            1 => rights.control = on,
            2 => rights.clipboard = on,
            3 => rights.files = on,
            _ => rights.unattended = on,
        }
        self.check(net.set_rights(id, rights));
        self.show_devices();
    }
}

/// While a window to pick files for another device is open.
struct Picking(Arc<AtomicBool>);

impl Drop for Picking {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Runs `act` when the text is a device's id, which it is on every button.
fn for_device(id: &str, act: impl FnOnce(&mut App, DeviceId) + Send + 'static) {
    if let Ok(id) = id.parse() {
        post(move |app| act(app, id));
    }
}

pub(super) fn connect_devices(act: &Act<'_>) {
    act.on_connect(|id| for_device(&id, App::connect));
    act.on_wake(|id| for_device(&id, App::wake));
    act.on_send_files(|id| {
        for_device(&id, |_, id| {
            files::pick_files(move |paths| post(move |app| app.send_files(id, paths)));
        });
    });
    act.on_send_folder(|id| {
        for_device(&id, |_, id| {
            files::pick_folders(move |paths| post(move |app| app.send_files(id, paths)));
        });
    });
    act.on_set_right(|id, which, on| {
        for_device(&id, move |app, id| app.set_right(id, which, on));
    });
    act.on_rename(|id, name| {
        for_device(&id, move |app, id| {
            let renamed = app.net().and_then(|net| {
                net.rename(id, name.trim())
                    .map_err(|error| error.to_string())
            });
            app.check(renamed);
            app.show_devices();
        });
    });
    act.on_forget(|id| {
        for_device(&id, |app, id| {
            let gone = app
                .net()
                .and_then(|net| net.unpair(id).map_err(|error| error.to_string()));
            app.check(gone);
            app.show_devices();
        });
    });
    act.on_pair_code(|id, code| {
        for_device(&id, move |app, id| {
            app.pair(|net| net.pair_with_code(id, &words::plain_code(&code)));
        });
    });
    act.on_send_dropped(|id| {
        for_device(&id, |app, id| {
            let paths = app.drop_over();
            app.send_files(id, paths);
        });
    });
}

pub(super) fn connect_rest(act: &Act<'_>) {
    act.on_open_pairing(|| post(App::open_pairing));
    act.on_close_pairing(|| {
        post(|app| {
            if app.offer.take().is_some()
                && let Ok(net) = &app.net
            {
                net.close_pairing();
            }
            app.show_offer(Instant::now());
        });
    });
    act.on_copy_link(|| {
        post(|app| {
            if let Some((offer, _)) = &app.offer {
                shell::copy(&offer.link);
                app.say(
                    "The link is copied. It works until the code runs out.".into(),
                    false,
                );
            }
        });
    });
    act.on_copy(|text| {
        post(move |app| {
            shell::copy(&text);
            app.say("The line is copied.".into(), false);
        });
    });
    act.on_pair_link(|link| {
        post(move |app| app.pair(|net| net.pair_with_link(link.trim())));
    });
    act.on_cancel_transfer(|id| {
        post(move |app| {
            if let Ok(net) = &app.net {
                net.cancel_transfer(TransferId(id as u64));
            }
        });
    });
    act.on_send_again(|id| {
        post(move |app| app.send_again(TransferId(id as u64)));
    });
    act.on_clear_transfers(|| {
        post(|app| {
            app.transfers
                .retain(|transfer| transfer.state == TransferState::Running);
            app.show_transfers();
        });
    });
    act.on_show_folder(|path| {
        post(move |app| {
            let shown = files::show(Path::new(path.as_str()))
                .map_err(|error| format!("The folder can't be opened: {error}"));
            app.check(shown);
        });
    });
    act.on_open_file(|path| {
        post(move |app| {
            let path = Path::new(path.as_str());
            let opened = if files::may_open(path) {
                files::open(path)
            } else {
                files::show(path)
            };
            app.check(opened.map_err(|error| format!("The file can't be opened: {error}")));
        });
    });
    act.on_end_session(|id| {
        post(move |app| {
            let id = farhand_core::SessionId(id as u64);
            app.viewers.close_session(id);
            if let Ok(net) = &app.net {
                net.end(id);
            }
        });
    });
    act.on_apply(|| post(App::apply));
    act.on_pick_folder(|| {
        post(|app| {
            let start = app.net().map(|net| net.settings().download_dir);
            files::pick_folder(start.unwrap_or_default(), |folder| {
                post(move |app| {
                    if let Some(main) = &app.main {
                        let data = main.global::<Data>();
                        let mut page = data.get_options();
                        page.download_dir = folder.display().to_string().into();
                        data.set_options(page);
                    }
                    app.apply();
                });
            });
        });
    });
    act.on_drop_over(|| {
        post(|app| {
            app.drop_over();
        });
    });
    act.on_quit(quit);
}
