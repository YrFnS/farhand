//! Which account a pipe belongs to. Pipe names are the whole machine's, and
//! any other account can make one of farhand's name first.

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    TOKEN_INFORMATION_CLASS, TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER, TokenOwner, TokenUser,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{Owned, PWSTR};

/// Whether the other end of `pipe` was made by this person's account. Nobody
/// can make a pipe in another account's name. False when Windows won't say.
pub fn is_ours(pipe: BorrowedHandle<'_>) -> bool {
    let (mut owner, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
    // SAFETY: the handle is open while it is borrowed, and both pointers are
    // to live places that the call fills.
    let asked = unsafe {
        GetSecurityInfo(
            HANDLE(pipe.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&raw mut owner),
            None,
            None,
            None,
            Some(&raw mut all),
        )
    };
    if asked != ERROR_SUCCESS {
        return false;
    }
    // What an administrator's program makes belongs to all administrators.
    let ours = !owner.is_invalid() && [TokenUser, TokenOwner].iter().any(|kind| is(owner, *kind));
    // SAFETY: the call above allocated it, and `owner`, which points into it,
    // isn't used any more.
    unsafe { LocalFree(Some(HLOCAL(all.0))) };
    ours
}

/// This person's account, in the numbers that Windows writes it with.
pub fn account() -> Option<String> {
    let space = ask(TokenUser)?;
    let mut text = PWSTR::null();
    // SAFETY: `ask` filled the start of `space` with this record, `space` is
    // aligned for it, and the id in it points into `space`. The other pointer
    // is to a live place that the call fills.
    unsafe {
        let user = (*space.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        ConvertSidToStringSidW(user, &raw mut text).ok()?;
    }
    // SAFETY: the call succeeded, so this is a text that ends properly.
    let account = unsafe { text.to_string() };
    // SAFETY: the call above allocated it, and it was copied.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    account.ok()
}

/// Whether `owner` is what this process's token says for `kind`, which is
/// `TokenUser` or `TokenOwner`.
fn is(owner: PSID, kind: TOKEN_INFORMATION_CLASS) -> bool {
    let Some(space) = ask(kind) else {
        return false;
    };
    let start = space.as_ptr();
    // SAFETY: the call filled the start of `space` with the record of that
    // kind, `space` is large and aligned enough for either, and both ids are
    // valid: the caller's, and the one Windows wrote into `space`.
    unsafe {
        let ours = if kind == TokenUser {
            (*start.cast::<TOKEN_USER>()).User.Sid
        } else {
            (*start.cast::<TOKEN_OWNER>()).Owner
        };
        EqualSid(owner, ours).is_ok()
    }
}

/// What this process's token says for `kind`. An id in it takes at most 68
/// bytes, after a pointer and a few flags. In u64s, so that the pointer is
/// aligned, and in a box, because it points into itself.
pub fn ask(kind: TOKEN_INFORMATION_CLASS) -> Option<Box<[u64; 16]>> {
    let mut token = HANDLE::default();
    // SAFETY: the pointer is to a live handle, which the call fills. The
    // process's own handle always works and needs no closing.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: the call succeeded, so the handle is good, and it has no other
    // owner.
    let token = unsafe { Owned::new(token) };
    let mut space = Box::new([0_u64; 16]);
    let size = size_of_val(&*space) as u32;
    let mut used = 0;
    // SAFETY: the pointer and the size are those of `space`, so the call
    // writes inside it or fails.
    unsafe {
        let space = space.as_mut_ptr().cast::<c_void>();
        GetTokenInformation(*token, kind, Some(space), size, &raw mut used)
    }
    .ok()?;
    Some(space)
}

#[cfg(test)]
#[path = "owner_tests.rs"]
mod tests;
