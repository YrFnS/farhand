//! The program that keeps a Windows PC's screens dark, by itself. Its other
//! ends lock the PC, which would end every test after it.
#![cfg(windows)]
#![allow(clippy::unwrap_used, reason = "a test may stop at what is wrong")]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::w;

fn covered() -> bool {
    // SAFETY: the name is a constant that ends properly.
    unsafe { FindWindowW(w!("farhand dark screen"), None) }.is_ok()
}

/// What it says first, too.
fn start() -> (Child, String) {
    let mut program = Command::new(env!("CARGO_BIN_EXE_farhand"))
        .arg("hold-dark")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(program.stdout.as_mut().unwrap())
        .read_line(&mut first)
        .unwrap();
    (program, first.trim().to_owned())
}

#[test]
fn it_goes_when_it_is_told_to_and_when_it_is_killed() {
    let (mut program, first) = start();
    if first != "dark" {
        // Wine can't, and an older Windows.
        assert!(!first.is_empty() && !covered());
        assert!(std::env::var_os("CI").is_none(), "{first}");
        _ = writeln!(std::io::stderr(), "SKIPPED the dark screen: {first}");
        return;
    }
    assert!(covered());
    writeln!(program.stdin.take().unwrap(), "light").unwrap();
    assert!(program.wait().unwrap().success());
    assert!(!covered());

    let (mut program, _) = start();
    assert!(covered());
    program.kill().unwrap();
    program.wait().unwrap();
    let start = Instant::now();
    while covered() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "a crash leaves it"
        );
        sleep(Duration::from_millis(20));
    }
}
