//! Starts a program as somebody else: in the session at the PC's own screen,
//! or as an account with few rights.

use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows::Win32::Security::{
    AdjustTokenPrivileges, DuplicateTokenEx, LOGON32_LOGON_SERVICE, LOGON32_PROVIDER_DEFAULT,
    LUID_AND_ATTRIBUTES, LogonUserW, LookupPrivilegeValueW, SE_ASSIGNPRIMARYTOKEN_NAME,
    SE_INCREASE_QUOTA_NAME, SE_PRIVILEGE_ENABLED, SecurityImpersonation, SetTokenInformation,
    TOKEN_ALL_ACCESS, TOKEN_PRIVILEGES, TokenPrimary, TokenSessionId,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess,
    OpenProcessToken, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW, TerminateProcess,
    WaitForSingleObject,
};
use windows::core::{HSTRING, Owned, PCWSTR, PWSTR, Result, w};

/// Ends the program in it when this process ends, however it ends. One job for
/// each program: those of one job must all be in the same session, and the
/// helper and the encoders' check aren't.
struct Job(Owned<HANDLE>);

impl Job {
    fn new() -> Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the new handle has no other owner, and the record is live
        // and of the size that is said.
        unsafe {
            let job = Owned::new(CreateJobObjectW(None, PCWSTR::null())?);
            SetInformationJobObject(
                *job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast::<c_void>(),
                size_of_val(&limits) as u32,
            )?;
            Ok(Self(job))
        }
    }
}

pub struct Child {
    process: Owned<HANDLE>,
    _job: Job,
}

impl Child {
    pub fn runs(&self) -> bool {
        // SAFETY: the handle is open. 0 means that the process has ended.
        unsafe { WaitForSingleObject(*self.process, 0) }.0 != 0
    }

    pub fn end(&self) {
        // SAFETY: the handle is open and is that of a process started here.
        let _ = unsafe { TerminateProcess(*self.process, 1) };
    }

    /// How it ended, for a program that did.
    pub fn code(&self) -> String {
        let mut code = 0;
        // SAFETY: the handle is open and the pointer is live.
        match unsafe { GetExitCodeProcess(*self.process, &raw mut code) } {
            Ok(()) => format!("code 0x{code:X}"),
            Err(why) => format!("an unknown code: {why}"),
        }
    }
}

fn own_token() -> Result<Owned<HANDLE>> {
    let mut token = HANDLE::default();
    // SAFETY: the pointer is live, and the new handle has no other owner.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &raw mut token)?;
        Ok(Owned::new(token))
    }
}

/// LocalSystem has both, switched off.
pub fn may_start_others() -> Result<()> {
    let token = own_token()?;
    for name in [SE_ASSIGNPRIMARYTOKEN_NAME, SE_INCREASE_QUOTA_NAME] {
        let mut wanted = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Attributes: SE_PRIVILEGE_ENABLED,
                ..LUID_AND_ATTRIBUTES::default()
            }],
        };
        // SAFETY: the name is a constant, and the record is live and holds
        // the one privilege that it says.
        unsafe {
            LookupPrivilegeValueW(None, name, &raw mut wanted.Privileges[0].Luid)?;
            AdjustTokenPrivileges(*token, false, Some(&raw const wanted), 0, None, None)?;
        }
    }
    Ok(())
}

/// This program again, as LocalSystem, where the person at the PC is.
pub fn helper(session: u32) -> Result<Child> {
    let own = own_token()?;
    let mut token = HANDLE::default();
    // SAFETY: the pointers are live, the new token has no other owner, and a
    // session is a u32.
    let token = unsafe {
        DuplicateTokenEx(
            *own,
            TOKEN_ALL_ACCESS,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &raw mut token,
        )?;
        let token = Owned::new(token);
        SetTokenInformation(
            *token,
            TokenSessionId,
            (&raw const session).cast::<c_void>(),
            size_of::<u32>() as u32,
        )?;
        token
    };
    let program = std::env::current_exe().unwrap_or_default();
    start(*token, &program, "helper", None)
}

/// The encoders' check as LocalService, in session 0. What it says goes into
/// `output`.
pub fn encoders(program: &Path, output: &std::fs::File) -> Result<Child> {
    let mut token = HANDLE::default();
    // SAFETY: the names are constants, the pointer is live, and the new token
    // has no other owner.
    let token = unsafe {
        LogonUserW(
            w!("LocalService"),
            w!("NT AUTHORITY"),
            PCWSTR::null(),
            LOGON32_LOGON_SERVICE,
            LOGON32_PROVIDER_DEFAULT,
            &raw mut token,
        )?;
        Owned::new(token)
    };
    start(*token, program, "", Some(HANDLE(output.as_raw_handle())))
}

fn start(token: HANDLE, program: &Path, word: &str, output: Option<HANDLE>) -> Result<Child> {
    let job = Job::new()?;
    let line = format!("\"{}\" {word}", program.display());
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    // Without a word a program gets the desktop of the one that starts it, and
    // LocalService may not use LocalSystem's: it would end before it began. An
    // empty word has Windows pick the one that belongs to the account.
    let desktop = match output {
        Some(_) => "\0",
        None => "winsta0\\default\0",
    };
    let mut desktop: Vec<u16> = desktop.encode_utf16().collect();
    let mut how = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpDesktop: PWSTR(desktop.as_mut_ptr()),
        ..STARTUPINFOW::default()
    };
    if let Some(output) = output {
        how.dwFlags = STARTF_USESTDHANDLES;
        how.hStdOutput = output;
        how.hStdError = output;
        // SAFETY: the handle is open while its file is borrowed.
        unsafe { SetHandleInformation(output, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    }
    let mut new = PROCESS_INFORMATION::default();
    // SAFETY: every text ends with a zero and outlives the call, as do the
    // records. Both new handles have no other owner.
    unsafe {
        CreateProcessAsUserW(
            Some(token),
            &HSTRING::from(program),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            output.is_some(),
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &raw const how,
            &raw mut new,
        )?;
        drop(Owned::new(new.hThread));
        let assigned = AssignProcessToJobObject(*job.0, new.hProcess);
        let child = Child {
            process: Owned::new(new.hProcess),
            _job: job,
        };
        if let Err(why) = assigned {
            // It must not outlive the service.
            child.end();
            return Err(why);
        }
        Ok(child)
    }
}
