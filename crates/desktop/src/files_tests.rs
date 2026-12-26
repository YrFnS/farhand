use super::*;

#[test]
fn what_would_run_is_not_opened() {
    for name in ["holiday.jpg", "notes.txt", "Bericht 2026.PDF"] {
        assert!(may_open(Path::new(name)), "{name}");
    }
    let runs = if cfg!(windows) {
        ["setup.exe", "a.BAT", "b.lnk", "no-kind"]
    } else {
        ["a.desktop", "b.AppImage", "c.sh", "no-kind"]
    };
    for name in runs {
        assert!(!may_open(Path::new(name)), "{name}");
    }
}
