use super::*;

fn say(line: &[&str]) -> Result<Command, String> {
    let args: Vec<OsString> = line.iter().map(OsString::from).collect();
    parse(&args, Path::new("/work"))
}

#[test]
fn nothing_opens_the_window() {
    let open = |background| Command::Open {
        background,
        demo: false,
    };
    assert_eq!(say(&[]), Ok(open(false)));
    assert_eq!(say(&["--background"]), Ok(open(true)));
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
    assert!(say(&["connect"]).is_err());
    assert!(say(&["connect", "my", "phone"]).is_err());
    assert!(say(&["--wrong"]).unwrap_err().contains("--wrong"));
    assert!(HELP.contains(HYPRLAND_STOP));
}
