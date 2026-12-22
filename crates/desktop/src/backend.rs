//! This PC as a device that can be controlled. The only file that knows the
//! two system crates.

use std::sync::Arc;

use farhand_platform::HostBackend;

/// Looks at others and can't be controlled: this build has no system crate.
struct ViewerOnly;

impl HostBackend for ViewerOnly {}

pub fn host() -> Arc<dyn HostBackend> {
    Arc::new(ViewerOnly)
}
