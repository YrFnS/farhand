use farhand_proto::InputEvent;

use crate::Result;

/// Turns events into real input. The core has checked the sender's rights.
///
/// Dropping it lets go of every key, button and finger it still holds down.
pub trait InputSink {
    /// An error says that this event didn't work. The sink stays usable
    /// unless the error is `Lost`.
    fn send(&mut self, event: &InputEvent) -> Result<()>;
}
