use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use farhand_proto::{EndReason, Rights};

use super::log::{PATIENCE, eventually};
use super::setup::{Device, View, pair};
use crate::transfers::STREAMS;
use crate::{Direction, Error, Event, Role, TransferId, TransferState, TransferStatus};

fn file(device: &Device, name: &str, bytes: usize) -> PathBuf {
    let path = device.dir.path().join(name);
    std::fs::write(&path, vec![b'f'; bytes]).unwrap();
    path
}

pub(super) fn downloads(device: &Device) -> PathBuf {
    let folder = device.dir.path().join("downloads");
    std::fs::create_dir_all(&folder).unwrap();
    device.change(|settings| settings.download_dir.clone_from(&folder));
    folder
}

fn last(device: &Device, find: impl Fn(&TransferStatus) -> bool) -> TransferStatus {
    device.events.wait(|event| match event {
        Event::Transfer(status) if status.state != TransferState::Running && find(status) => {
            Some(status.clone())
        }
        _ => None,
    })
}

fn result(device: &Device, id: TransferId) -> TransferState {
    last(device, |status| status.id == id).state
}

#[test]
fn files_go_without_a_session_and_the_connection_goes_after_them() {
    let (host, viewer) = pair();
    let folder = downloads(&host);
    let paths: Vec<PathBuf> = (0..8)
        .map(|number| file(&viewer, &format!("{number}.txt"), 100_000 + number))
        .collect();
    let ids = viewer.node.send_files(host.id(), paths).unwrap();
    assert_eq!(ids.len(), 8);
    for (number, id) in ids.iter().enumerate() {
        let sent = last(&viewer, |status| status.id == *id);
        assert_eq!(sent.state, TransferState::Done(None));
        assert_eq!((sent.done, sent.direction), (sent.size, Direction::Sending));
        let name = format!("{number}.txt");
        let got = last(&host, |status| status.name == name);
        assert_eq!(got.state, TransferState::Done(Some(folder.join(&name))));
        assert_eq!(got.size, 100_000 + number as u64);
        assert_eq!(
            std::fs::read(folder.join(name)).unwrap().len(),
            100_000 + number
        );
    }
    host.wait_started(Role::Host);
    assert_eq!(host.wait_ended(), EndReason::Closed);
}

#[test]
fn an_open_session_carries_files_both_ways() {
    let (host, viewer) = pair();
    let (_looking, _view) = viewer.look_at(&host);
    host.wait_started(Role::Host);
    let (on_host, on_viewer) = (downloads(&host), downloads(&viewer));
    let up = file(&viewer, "up", 10);
    let down = file(&host, "down", 20);
    let up = viewer.node.send_files(host.id(), vec![up]).unwrap()[0];
    let down = host.node.send_files(viewer.id(), vec![down]).unwrap()[0];
    assert_eq!(result(&viewer, up), TransferState::Done(None));
    assert_eq!(result(&host, down), TransferState::Done(None));
    assert!(on_host.join("up").exists() && on_viewer.join("down").exists());
    assert_eq!(host.node.sessions().len(), 1);
}

#[test]
fn an_app_that_is_welcome_can_send_over_that_session() {
    let (host, viewer) = pair();
    let id = host.id();
    for _ in 0..20 {
        let (tell, told) = mpsc::channel();
        let shared = Arc::downgrade(viewer.node.shared());
        let view = View::new();
        let act = Box::new(move || {
            let open = shared.upgrade().and_then(|it| it.sessions.open_with(id));
            tell.send(open.is_some()).unwrap();
        });
        assert!(view.on_welcome.set(act).is_ok());
        let looking = viewer.node.connect(id, Arc::new(view)).unwrap();
        assert!(told.recv_timeout(PATIENCE).unwrap());
        drop(looking);
        eventually(|| viewer.node.sessions().is_empty() && host.node.sessions().is_empty());
    }
}

#[test]
fn the_right_is_the_receiver_s() {
    let (host, viewer) = pair();
    let folder = downloads(&host);
    let rights = Rights {
        files: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), rights).unwrap();
    let path = file(&viewer, "a", 10);
    let id = viewer.node.send_files(host.id(), vec![path]).unwrap()[0];
    assert!(matches!(result(&viewer, id), TransferState::Failed(_)));
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    assert!(!host.events.has(|event| matches!(event, Event::Transfer(_))));

    let stranger = farhand_proto::DeviceId([9; 32]);
    let result = viewer.node.send_files(stranger, vec![]);
    assert!(matches!(result, Err(Error::NotPaired)));
}

