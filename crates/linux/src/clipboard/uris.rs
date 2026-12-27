//! Copied files, which Linux programs pass on as a list of addresses.

use std::ffi::OsString;
use std::fmt::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub const LIST: &str = "text/uri-list";
/// The same with a first line that says whether they are to be moved. Older
/// file managers know only this one.
pub const GNOME: &str = "x-special/gnome-copied-files";

/// `None` unless all of it is files of this PC: browsers offer the links that
/// people copy the same way.
pub fn read(list: &str) -> Option<Vec<PathBuf>> {
    let lines = list.lines().map(str::trim);
    let lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    let files: Vec<PathBuf> = lines.map(path).collect::<Option<_>>()?;
    (!files.is_empty()).then_some(files)
}

fn path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let start = rest.find('/')?;
    if !matches!(&rest[..start], "" | "localhost") {
        return None;
    }
    let mut bytes = Vec::new();
    let mut rest = &rest.as_bytes()[start..];
    while let Some((byte, after)) = rest.split_first() {
        rest = after;
        if *byte == b'%' {
            let (digits, after) = rest.split_at_checked(2)?;
            let digits = std::str::from_utf8(digits).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = after;
        } else {
            bytes.push(*byte);
        }
    }
    (!bytes.contains(&0)).then(|| OsString::from_vec(bytes).into())
}

/// In the form that both kinds share.
pub fn write(files: &[PathBuf]) -> Vec<String> {
    files.iter().map(|file| uri(file)).collect()
}

fn uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            uri.push(char::from(*byte));
        } else {
            _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(test)]
#[path = "uris_tests.rs"]
mod tests;
