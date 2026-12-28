//! Slint on winit, with two additions: windows that say what they are for,
//! and an overlay that is drawn into the viewer's own window instead of
//! getting one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use i_slint_backend_winit::{Backend, CustomApplicationHandler, EventResult};
use i_slint_core::api::PlatformError;
use i_slint_core::platform::{Clipboard, EventLoopProxy, Platform, WindowAdapter};
use i_slint_core::{InternalToken, SlintContextWeak};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use winit::event::{DeviceEvent, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{WindowAttributes, WindowId};

use crate::app;

/// What a window is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Main,
    Strip,
    Approval,
    Viewer,
}

#[cfg(target_os = "linux")]
impl Role {
    /// Compositors match rules on these names, so they don't change.
    pub fn app_id(self) -> &'static str {
        match self {
            Self::Main => "farhand",
            Self::Strip => "farhand-strip",
            Self::Approval => "farhand-approval",
            Self::Viewer => "farhand-viewer",
        }
    }
}

thread_local! {
    /// What the next Slint window is for.
    static ROLE: Cell<Role> = const { Cell::new(Role::Main) };
    /// Whether the next Slint component is an overlay, and what it got.
    static OVERLAY: Cell<bool> = const { Cell::new(false) };
    static MADE: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
}

/// Makes a Slint window for something else than the main window.
pub fn with_role<T>(role: Role, make: impl FnOnce() -> T) -> T {
    ROLE.set(role);
    let made = make();
    ROLE.set(Role::Main);
    crate::lang::tell_windows();
    made
}

/// Makes a component that has no window and is drawn by its owner.
pub fn overlay<T>(
    make: impl FnOnce() -> Result<T, PlatformError>,
) -> Result<(Rc<MinimalSoftwareWindow>, T), PlatformError> {
    OVERLAY.set(true);
    let made = make();
    OVERLAY.set(false);
    crate::lang::tell_windows();
    let window = MADE.take();
    window
        .zip(Some(made?))
        .ok_or_else(|| PlatformError::Other("the overlay got no window".into()))
}

struct Shell(Backend);

impl Platform for Shell {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        if OVERLAY.get() {
            let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
            MADE.replace(Some(Rc::clone(&window)));
            return Ok(window);
        }
        self.0.create_window_adapter()
    }

    // The rest is what the backend does, call by call.

    fn run_event_loop(&self) -> Result<(), PlatformError> {
        self.0.run_event_loop()
    }

    fn process_events(
        &self,
        timeout: Option<Duration>,
        token: InternalToken,
    ) -> Result<std::ops::ControlFlow<()>, PlatformError> {
        self.0.process_events(timeout, token)
    }

    fn bind_context(&self, context: SlintContextWeak, token: InternalToken) {
        self.0.bind_context(context, token);
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        self.0.new_event_loop_proxy()
    }

    fn click_interval(&self) -> Duration {
        self.0.click_interval()
    }

    fn cursor_flash_cycle(&self) -> Duration {
        self.0.cursor_flash_cycle()
    }

    fn set_clipboard_text(&self, text: &str, clipboard: Clipboard) {
        self.0.set_clipboard_text(text, clipboard);
    }

    fn clipboard_text(&self, clipboard: Clipboard) -> Option<String> {
        self.0.clipboard_text(clipboard)
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        self.0.open_url(url)
    }
}

/// Passes on what winit says about windows that Slint doesn't know.
struct Others;

impl CustomApplicationHandler for Others {
    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        window: WindowId,
        _winit: Option<&winit::window::Window>,
        slint: Option<&slint::Window>,
        event: &WindowEvent,
    ) -> EventResult {
        if slint.is_none() {
            app::with(|app| app.viewers.window_event(window, event));
        }
        EventResult::Propagate
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device: winit::event::DeviceId,
        event: DeviceEvent,
    ) -> EventResult {
        if let DeviceEvent::MouseMotion { delta } = event {
            app::with(|app| app.viewers.mouse_motion(delta));
        }
        EventResult::Propagate
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) -> EventResult {
        app::with(|app| app.draw());
        EventResult::Propagate
    }
}

pub fn name(attributes: WindowAttributes, role: Role) -> WindowAttributes {
    #[cfg(target_os = "linux")]
    let attributes = {
        use winit::platform::{wayland, x11};
        let id = role.app_id();
        let attributes = wayland::WindowAttributesExtWayland::with_name(attributes, id, "");
        x11::WindowAttributesExtX11::with_name(attributes, id, id)
    };
    #[cfg(windows)]
    let attributes = {
        use winit::platform::windows::WindowAttributesExtWindows;
        attributes.with_skip_taskbar(role == Role::Strip)
    };
    // The strip must not take the keyboard from what someone is doing.
    attributes.with_active(role != Role::Strip)
}

/// Before the first window.
pub fn install() -> Result<(), String> {
    let backend = Backend::builder()
        .with_renderer_name("software")
        .with_window_attributes_hook(|attributes| name(attributes, ROLE.get()))
        .with_custom_application_handler(Box::new(Others))
        .build()
        .map_err(|error| format!("There is no desktop to open a window on: {error}"))?;
    slint::platform::set_platform(Box::new(Shell(backend)))
        .map_err(|error| format!("The windows can't be started: {error}"))
}

/// Puts text on this PC's own clipboard.
pub fn copy(text: &str) {
    if let Some(context) = i_slint_core::SlintContext::current() {
        context
            .platform()
            .set_clipboard_text(text, Clipboard::DefaultClipboard);
    }
}
