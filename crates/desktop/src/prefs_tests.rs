use super::*;

/// A folder that goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("farhand-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn prefs_come_back_and_older_files_get_defaults() {
    let folder = Folder::new("prefs");
    let store = Store::new(&folder.0);
    assert_eq!(store.load(), (Prefs::default(), None));
    let prefs = Prefs {
        theme: Theme::Dark,
        viewer_size: Size::Up1080,
        ..Prefs::default()
    };
    store.save(&prefs).unwrap();
    assert_eq!(store.load(), (prefs, None));
    fs::write(folder.0.join("desktop.json"), r#"{"theme":"light"}"#).unwrap();
    let (old, trouble) = store.load();
    assert_eq!(
        (old.theme, old.keep_running, trouble),
        (Theme::Light, true, None)
    );
}

#[test]
fn a_broken_file_is_said_and_kept() {
    let folder = Folder::new("broken");
    let store = Store::new(&folder.0);
    let path = folder.0.join("desktop.json");
    fs::write(&path, "{").unwrap();
    let (prefs, trouble) = store.load();
    assert_eq!(prefs, Prefs::default());
    assert!(trouble.unwrap().contains("desktop.json"));
    assert_eq!(fs::read_to_string(path).unwrap(), "{");
}

#[test]
fn a_size_follows_the_shape_of_the_screen() {
    assert_eq!(Size::Up1080.fit(2560, 1440), Some((1920, 1080)));
    assert_eq!(Size::Up1080.fit(1080, 2340), Some((1080, 1920)));
    assert_eq!(Size::Full.fit(1, 1), None);
}

/// The settings hold for what this PC sends too. A phone that is looked at
/// with little data mustn't make this PC send little.
#[test]
fn what_is_picked_in_a_viewer_is_for_viewers_only() {
    let mut settings = Settings::default();
    let mut prefs = Prefs::default();
    let mut wants = Wants {
        quality: prefs.quality(&settings),
        sound: false,
        stats: true,
        grab: true,
        pointer: true,
    };
    wants.quality.fps = 30;
    prefs.remember(&wants, &settings);
    assert!(prefs.viewer_stats && !prefs.viewer_sound);

    // The one that wasn't picked still follows the settings.
    settings.max_fps = 120;
    settings.max_kbps = 80_000;
    let next = prefs.quality(&settings);
    assert_eq!((next.fps, next.kbps), (30, 80_000));

    // Less than the least that this PC sends is a choice too.
    wants.quality.kbps = 1;
    prefs.remember(&wants, &settings);
    assert_eq!(prefs.quality(&settings).kbps, 1);
}
