use std::sync::mpsc::channel;

use farhand_proto::{DeviceInfo, Platform};

use super::*;
use crate::Settings;
use crate::kind::Kind;

/// A device calls at the very moment its rights are taken. The session has
/// read the old ones and is slow to act on them, and still ends up with what
/// the list says.
#[test]
fn rights_taken_while_a_session_begins_stay_taken() {
    const DEVICE: DeviceId = DeviceId([3; 32]);
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = Store::open(dir.path(), Settings::default(), Kind::Device).unwrap();
    let info = DeviceInfo {
        name: "viewer".into(),
        platform: Platform::Linux,
        app_version: "0".into(),
    };
    store.pair(DEVICE, &info).unwrap();
    let rights = watch::Sender::new(Rights::FIRST);
    let (read, was_read) = channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            follow(&rights, || {
                let old = store.rights(DEVICE);
                read.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(200));
                old
            });
        });
        was_read.recv().unwrap();
        store.set_rights(DEVICE, Rights::NONE).unwrap();
        follow(&rights, || store.rights(DEVICE));
    });
    assert_eq!(*rights.borrow(), Rights::NONE);
}
