use super::*;

fn say(line: &[&str]) -> Result<Command, String> {
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    parse(&args, Path::new("/work"))
}

#[test]
fn nothing_opens_the_window() {
    let open = |background, instead| Command::Open {
        background,
        demo: false,
        instead,
    };
    assert_eq!(say(&[]), Ok(open(false, false)));
    assert_eq!(say(&["--background"]), Ok(open(true, false)));
    assert_eq!(say(&[INSTEAD]), Ok(open(false, true)));
    assert!(!help().contains(INSTEAD));
}

#[test]
fn files_get_their_whole_place() {
    let request = Request::Send {
        device: "Pixel".into(),
        paths: vec!["/work/a b.txt".into(), "/tmp/c".into()],
    };
    assert_eq!(
        say(&["send", "Pixel", "a b.txt", "/tmp/c"]),
        Ok(Command::Ask(request))
    );
    assert!(say(&["send", "Pixel"]).is_err());
    assert!(say(&["send"]).is_err());
}

#[test]
fn the_rest_is_understood_or_refused() {
    assert_eq!(say(&["stop"]), Ok(Command::Ask(Request::Stop)));
    assert_eq!(say(&["status"]), Ok(Command::Ask(Request::Status)));
    assert_eq!(say(&["quit"]), Ok(Command::Ask(Request::Quit)));
    assert_eq!(say(&["--help"]), Ok(Command::Help));
    assert_eq!(say(&["ids"]), Ok(Command::Ask(Request::Ids)));
    let desk = String::from("Desk");
    let wake = Request::Wake {
        device: desk.clone(),
    };
    assert_eq!(say(&["wake", "Desk"]), Ok(Command::Ask(wake)));
    let connect = Request::Connect { device: desk };
    assert_eq!(say(&["connect", "Desk"]), Ok(Command::Ask(connect)));
    assert!(say(&["wake"]).is_err());
    assert!(say(&["connect"]).is_err());
    assert!(say(&["connect", "my", "phone"]).is_err());
    assert!(say(&["--wrong"]).unwrap_err().contains("--wrong"));
}

#[cfg(target_os = "linux")]
#[test]
fn the_helper_is_there_and_not_in_the_help() {
    assert_eq!(say(&[MIND_SCREEN]), Ok(Command::MindScreen));
    assert!(!help().contains(MIND_SCREEN));
    assert_eq!(say(&[HOLD_DARK]), Ok(Command::HoldDark));
    assert!(!help().contains(HOLD_DARK));
}
