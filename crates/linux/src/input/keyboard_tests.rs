#![expect(
    clippy::wildcard_enum_match_arm,
    reason = "a test looks for one kind of event among all"
)]

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::sync::Arc;

use farhand_platform::InputSink;
use farhand_proto::{InputEvent, Key, SystemKey};

use super::*;
use crate::input::{LinuxInput, keycodes};
use crate::place::Place;
use crate::testing::{Desk, Seen, desk, desk_opened, need, typed, types};

#[test]
fn every_key_arrives() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    for (name, key) in Key::NAMED {
        let code = keycodes::code(*key).unwrap();
        desk.key(*key, true);
        // A viewer repeats a key that is held down.
        desk.key(*key, true);
        desk.key(*key, false);
        let of_it = |seen: &[Seen]| -> Vec<bool> {
            let keys = seen.iter().filter_map(|event| match event {
                Seen::Key(c, down, _) if *c == code => Some(*down),
                _ => None,
            });
            keys.collect()
        };
        let seen = desk.window.see(|seen| of_it(seen).contains(&false));
        assert_eq!(of_it(&seen), [true, false], "{name}");
    }
    desk.send(InputEvent::System(SystemKey::VolumeUp));
    desk.window
        .see(|seen| matches!(seen.last(), Some(Seen::Key(115, false, _))));
    desk.send(InputEvent::System(SystemKey::Recents));
    assert_eq!(desk.window.seen(), []);
    let unknown = InputEvent::Key {
        key: Key(0x1234),
        down: true,
    };
    assert!(matches!(desk.input.send(&unknown), Err(Error::Failed(_))));
    types(&mut desk, "still works");
}

#[test]
fn modifiers_and_the_number_block_work_as_on_a_real_keyboard() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.key(Key::SHIFT_LEFT, true);
    desk.key(Key::H, true);
    desk.key(Key::H, false);
    desk.key(Key::SHIFT_LEFT, false);
    desk.key(Key::I, true);
    desk.key(Key::I, false);
    desk.key(Key::NUMPAD_7, true);
    let seen = desk.window.see(|seen| typed(seen).len() >= 3);
    assert_eq!(typed(&seen), "Hi7");
    desk.key(Key::CONTROL_LEFT, true);
    desk.key(Key::C, true);
    let control_c = |event: &Seen| matches!(event, Seen::Key(46, true, text) if text == "\u{3}");
    desk.window.see(|seen| seen.iter().any(control_c));
}

#[test]
fn text_in_any_language_arrives_whole() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    let plain = types(&mut desk, "Hello, World! [ok]\n\t1+1=2");
    assert!(!plain.contains(&Seen::Keymap), "no need for another layout");
    types(&mut desk, "مرحبا بالعالم");
    // The same letters again need no new layout.
    let again = types(&mut desk, "بالمرح");
    assert!(!again.contains(&Seen::Keymap), "{again:?}");
    let space = types(&mut desk, " ");
    assert!(!space.contains(&Seen::Keymap), "{space:?}");
    types(&mut desk, "👨‍👩‍👧 ❤️ naïve façade €5\n次");
    let many: String = ('一'..).take(200).collect();
    types(&mut desk, &many);
    // The person's own layout is back with the next key.
    desk.key(Key::A, true);
    desk.key(Key::A, false);
    let seen = desk.window.see(|seen| typed(seen) == "a");
    assert!(seen.contains(&Seen::Keymap));
    types(&mut desk, &"long and plain. ".repeat(200));
}

#[test]
fn a_second_session_finds_the_persons_layout_and_not_a_made_up_one() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    types(&mut desk, "سلام");
    // The desktop still has the first one's Arabic letters.
    let second = desk.sway.desktop().open_input().unwrap();
    drop(std::mem::replace(&mut desk.input, second));
    let seen = types(&mut desk, "plain");
    assert!(seen.contains(&Seen::Key(25, true, "p".into())), "{seen:?}");
}

#[test]
fn text_leaves_held_keys_as_they_are() {
    need!("sway", "swaymsg");
    let mut desk = desk("");
    desk.key(Key::CONTROL_LEFT, true);
    desk.key(Key::W, true);
    let held = |seen: &[Seen]| -> Option<u32> {
        let mut modifiers = seen.iter().filter_map(|event| match event {
            Seen::Modifiers(held, ..) => Some(*held),
            _ => None,
        });
        modifiers.next_back()
    };
    let control = held(&desk.window.see(|seen| held(seen) > Some(0))).unwrap();
    // One with the person's own layout, one without. Neither types control
    // characters, and `w` works although its key is down.
    for text in ["copy", "نسخ", "wow"] {
        desk.window.seen();
        let mut seen = types(&mut desk, text);
        seen.extend(desk.window.seen());
        assert_eq!(held(&seen), Some(control), "{text}: {seen:?}");
        assert!(!seen.iter().any(|s| matches!(s, Seen::Key(17 | 29, ..))));
    }
    desk.key(Key::W, false);
    desk.key(Key::CONTROL_LEFT, false);
    desk.window
        .see(|seen| seen.iter().any(|s| matches!(s, Seen::Key(29, false, _))));
}

#[test]
fn the_persons_language_is_followed_while_it_changes() {
    need!("sway", "swaymsg");
    let mut hyprland = None;
    let mut desk = desk_opened("", |sway, _| {
        let socket = |name| UnixListener::bind(sway.folder.join(name)).unwrap();
        let (questions, news) = (socket(".socket.sock"), socket(".socket2.sock"));
        let answering = std::thread::spawn(move || {
            let (mut stream, _) = questions.accept().unwrap();
            stream.read_exact(&mut [0; 9]).unwrap();
            let answer = r#"{"keyboards":[{"name":"k","layout":"us,ara",
                "active_keymap":"English (US)","main":true}]}"#;
            stream.write_all(answer.as_bytes()).unwrap();
        });
        let place = Place {
            hyprland: Some(sway.folder.join(".socket.sock")),
            ..sway.place.clone()
        };
        let input = LinuxInput::open(&place, Arc::default()).unwrap();
        answering.join().unwrap();
        hyprland = Some(news.accept().unwrap().0);
        input
    });
    let mut hyprland = hyprland.unwrap();
    let mut say = |language: &str| {
        let news = format!("activelayout>>k,{language}\n");
        hyprland.write_all(news.as_bytes()).unwrap();
    };
    let press = |desk: &mut Desk, key| {
        desk.key(key, true);
        desk.key(key, false);
        typed(&desk.window.see(|seen| !typed(seen).is_empty()))
    };
    assert_eq!(press(&mut desk, Key::S), "s");
    say("Arabic");
    assert_eq!(press(&mut desk, Key::S), "س");
    let seen = types(&mut desk, "سلام");
    assert!(!seen.contains(&Seen::Keymap), "{seen:?}");
    // A key comes up in the language it went down in.
    desk.key(Key::SHIFT_LEFT, true);
    say("English (US)");
    desk.key(Key::H, true);
    desk.key(Key::H, false);
    let shifted = typed(&desk.window.see(|seen| !typed(seen).is_empty()));
    assert_eq!(shifted, "أ");
    desk.key(Key::SHIFT_LEFT, false);
    assert_eq!(press(&mut desk, Key::S), "s");
    // Made-up letters are on the keys when the switch comes.
    types(&mut desk, "次");
    say("Arabic");
    assert_eq!(press(&mut desk, Key::S), "س");
    say("A language this keyboard doesn't have");
    assert_eq!(press(&mut desk, Key::S), "س");
}
