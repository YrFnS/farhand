//! What was found, line by line, beside the program. Several processes write
//! it, each line in one go. No names, addresses or keys go in.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use windows::Win32::System::SystemInformation::GetLocalTime;

/// Program Files, which only administrators and Windows can write. While
/// developing, wherever the program was built.
pub fn folder() -> PathBuf {
    let program = std::env::current_exe().unwrap_or_default();
    program.parent().map(PathBuf::from).unwrap_or_default()
}

pub fn say(text: &str) {
    // SAFETY: takes nothing.
    let now = unsafe { GetLocalTime() };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {text}\r\n",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
    print!("{line}");
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder().join("report.txt"));
    if let Ok(mut file) = file {
        let _ = file.write_all(line.as_bytes());
    }
}
