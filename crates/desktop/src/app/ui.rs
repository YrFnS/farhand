//! The main window and the tray: what they show and what their buttons do.

use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use farhand_core::TransferState;
use farhand_proto::DeviceId;
use i_slint_backend_winit::{EventResult, WinitWindowAccessor};
use slint::{
    CloseRequestResponse, ComponentHandle, Image, Model, ModelRc, Rgb8Pixel, SharedPixelBuffer,
    VecModel,
};
use winit::event::WindowEvent;

use super::acts::{connect_devices, connect_rest};
use super::browse::connect_browse;
use super::{App, post, quit};
use crate::lang::tr;
use crate::prefs::Language;
use crate::sys::autostart;
use crate::{
    Act, Data, Device, Entry, MainWindow, Near, Offer, Session, Transfer, Tray, files, lang,
    options, words,
};

/// The rows behind the lists. They outlive the window, and change in place,
/// so that a button isn't replaced while it is pressed.
#[derive(Default)]
pub struct Rows {
    devices: Rc<VecModel<Device>>,
    nearby: Rc<VecModel<Near>>,
    sessions: Rc<VecModel<Session>>,
    transfers: Rc<VecModel<Transfer>>,
    pub(super) entries: Rc<VecModel<Entry>>,
}

pub(super) fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (n, row) in rows.into_iter().enumerate() {
        match model.row_data(n) {
            Some(old) if old == row => {}
            Some(_) => model.set_row_data(n, row),
            None => model.push(row),
        }
    }
}

/// One white dot for each light place, to be drawn larger without smoothing.
fn qr(text: &str) -> Image {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L) else {
        return Image::default();
    };
    let side = code.width() as u32;
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(side, side);
    for (pixel, colour) in pixels.make_mut_slice().iter_mut().zip(code.to_colors()) {
        let light = colour.select(0, 255);
        *pixel = Rgb8Pixel::new(light, light, light);
    }
    Image::from_rgb8(pixels)
}

impl App {
    pub(super) fn show_main(&mut self) {
        if self.main.is_none() {
            let made = MainWindow::new();
            self.main = self.check(made);
            lang::tell_windows();
            self.connect_main();
            self.show_all();
        }
        self.show_trouble();
        let shown = self.main.as_ref().map(|main| {
            main.window().set_minimized(false);
            main.show()?;
            main.window()
                .with_winit_window(winit::window::Window::focus_window);
            Ok::<(), slint::PlatformError>(())
        });
        if let Some(Err(error)) = shown {
            eprintln!("farhand: the window can't be shown: {error}");
        }
    }

    /// The window goes for good: a hidden one would still take memory.
    fn close_main(&mut self) {
        self.browse_over();
        if let Some(main) = self.main.take() {
            let _ = main.hide();
        }
        if let Ok(net) = &self.net
            && self.offer.is_some()
        {
            net.close_pairing();
        }
        if !self.prefs.keep_running {
            quit();
        }
    }

    pub(super) fn start_tray(&mut self) {
        // Without a tray everything else still works.
        let Ok(tray) = Tray::new() else {
            return;
        };
        lang::tell_windows();
        tray.on_open(|| post(App::show_main));
        tray.on_stop(App::stop_hosting);
        tray.on_quit(quit);
        if tray.show().is_ok() {
            self.tray = Some(tray);
        }
    }

    fn connect_main(&self) {
        let Some(main) = &self.main else {
            return;
        };
        let window = main.window();
        window.on_close_requested(|| {
            post(App::close_main);
            CloseRequestResponse::KeepWindowShown
        });
        window.on_winit_window_event(|_, event| {
            if let WindowEvent::DroppedFile(path) = event {
                let path = path.clone();
                post(move |app| app.dropped(path));
            }
            EventResult::Propagate
        });
        let data = main.global::<Data>();
        data.set_version(env!("CARGO_PKG_VERSION").into());
        data.set_windows(cfg!(windows));
        #[cfg(target_os = "linux")]
        data.set_hypr_file(crate::sys::hyprland::Line::Stop.here().0.into());
        data.set_devices(ModelRc::from(Rc::clone(&self.rows.devices)));
        data.set_nearby(ModelRc::from(Rc::clone(&self.rows.nearby)));
        data.set_sessions(ModelRc::from(Rc::clone(&self.rows.sessions)));
        data.set_transfers(ModelRc::from(Rc::clone(&self.rows.transfers)));
        data.set_entries(ModelRc::from(Rc::clone(&self.rows.entries)));
        if let Ok(net) = &self.net {
            data.set_this_id(words::id(net.id()).into());
        }
        connect_devices(&main.global::<Act>());
        connect_browse(&main.global::<Act>());
        connect_rest(&main.global::<Act>());
    }

    /// Says at the top of the window why something can't work at all.
    pub(super) fn show_trouble(&self) {
        let Some(main) = &self.main else { return };
        let net = self.net.as_ref().err().cloned();
        let pc = || Some(words::uncontrollable(&self.pc.trouble()?));
        let trouble = net.or_else(pc).unwrap_or_default();
        main.global::<Data>().set_broken(trouble.into());
    }