#[test]
fn a_device_that_isn_t_there_fails_every_file() {
    let (host, viewer) = pair();
    let id = host.id();
    drop(host);
    let paths = vec![file(&viewer, "a", 10), file(&viewer, "b", 10)];
    let ids = viewer.node.send_files(id, paths).unwrap();
    for id in ids {
        let TransferState::Failed(reason) = result(&viewer, id) else {
            panic!("it was sent")
        };
        assert!(reason.contains("can't be reached"), "{reason}");
    }
}

#[test]
fn cancelling_works_in_line_and_under_way() {
    let (host, viewer) = pair();
    downloads(&host);
    // The host asks first, so the files have to wait in line.
    let rights = Rights {
        unattended: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), rights).unwrap();
    let paths = vec![file(&viewer, "a", 10), file(&viewer, "b", 10)];
    let ids = viewer.node.send_files(host.id(), paths).unwrap();
    host.events
        .wait(|event| matches!(event, Event::Approval { .. }).then_some(()));
    for id in ids.iter().rev() {
        viewer.node.cancel_transfer(*id);
    }
    for id in &ids {
        assert_eq!(
            result(&viewer, *id),
            TransferState::Failed("Cancelled.".into())
        );
    }
    eventually(|| viewer.node.shared().sessions.all().is_empty());
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();

    let big = file(&viewer, "big", 60 << 20);
    let id = viewer.node.send_files(host.id(), vec![big]).unwrap()[0];
    let receiving = host.events.wait(|event| match event {
        Event::Transfer(status) if status.name == "big" => Some(status.id),
        _ => None,
    });
    host.node.cancel_transfer(receiving);
    assert_eq!(
        result(&host, receiving),
        TransferState::Failed("Cancelled.".into())
    );
    assert!(matches!(result(&viewer, id), TransferState::Failed(_)));
    assert!(!host.dir.path().join("downloads/big").exists());
}

#[test]
fn taking_the_right_away_stops_a_file_and_so_does_the_stop_key() {
    let (host, viewer) = pair();
    let folder = downloads(&host);
    let big = file(&viewer, "big", 60 << 20);
    let small = file(&viewer, "small", 10);
    let running = |device: &Device| {
        device.events.wait(|event| {
            let is = matches!(event, Event::Transfer(status) if status.name == "big");
            is.then_some(())
        });
    };
    let id = viewer
        .node
        .send_files(host.id(), vec![big.clone()])
        .unwrap()[0];
    running(&host);
    let rights = Rights {
        files: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), rights).unwrap();
    assert!(matches!(result(&viewer, id), TransferState::Failed(_)));
    last(&host, |status| status.name == "big");
    host.wait_ended();

    // After the stop key the rest doesn't come over a new connection.
    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    host.events.clear();
    let mut paths = vec![big; 4];
    paths.push(small);
    let ids = viewer.node.send_files(host.id(), paths).unwrap();
    running(&host);
    host.node.stop_all();
    for id in ids {
        assert!(matches!(result(&viewer, id), TransferState::Failed(_)));
    }
    assert!(!folder.join("big").exists() && !folder.join("small").exists());
    assert!(host.node.sessions().is_empty());
}

#[test]
fn no_folder_no_files() {
    let (host, viewer) = pair();
    let path = file(&viewer, "a", 10);
    let id = viewer.node.send_files(host.id(), vec![path]).unwrap()[0];
    assert!(matches!(result(&viewer, id), TransferState::Failed(_)));
    host.events.wait(|event| {
        matches!(event, Event::Notice(text) if text.contains("folder")).then_some(())
    });
}

/// The file that waits for a place while the connection goes is sent over a
/// new one, as those after it are.
#[test]
fn a_file_in_line_outlives_the_connection() {
    let (host, viewer) = pair();
    let folder = downloads(&host);
    let (looking, _view) = viewer.look_at(&host);
    let big = file(&viewer, "big", 60 << 20);
    let mut paths = vec![big; STREAMS as usize];
    paths.push(file(&viewer, "small", 10));
    let ids = viewer.node.send_files(host.id(), paths).unwrap();
    host.events.wait(|event| {
        let is = matches!(event, Event::Transfer(status) if status.name == "big");
        is.then_some(())
    });
    drop(looking);
    assert!(matches!(
        result(&viewer, ids[ids.len() - 1]),
        TransferState::Done(_)
    ));
    assert!(folder.join("small").exists());
}
