use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;

/// A program that writes down how it was called.
fn played(name: &str, script: &str) -> String {
    let folder = std::env::temp_dir().join(format!("fh-power-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file.display().to_string()
}

#[test]
fn a_pc_without_systemd_is_asked_through_elogind() {
    let elogind = played("loginctl", "echo \"$@\" > \"$0.said\"");
    ask_one(&["/no/systemctl", &elogind], "suspend").unwrap();
    let said = fs::read_to_string(format!("{elogind}.said")).unwrap();
    assert_eq!(said, "suspend --no-ask-password\n");
}

#[test]
fn a_no_is_passed_on_and_ends_it() {
    let systemd = played("systemctl", "echo 'Access denied' >&2; exit 1");
    let other = played("other", "echo > \"$0.said\"");
    let why = ask_one(&[&systemd, &other], "reboot").unwrap_err();
    assert!(matches!(&why, Error::NotAllowed(why) if why.contains("Access denied")));
    assert!(!fs::exists(format!("{other}.said")).unwrap());
}

#[test]
fn a_pc_with_neither_says_so() {
    let why = ask_one(&["/no/systemctl", "/no/loginctl"], "suspend").unwrap_err();
    assert!(matches!(why, Error::Unsupported(_)));
}