    fn show_all(&mut self) {
        self.show_devices();
        self.show_sessions();
        self.show_transfers();
        self.show_settings();
        self.show_offer(Instant::now());
        self.show_notice();
    }

    /// `before` is the language until now.
    pub(super) fn speak(&mut self, before: Language) {
        if before == self.prefs.language {
            return;
        }
        lang::choose(self.prefs.language);
        self.sessions_changed();
        self.show_all();
    }

    pub(super) fn name_of(&self, id: DeviceId) -> String {
        let devices = self
            .net
            .as_ref()
            .map_or_else(|_| vec![], |net| net.devices());
        devices
            .into_iter()
            .find(|device| device.id == id)
            .map_or_else(|| tr!("a device"), |device| device.name)
    }

    pub(super) fn show_devices(&self) {
        let (Some(_), Ok(net)) = (&self.main, &self.net) else {
            return;
        };
        let nearby = net.nearby();
        let now = words::now();
        let row = |device: farhand_core::PairedDevice| {
            let near = nearby.iter().any(|near| near.id == device.id);
            let connected = self.sessions.iter().any(|open| open.device == device.id);
            Device {
                id: device.id.to_string().into(),
                name: device.name.as_str().into(),
                platform: words::platform(device.platform).into(),
                status: words::device_status(&device, near, now).into(),
                nearby: near,
                can_wake: !device.wake.is_empty() && !near && !connected,
                view: device.rights.view,
                control: device.rights.control,
                clipboard: device.rights.clipboard,
                files: device.rights.files,
                unattended: device.rights.unattended,
                browse: device.rights.browse,
            }
        };
        sync(
            &self.rows.devices,
            net.devices().into_iter().map(row).collect(),
        );
        let unpaired = nearby.iter().filter(|near| !near.paired).map(|near| Near {
            id: near.id.to_string().into(),
            name: near.name.as_str().into(),
        });
        sync(&self.rows.nearby, unpaired.collect());
    }

    pub(super) fn show_sessions(&self) {
        let now = words::now();
        let rows = self.sessions.iter().map(|session| Session {
            id: session.id.0 as i32,
            name: session.name.as_str().into(),
            detail: words::session(session, now).into(),
            hosting: session.role == farhand_core::Role::Host,
        });
        sync(&self.rows.sessions, rows.collect());
    }

    pub(super) fn show_transfers(&self) {
        if self.main.is_none() {
            return;
        }
        let rows = self.transfers.iter().map(|transfer| {
            let place = match &transfer.state {
                TransferState::Done(Some(path)) => path.display().to_string(),
                TransferState::Running | TransferState::Done(None) | TransferState::Failed(_) => {
                    String::new()
                }
            };
            Transfer {
                opens: !place.is_empty() && files::may_open(Path::new(&place)),
                id: transfer.id.0 as i32,
                name: transfer.name.as_str().into(),
                detail: words::transfer(transfer, &self.name_of(transfer.device)).into(),
                sending: transfer.direction == farhand_core::Direction::Sending,
                progress: transfer.done as f32 / transfer.size.max(1) as f32,
                running: transfer.state == TransferState::Running,
                failed: matches!(transfer.state, TransferState::Failed(_)),
                place: place.into(),
            }
        });
        sync(&self.rows.transfers, rows.collect());
    }

    pub(super) fn show_settings(&self) {
        let (Some(main), Ok(net)) = (&self.main, &self.net) else {
            return;
        };
        let page = options::to_page(&net.settings(), &self.prefs, autostart::is_on());
        main.invoke_theme(page.theme);
        main.global::<Data>().set_options(page);
    }

    pub(super) fn show_notice(&mut self) {
        if let Some(main) = &self.main
            && let Some((text, bad)) = self.notice.take()
        {
            let data = main.global::<Data>();
            data.set_notice(text.into());
            data.set_notice_bad(bad);
        }
    }

    pub(super) fn pairing_busy(&self, busy: bool) {
        if let Some(main) = &self.main {
            main.global::<Data>().set_pairing_busy(busy);
        }
    }

    /// Whether a pairing code is open and counts down.
    pub(super) fn show_offer(&mut self, now: Instant) -> bool {
        if self.offer.as_ref().is_some_and(|(_, until)| *until <= now) {
            self.offer = None;
        }
        let Some(main) = &self.main else {
            return self.offer.is_some();
        };
        let data = main.global::<Data>();
        let shown = data.get_offer();
        let Some((offer, until)) = &self.offer else {
            if shown.open {
                data.set_offer(Offer::default());
            }
            return false;
        };
        let code = words::code(&offer.code);
        let left = until.saturating_duration_since(now).as_secs_f32().ceil() as u64;
        data.set_offer(Offer {
            open: true,
            qr: if shown.code == code {
                shown.qr
            } else {
                qr(&offer.link)
            },
            code: code.into(),
            left: words::left(left).into(),
        });
        true
    }
}
