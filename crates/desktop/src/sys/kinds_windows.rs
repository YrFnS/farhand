//! Which kinds of files are programs, or make Windows run something.

use windows::Win32::UI::Shell::AssocIsDangerous;
use windows::core::HSTRING;

/// Also known to Windows, but not to every version of it.
const RUN: [&str; 14] = [
    "exe", "com", "scr", "bat", "cmd", "ps1", "vbs", "js", "wsf", "hta", "msi", "lnk", "reg", "jar",
];

/// `kind` is what follows the last dot of a name.
pub fn runs(kind: &str) -> bool {
    let known = RUN.iter().any(|run| kind.eq_ignore_ascii_case(run));
    // SAFETY: the text lives longer than the call, and ends properly.
    known || unsafe { AssocIsDangerous(&HSTRING::from(format!(".{kind}"))) }.as_bool()
}
