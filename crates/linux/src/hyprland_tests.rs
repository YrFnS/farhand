use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use super::*;

/// Answers one question the way Hyprland does.
fn hyprland(question: &'static str, answer: &'static str) -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("fh-hypr-{}-{count}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let socket = UnixListener::bind(&path).unwrap();
    let address = path.clone();
    thread::spawn(move || {
        let (mut stream, _) = socket.accept().unwrap();
        std::fs::remove_file(address).unwrap();
        let mut asked = vec![0; question.len()];
        stream.read_exact(&mut asked).unwrap();
        assert_eq!(asked, question.as_bytes());
        stream.write_all(answer.as_bytes()).unwrap();
    });
    path
}

#[test]
fn the_focused_screen_is_known() {
    let answer =
        r#"[{"id":0,"name":"eDP-1","focused":false},{"id":1,"name":"DP-2","focused":true}]"#;
    let found = focused_screen(&hyprland("j/monitors", answer));
    assert_eq!(found.as_deref(), Some("DP-2"));
    assert_eq!(focused_screen(&hyprland("j/monitors", "[]")), None);
    assert_eq!(
        focused_screen(&hyprland("j/monitors", "unknown request")),
        None
    );
    assert_eq!(focused_screen(Path::new("/nowhere")), None);
}

#[test]
fn the_main_keyboard_is_the_persons_and_not_ours() {
    let answer = r#"{"mice":[],"keyboards":[
        {"name":"power-button","layout":"us","main":false},
        {"name":"hl-virtual-keyboard-farhand","layout":"","main":true},
        {"name":"at-keyboard","rules":"","model":"pc105","layout":"us,ara","variant":",",
         "options":"grp:alt_shift_toggle","active_keymap":"Arabic","main":true}]}"#;
    let keyboard = main_keyboard(&hyprland("j/devices", answer)).unwrap();
    assert_eq!(keyboard.layout, "us,ara");
    assert_eq!(keyboard.options, "grp:alt_shift_toggle");
    assert_eq!(keyboard.active, "Arabic");
}

#[test]
fn pictures_are_upright_from_0_57_on() {
    for (answer, upright) in [
        (r#"{"version":"0.57.2","tag":"v0.57.2"}"#, true),
        (r#"{"version":"0.56.9"}"#, false),
        (r#"{"tag":"v0.45.2-12-gabc"}"#, false),
        (r#"{"version":"1.0.0"}"#, true),
        (r#"{"version":""}"#, true),
    ] {
        assert_eq!(
            turns_pictures(&hyprland("j/version", answer)),
            upright,
            "{answer}"
        );
    }
}
