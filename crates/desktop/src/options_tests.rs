use super::*;

#[test]
fn a_page_that_nobody_touched_changes_nothing() {
    let settings = Settings {
        device_name: "Desk".into(),
        relay: RelayMode::Own(vec!["https://a.example".into(), "https://b.example".into()]),
        // Finer than the page can show.
        max_kbps: 12_345,
        clipboard_max_bytes: 1_500_000,
        codecs: vec![Codec::H264, Codec::Hevc],
        download_dir: "/home/me/Downloads".into(),
        ..Settings::default()
    };
    let prefs = Prefs {
        theme: Theme::Dark,
        language: Language::Arabic,
        as_administrator: true,
        lid_closed: false,
        viewer_size: Size::Up720,
        viewer_fps: Some(30),
        viewer_kbps: Some(5_000),
        ..Prefs::default()
    };
    let page = to_page(&settings, &prefs, true);
    assert_eq!(from_page(&page, &settings, &prefs), (settings, prefs));
}

#[test]
fn own_relays_count_once_there_is_one() {
    let (settings, prefs) = (Settings::default(), Prefs::default());
    let mut page = to_page(&settings, &prefs, false);
    page.relay = 2;
    assert_eq!(from_page(&page, &settings, &prefs).0.relay, RelayMode::Off);
    page.own_relays = " https://a.example  https://b.example ".into();
    let own = RelayMode::Own(vec!["https://a.example".into(), "https://b.example".into()]);
    assert_eq!(from_page(&page, &settings, &prefs).0.relay, own);
}

#[test]
fn what_is_changed_on_the_page_arrives() {
    let (settings, prefs) = (Settings::default(), Prefs::default());
    let mut page = to_page(&settings, &prefs, false);
    assert!(!page.as_administrator);
    page.max_mbps = 80;
    page.codec = 1;
    page.unattended = false;
    page.device_name = "  Laptop ".into();
    page.theme = 1;
    let (new, new_prefs) = from_page(&page, &settings, &prefs);
    assert_eq!(new.max_kbps, 80_000);
    assert_eq!(new.codecs[0], Codec::H264);
    assert!(!new.new_device_rights.unattended && new.new_device_rights.view);
    assert_eq!(new.device_name, "Laptop");
    assert_eq!(new_prefs.theme, Theme::Light);
}
