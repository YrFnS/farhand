use std::os::windows::io::AsHandle;

use interprocess::os::windows::named_pipe::{DuplexPipeStream, PipeListenerOptions, pipe_mode};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::{U16CStr, u16cstr};

use super::is_ours;

/// Whether the caller of a pipe made as `rights` says finds it its own.
/// `None` when this account may not make such a pipe.
fn found(name: &str, rights: &U16CStr) -> Option<bool> {
    let path = format!(r"\\.\pipe\farhand-test-{name}-{}", std::process::id());
    let _pipe = PipeListenerOptions::new()
        .path(path.as_str())
        .security_descriptor(Some(SecurityDescriptor::deserialize(rights).unwrap()))
        .create_duplex::<pipe_mode::Bytes>()
        .ok()?;
    let caller = DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path(path.as_str()).unwrap();
    Some(is_ours(caller.as_handle()))
}

#[test]
fn a_pipe_is_told_by_the_account_that_made_it() {
    assert_eq!(found("ours", u16cstr!("D:P(A;;GA;;;OW)")), Some(true));
    // As farhand makes it, so that one with more rights is found, too.
    let named = format!("O:{}D:P(A;;GA;;;OW)", super::account().unwrap());
    let named = widestring::U16CString::from_str(named).unwrap();
    assert_eq!(found("named", &named), Some(true));
    // Windows lets nobody but the system do this, Wine lets anybody.
    let system = found("system", u16cstr!("O:SYD:(A;;GA;;;WD)"));
    assert_ne!(system, Some(true));
}
