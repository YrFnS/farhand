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
    hyprland_at(std::env::temp_dir().join(name), question, answer)
}

fn hyprland_at(path: PathBuf, question: &'static str, answer: &'static str) -> PathBuf {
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
fn the_pointers_place_is_known() {
    let answer = r#"{ "x": 1200, "y": -3 }"#;
    let found = pointer_at(&hyprland("j/cursorpos", answer));
    assert_eq!(found, Some((1200, -3)));
    assert_eq!(
        pointer_at(&hyprland("j/cursorpos", "unknown request")),
        None
    );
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
fn an_input_methods_keyboard_doesnt_hide_the_persons() {
    let answer = r#"{"keyboards":[
        {"name":"power-button","layout":"us","active_keymap":"English (US)","main":false},
        {"name":"at-translated-set-2-keyboard","layout":"us,ara","active_keymap":"Arabic","main":false},
        {"name":"hl-virtual-keyboard-fcitx5","layout":"","active_keymap":"error","main":true}]}"#;
    let keyboard = main_keyboard(&hyprland("j/devices", answer)).unwrap();
    assert_eq!(keyboard.layout, "us,ara");
    assert_eq!(keyboard.active, "Arabic");
    let other = r#"{"keyboards":[{"name":"some-maker-k2","layout":"de","main":false}]}"#;
    let keyboard = main_keyboard(&hyprland("j/devices", other)).unwrap();
    assert_eq!(keyboard.layout, "de");
}

/// A folder with Hyprland's two sockets in it.
struct Sockets {
    folder: PathBuf,
    news: UnixListener,
}

impl Sockets {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("fh-news-{}-{name}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let news = UnixListener::bind(folder.join(".socket2.sock")).unwrap();
        Self { folder, news }
    }

    fn follow(&self) -> (Languages, UnixStream) {
        let languages = Languages::follow(&self.folder.join(".socket.sock"));
        (languages, self.news.accept().unwrap().0)
    }
}

impl Drop for Sockets {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn a_switched_language_is_heard_of() {
    let sockets = Sockets::new("heard");
    let (mut languages, mut hyprland) = sockets.follow();
    assert_eq!(languages.switched(), None);
    let mut say = |news: &str| hyprland.write_all(news.as_bytes()).unwrap();
    say("workspace>>2\nactivelayout>>at-keyboard,Arabic\nwindowtitle>>5\n");
    assert_eq!(languages.switched().as_deref(), Some("Arabic"));
    assert_eq!(languages.switched(), None);
    // What our own keyboard was told, and a line that comes in two parts.
    say("activelayout>>hl-virtual-keyboard-farhand,Arabic\nactivelayout>>at-key");
    assert_eq!(languages.switched(), None);
    say("board,English (US, intl.)\n");
    assert_eq!(languages.switched().as_deref(), Some("English (US, intl.)"));
    // Only the newest counts, and more than one gulp of news is no problem.
    say(&"openwindow>>a long title\n".repeat(1_000));
    say("activelayout>>k,Arabic\nactivelayout>>k,German\n");
    assert_eq!(languages.switched().as_deref(), Some("German"));
}

#[test]
fn news_that_end_are_asked_for_again() {
    let sockets = Sockets::new("again");
    let (mut languages, hyprland) = sockets.follow();
    drop(hyprland);
    assert_eq!(languages.switched(), None);
    assert_eq!(languages.switched(), None, "not at once");
    let answer = r#"{"keyboards":[{"name":"k","active_keymap":"Arabic","main":true}]}"#;
    let questions = hyprland_at(sockets.folder.join(".socket.sock"), "j/devices", answer);
    assert_eq!(questions, languages.questions);
    languages.tried -= AGAIN;
    assert_eq!(languages.switched().as_deref(), Some("Arabic"));
    let (mut hyprland, _) = sockets.news.accept().unwrap();
    hyprland.write_all(b"activelayout>>k,German\n").unwrap();
    assert_eq!(languages.switched().as_deref(), Some("German"));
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
