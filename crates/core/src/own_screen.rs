//! A screen in the viewer's own shape, which the host adds for it and takes
//! away afterwards.

use std::sync::{Arc, Mutex};

use farhand_proto::{DeviceId, HostMessage, ScreenId, ScreenShape};
use tokio::sync::mpsc;

use crate::SessionId;
use crate::session::Session;
use crate::session::worker::Worker;
use crate::shared::Shared;
use crate::util::lock;
use crate::wanted::Wanted;

/// The sides of a screen that anyone could look at.
const SIDES: std::ops::RangeInclusive<u32> = 320..=8192;
/// In percent.
const SCALES: std::ops::RangeInclusive<u16> = 50..=500;

const NOT_ALLOWED: &str = "The other device doesn't let this one add a screen.";
const TAKEN: &str = "Another device has a screen of its own there. Turn that one off first.";

/// The one that is there now. All windows move to it, so there can't be two.
#[derive(Default)]
pub(crate) struct OwnScreens(Mutex<Option<Held>>);

#[derive(Clone, Copy)]
struct Held {
    session: SessionId,
    device: DeviceId,
}

/// One session's way to it. A desktop takes a moment for each wish.
pub(crate) struct OwnScreen {
    desk: Arc<Wanted<Option<ScreenShape>>>,
    thread: Worker,
}

impl OwnScreen {
    pub(crate) fn new(
        shared: &Arc<Shared>,
        session: &Arc<Session>,
        control: &mpsc::Sender<HostMessage>,
    ) -> Self {
        let desk = Arc::new(Wanted::new());
        let thread = ScreenThread {
            desk: Arc::clone(&desk),
            shared: Arc::clone(shared),
            session: Arc::clone(session),
            control: control.clone(),
        };
        Self {
            desk,
            thread: Worker::new("farhand-screen", move || thread.run()),
        }
    }

    pub(crate) fn ask(&self, shape: Option<ScreenShape>) {
        self.desk.set(Some(shape));
        self.thread.start();
    }

    /// The device may not have one any more.
    pub(crate) fn taken(&self) {
        self.desk.set(Some(None));
    }

    pub(crate) async fn close(&self) {
        self.desk.close();
        self.thread.ended().await;
    }
}

/// Nobody closes it where the session's own task has crashed.
impl Drop for OwnScreen {
    fn drop(&mut self) {
        self.desk.close();
    }
}

/// Adds the screen, and takes it away when the session is over.
struct ScreenThread {
    desk: Arc<Wanted<Option<ScreenShape>>>,
    shared: Arc<Shared>,
    session: Arc<Session>,
    control: mpsc::Sender<HostMessage>,
}

impl ScreenThread {
    fn run(self) {
        // Its drop takes the screen away, also when this panics.
        let holder = Holder(&self);
        while let Some((shape, version)) = self.desk.next() {
            let made = match shape {
                Some(shape) => holder.shape(&shape).map(Some),
                None => {
                    holder.let_go();
                    Ok(None)
                }
            };
            self.desk.clear(version);
            // The viewer has to know the screen before it hears that it is
            // its own. Which ones there are is for those who may see them.
            let view = self.session.rights.borrow().view;
            if view && let Ok(screens) = self.shared.backend.screens() {
                self.tell(HostMessage::Screens(screens));
            }
            match made {
                Ok(screen) => self.tell(HostMessage::OwnScreen(screen)),
                Err(reason) => {
                    self.tell(HostMessage::OwnScreen(None));
                    self.tell(HostMessage::Refused { reason });
                }
            }
        }
    }

    fn tell(&self, message: HostMessage) {
        // The writer ends only with the connection.
        let _ = self.control.blocking_send(message);
    }
}

struct Holder<'a>(&'a ScreenThread);

impl Holder<'_> {
    fn shape(&self, shape: &ScreenShape) -> Result<ScreenId, String> {
        let ScreenThread {
            shared, session, ..
        } = self.0;
        // Taken for as long as it takes, so that two never do this at once.
        let mut held = lock(&shared.own_screens.0);
        // It moves everything the person has open, so seeing isn't enough.
        let rights = *session.rights.borrow();
        if !(rights.view && rights.control) {
            return Err(NOT_ALLOWED.into());
        }
        // A device that lost its connection may be back before the old one is
        // noticed to be gone. It then goes on with the screen it has.
        if held.is_some_and(|held| held.device != session.device) {
            return Err(TAKEN.into());
        }
        let most = shared.store.settings().max_fps;
        let shape = ScreenShape {
            width: shape.width.clamp(*SIDES.start(), *SIDES.end()),
            height: shape.height.clamp(*SIDES.start(), *SIDES.end()),
            scale: shape.scale.clamp(*SCALES.start(), *SCALES.end()),
            fps: shape.fps.clamp(1, most),
        };
        *held = None;
        let screen = shared.backend.shape_screen(&shape);
        let screen = screen.map_err(|error| error.to_string())?;
        *held = Some(Held {
            session: session.id,
            device: session.device,
        });
        Ok(screen)
    }

    /// Takes the screen away, unless a newer session of the same device has
    /// it by now.
    fn let_go(&self) {
        let mut held = lock(&self.0.shared.own_screens.0);
        if held
            .take_if(|held| held.session == self.0.session.id)
            .is_some()
        {
            self.0.shared.backend.remove_screen();
        }
    }
}

impl Drop for Holder<'_> {
    fn drop(&mut self) {
        self.let_go();
    }
}
