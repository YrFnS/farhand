//! All open viewers, and what winit says about their windows.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use farhand_core::SessionId;
use farhand_proto::{DeviceId, InputEvent, Key};
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{CustomCursor, Icon, Window, WindowId};

use super::link::{LinkId, News};
use super::screen::{Screen, Wants};
use crate::lang::tr;
use crate::net::Net;
use crate::shell::{self, Role};
use crate::{app, icon};

#[derive(Default)]
pub struct Viewers {
    open: HashMap<WindowId, Screen>,
    links: u64,
    /// Files dropped on a window arrive one by one.
    dropped: Vec<PathBuf>,
}

/// On the event loop, because only there a window can be made.
pub fn make_window(event_loop: &ActiveEventLoop, name: &str) -> Result<Arc<Window>, String> {
    let (rgba, width, height) = icon::app();
    let attributes = Window::default_attributes()
        .with_title(format!("{name} - farhand"))
        .with_inner_size(LogicalSize::new(1280, 720))
        .with_min_inner_size(LogicalSize::new(360, 240))
        .with_window_icon(Icon::from_rgba(rgba, width, height).ok());
    event_loop
        .create_window(shell::name(attributes, Role::Viewer))
        .map(Arc::new)
        .map_err(|error| tr!("The viewer's window can't be opened: {why}", why = error))
}

impl Viewers {
    /// The window that already shows this device, brought to the front.
    pub fn show(&self, device: DeviceId) -> bool {
        let found = self.open.values().find(|screen| screen.device == device);
        if let Some(screen) = found {
            screen.window.set_minimized(false);
            screen.window.focus_window();
        }
        found.is_some()
    }

    pub fn open(
        &mut self,
        net: &Net,
        window: Arc<Window>,
        device: DeviceId,
        name: String,
        wants: Wants,
    ) -> Result<(), String> {
        let id = window.id();
        self.open
            .insert(id, Screen::new(window, device, name, wants)?);
        self.connect(id, net);
        Ok(())
    }

    pub fn connect(&mut self, id: WindowId, net: &Net) {
        self.links += 1;
        let link = LinkId(self.links);
        self.with(id, |screen| screen.connect(net, link));
    }

    pub fn close(&mut self, id: WindowId) {
        self.open.remove(&id);
    }

    pub fn close_all(&mut self) {
        self.open.clear();
    }

    /// The person ended the session elsewhere: its window goes with it.
    pub fn close_session(&mut self, session: SessionId) {
        self.open
            .retain(|_, screen| screen.session_id() != Some(session));
    }

    pub fn with(&mut self, id: WindowId, act: impl FnOnce(&mut Screen)) {
        if let Some(screen) = self.open.get_mut(&id) {
            act(screen);
        }
    }

    pub fn news(&mut self, link: LinkId, news: News) {
        // What an earlier try still has to say is of no interest.
        if let Some(screen) = self.open.values_mut().find(|screen| screen.has(link)) {
            screen.news(news);
        }
    }

    pub fn pointer_made(&mut self, id: WindowId, scale: f64, cursor: CustomCursor) {
        if let Some(screen) = self.open.get_mut(&id) {
            screen.pointer_made(scale, cursor);
        }
    }

    pub fn painter_failed(&mut self, id: WindowId, why: &str) {
        let Some(screen) = self.open.get_mut(&id) else {
            return;
        };
        if let Err(why) = screen.fall_back(why) {
            self.close(id);
            app::say(tr!("The viewer closed. {why}", why = why), true);
        }
    }

    /// Which want to connect again now, and whether any still counts down.
    pub fn tick(&mut self, now: Instant) -> (Vec<WindowId>, bool) {
        let due = self
            .open
            .iter_mut()
            .filter_map(|(id, screen)| screen.tick(now).then_some(*id))
            .collect();
        (due, self.open.values().any(Screen::waits))
    }

    /// Those whose device broke off and is among these.
    pub fn waiting_for(&self, devices: &[DeviceId]) -> Vec<WindowId> {
        let waiting = self.open.iter().filter(|(_, screen)| {
            screen.broken && screen.session_id().is_none() && devices.contains(&screen.device)
        });
        waiting.map(|(id, _)| *id).collect()
    }

    pub fn draw_overlays(&self) {
        for screen in self.open.values() {
            screen.draw_overlay();
        }
    }

    pub fn mouse_motion(&mut self, delta: (f64, f64)) {
        let mut open = self.open.values_mut();
        if let Some(screen) = open.find(|screen| screen.mouse.locked) {
            let twins = &mut screen.mouse.twins;
            if twins.as_mut().is_some_and(|twins| twins.again(delta)) {
                return;
            }
            screen.send(InputEvent::PointerBy {
                dx: delta.0 as f32,
                dy: delta.1 as f32,
            });
        }
    }

    /// A key that the system would have kept for itself.
    #[cfg_attr(not(windows), expect(dead_code, reason = "only Windows has the hook"))]
    pub fn hooked(&mut self, key: Key, down: bool) {
        let focused = self
            .open
            .values_mut()
            .find(|screen| screen.window.has_focus());
        if let Some(screen) = focused {
            screen.hooked(key, down);
        }
    }

    pub fn window_event(&mut self, id: WindowId, event: &WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.close(id);
            return;
        }
        if let WindowEvent::DroppedFile(path) = event {
            self.dropped.push(path.clone());
            if self.dropped.len() == 1 {
                app::post(move |app| {
                    let paths = std::mem::take(&mut app.viewers.dropped);
                    app.viewer_sends(id, paths);
                });
            }
            return;
        }
        let Some(screen) = self.open.get_mut(&id) else {
            return;
        };
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "winit has many events, and a viewer needs these"
        )]
        match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => screen.resized(),
            WindowEvent::CursorMoved { position, .. } => {
                screen.pointer_moved((position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => screen.pointer_left(),
            WindowEvent::MouseInput { state, button, .. } => screen.mouse_button(*button, *state),
            WindowEvent::MouseWheel { delta, .. } => screen.wheel(*delta),
            WindowEvent::PinchGesture { delta, .. } => screen.zoom(*delta as f32 * 5.0),
            // Made up by winit when the window gets the keyboard: nobody
            // pressed these for the host.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: true,
                ..
            } if event.state == ElementState::Pressed => {}
            WindowEvent::KeyboardInput { event, .. } => screen.typed(event),
            WindowEvent::Ime(Ime::Commit(text)) => screen.send(InputEvent::Text(text.clone())),
            WindowEvent::Focused(on) => screen.focus(*on),
            // The system asks for the window's content again.
            WindowEvent::RedrawRequested | WindowEvent::Occluded(false) => screen.refresh(),
            _ => {}
        }
    }
}
