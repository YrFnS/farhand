use super::*;

#[test]
fn the_defaults_are_good() {
    Settings::default().check().unwrap();
}

#[test]
fn nonsense_is_refused() {
    let bad: [fn(&mut Settings); 13] = [
        |s| s.device_name = " ".into(),
        |s| s.device_name = "x".repeat(65),
        |s| s.pairing_seconds = 0,
        |s| s.approval_seconds = 100_000,
        |s| s.frames_in_flight = 0,
        |s| s.min_kbps = s.max_kbps + 1,
        |s| s.codecs.clear(),
        |s| s.relay = RelayMode::Own(vec![]),
        |s| s.relay = RelayMode::Own(vec!["relay".into()]),
        |s| s.relay = RelayMode::Own(vec!["relay.example.org:443".into()]),
        |s| s.relay = RelayMode::Own(vec!["https://me:secret@relay.example.org".into()]),
        |s| s.relay = RelayMode::Own(vec!["https://relay.example.org/?token=x".into()]),
        |s| s.relay = RelayMode::Own(vec!["https://relay.example.org".into(); 5]),
    ];
    for (at, change) in bad.iter().enumerate() {
        let mut settings = Settings::default();
        change(&mut settings);
        assert!(settings.check().is_err(), "number {at} was accepted");
    }
    let own = Settings {
        relay: RelayMode::Own(vec!["https://relay.example.org".into()]),
        ..Settings::default()
    };
    own.check().unwrap();
}
