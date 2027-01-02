use farhand_proto::Platform;

use super::*;

const ID: DeviceId = DeviceId([7; 32]);

fn info(name: &str) -> DeviceInfo {
    DeviceInfo {
        name: name.into(),
        platform: Platform::Linux,
        app_version: "1".into(),
    }
}

fn open(dir: &Path) -> (Store, Vec<String>) {
    Store::open(dir, Settings::default(), Kind::Device).unwrap()
}

#[test]
fn everything_is_there_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (store, notices) = open(dir.path());
    assert!(notices.is_empty());
    store.pair(ID, &info("desk")).unwrap();
    store.rename(ID, "Desk PC").unwrap();
    store.set_rights(ID, Rights::NONE).unwrap();
    store
        .seen(ID, &["100.64.0.1:47800".parse().unwrap()])
        .unwrap();
    let changed = Settings {
        max_fps: 30,
        ..Settings::default()
    };
    store.set_settings(changed.clone()).unwrap();
    let devices = store.devices();

    let (store, notices) = open(dir.path());
    assert!(notices.is_empty());
    assert_eq!(store.settings(), changed);
    assert_eq!(store.devices(), devices);
    assert_eq!(devices[0].name, "Desk PC");
    assert_eq!(devices[0].addresses, ["100.64.0.1:47800"]);
}

#[test]
fn damaged_files_are_reported_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = open(dir.path());
    store.pair(ID, &info("desk")).unwrap();
    std::fs::write(dir.path().join("devices.json"), "[{").unwrap();
    std::fs::write(dir.path().join("settings.json"), "{\"no_such\": 1}").unwrap();

    let (store, notices) = open(dir.path());
    assert_eq!(notices.len(), 2);
    assert!(store.devices().is_empty());
    assert_eq!(store.settings(), Settings::default());
    let aside = dir.path().join("devices.json.damaged-1");
    assert_eq!(std::fs::read(aside).unwrap(), b"[{");
}

#[test]
fn a_settings_file_that_breaks_a_rule_is_damaged_too() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.json"),
        "{\"frames_in_flight\": 0}",
    )
    .unwrap();
    let (store, notices) = open(dir.path());
    assert_eq!(notices.len(), 1);
    assert_eq!(store.settings(), Settings::default());
}

#[test]
fn pairing_again_never_widens_rights() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = open(dir.path());
    assert_eq!(store.pair(ID, &info("desk")).unwrap().rights, Rights::FIRST);
    store.set_rights(ID, Rights::NONE).unwrap();
    let again = store.pair(ID, &info("other")).unwrap();
    assert_eq!((again.rights, again.name.as_str()), (Rights::NONE, "desk"));
    assert_eq!(store.devices().len(), 1);

    store.unpair(ID).unwrap();
    assert_eq!(store.rights(ID), Rights::NONE);
    assert!(matches!(store.unpair(ID), Err(Error::NotPaired)));
}

#[test]
fn addresses_are_the_newest_few() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = open(dir.path());
    store.pair(ID, &info("desk")).unwrap();
    for host in 1..=20 {
        let address = format!("10.0.0.{host}:1").parse().unwrap();
        store.seen(ID, &[address]).unwrap();
    }
    store.seen(ID, &["10.0.0.18:1".parse().unwrap()]).unwrap();
    let addresses = store.device(ID).unwrap().addresses;
    assert_eq!(addresses.len(), MAX_ADDRESSES);
    assert_eq!(
        addresses[..3],
        ["10.0.0.18:1", "10.0.0.20:1", "10.0.0.19:1"]
    );
}

/// A device may have filled the disk itself. Its owner has to be able to
/// throw it out all the same.
#[test]
fn trust_is_taken_away_also_when_the_disk_takes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = open(dir.path());
    let other = DeviceId([8; 32]);
    store.pair(ID, &info("desk")).unwrap();
    store.pair(other, &info("phone")).unwrap();
    let watching = Rights {
        view: true,
        ..Rights::NONE
    };
    store.set_rights(other, watching).unwrap();
    // A folder in the way, so that nothing can be written.
    let blocked = dir.path().join("devices.json.new");
    std::fs::create_dir(&blocked).unwrap();

    let without_view = Rights {
        view: false,
        ..Rights::FIRST
    };
    assert!(store.set_rights(other, without_view).is_err());
    assert_eq!(store.rights(other), Rights::NONE);
    assert!(store.unpair(ID).is_err());
    assert_eq!(store.device(ID), None);

    // It is saved as soon as that works again.
    std::fs::remove_dir(&blocked).unwrap();
    drop(store);
    let (store, _) = open(dir.path());
    assert_eq!(store.device(ID), None);
    assert_eq!(store.rights(other), Rights::NONE);
}

/// The power may fail before farhand ends, so whoever makes room and tries
/// again has to get it onto the disk.
#[test]
fn a_removal_that_was_not_saved_is_saved_by_trying_again() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = open(dir.path());
    store.pair(ID, &info("desk")).unwrap();
    let blocked = dir.path().join("devices.json.new");
    std::fs::create_dir(&blocked).unwrap();
    assert!(store.unpair(ID).is_err());
    assert!(matches!(store.unpair(ID), Err(Error::Storage { .. })));
    std::fs::remove_dir(&blocked).unwrap();
    store.unpair(ID).unwrap();
    let list = std::fs::read(dir.path().join("devices.json")).unwrap();
    assert_eq!(list, b"[]\n");
    assert!(matches!(store.unpair(ID), Err(Error::NotPaired)));
}
