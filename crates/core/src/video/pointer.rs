//! Leaves the pointer out of the pictures for a viewer that draws it itself,
//! and tells that viewer what it looks like.

use farhand_platform::{HostBackend, VideoSource};
use farhand_proto::PointerLook;

/// For one source, which starts with the pointer in its pictures.
#[derive(Default)]
pub(super) struct Pointer {
    apart: bool,
    told: Option<PointerLook>,
}

impl Pointer {
    /// Does as the viewer asks now. Gives what it has to hear.
    pub(super) fn follow(
        &mut self,
        apart: bool,
        source: &mut dyn VideoSource,
        backend: &dyn HostBackend,
    ) -> Option<PointerLook> {
        if apart != self.apart {
            source.set_pointer(!apart);
            *self = Self { apart, told: None };
        }
        if !apart {
            return None;
        }
        let look = backend.pointer_look()?;
        (self.told != Some(look)).then(|| {
            self.told = Some(look);
            look
        })
    }
}
