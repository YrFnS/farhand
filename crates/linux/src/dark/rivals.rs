//! Hyprland keeps a request for a screen's colours that it has refused, and
//! refuses all after it until it is started again. So farhand looks for the
//! programs that hold them before it asks. hyprsunset has another way.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use farhand_platform::{Error, Result};

/// The system keeps the first fifteen letters of a program's name.
const RIVALS: [&str; 6] = [
    "gammastep",
    "redshift",
    "sunsetr",
    "wl-gammactl",
    "wl-gammarelay",
    "wlsunset",
];

pub fn none_runs() -> Result<()> {
    find(Path::new("/proc")).map_or(Ok(()), |rival| {
        Err(Error::NotAllowed(format!(
            "{rival} changes the colours of that PC's screens, so farhand can't make them dark. \
             Close it there first."
        )))
    })
}

/// Among the programs of this person.
fn find(processes: &Path) -> Option<&'static str> {
    let me = fs::metadata("/proc/self").ok()?.uid();
    fs::read_dir(processes).ok()?.flatten().find_map(|process| {
        if !process.metadata().is_ok_and(|about| about.uid() == me) {
            return None;
        }
        let name = fs::read(process.path().join("comm")).ok()?;
        RIVALS
            .into_iter()
            .find(|rival| name.starts_with(rival.as_bytes()))
    })
}

#[cfg(test)]
#[path = "rivals_tests.rs"]
mod tests;
