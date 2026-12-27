use std::path::PathBuf;

use farhand_platform::Place;
use farhand_proto::Rights;

use super::log::eventually;
use super::setup::{Device, pair};
use super::transfers::downloads;
use crate::util::lock;
use crate::{Direction, Error, Event, Folder, TransferState};

/// Files on the host, and the right to see them.
fn open(host: &Device, viewer: &Device) -> PathBuf {
    let home = host.dir.path().join("home");
    std::fs::create_dir_all(home.join("photos")).unwrap();
    std::fs::write(home.join("photos/a.jpg"), "sun").unwrap();
    std::fs::write(home.join("b.txt"), "text").unwrap();
    *lock(&host.system.places) = vec![Place {
        name: "Home".into(),
        path: home.clone(),
    }];
    host.node.set_rights(viewer.id(), Rights::ALL).unwrap();
    home
}

fn path_of(folder: &Folder, name: &str) -> String {
    let entry = folder.entries.iter().find(|entry| entry.name == name);
    entry.unwrap().path.clone()
}

fn saved(device: &Device, count: usize) -> Vec<PathBuf> {
    device.events.until(|events| {
        let places: Vec<PathBuf> = events
            .iter()
            .filter_map(|event| match event {
                Event::Transfer(status) if status.direction == Direction::Receiving => {
                    match &status.state {
                        TransferState::Done(Some(place)) => Some(place.clone()),
                        _ => None,
                    }
                }
                _ => None,
            })
            .collect();
        (places.len() == count).then_some(places)
    })
}

fn notices(device: &Device) -> usize {
    let events = device.events.all();
    let is_one = |event: &&Event| matches!(event, Event::Notice(_));
    events.iter().filter(is_one).count()
}

#[test]
fn a_folder_is_looked_through_and_fetched_without_a_picture() {
    let (host, viewer) = pair();
    open(&host, &viewer);
    let folder = downloads(&viewer);
    let browser = viewer.node.browse(host.id()).unwrap();
    let start = browser.list("").unwrap();
    assert_eq!(start.parent, None);
    let home = browser.list(&path_of(&start, "Home")).unwrap();
    let names: Vec<&str> = home.entries.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["photos", "b.txt"]);
    let wanted = vec![path_of(&home, "photos"), path_of(&home, "b.txt")];
    assert_eq!(browser.fetch(wanted).unwrap(), 2);
    // They come also when the window closes at once.
    drop(browser);
    let mut places = saved(&viewer, 2);
    places.sort();
    assert_eq!(places, [folder.join("b.txt"), folder.join("photos/a.jpg")]);
    assert_eq!(std::fs::read(&places[1]).unwrap(), b"sun");
    assert_eq!(notices(&host), 1, "the one who is looked at knows");
    eventually(|| host.node.sessions().is_empty() && viewer.node.sessions().is_empty());
}

#[test]
fn it_takes_a_right_that_nobody_has_by_pairing() {
    let (host, viewer) = pair();
    let given = || host.node.devices()[0].rights;
    assert_eq!(given(), Rights::FIRST);
    let home = open(&host, &viewer);
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    let browser = viewer.node.browse(host.id()).unwrap();
    assert!(matches!(browser.list(""), Err(Error::Refused(_))));
    let path = home.join("b.txt").to_str().unwrap().to_owned();
    downloads(&viewer);
    let fetched = browser.fetch(vec![path.clone()]);
    assert!(matches!(fetched, Err(Error::Refused(_))));
    assert_eq!(notices(&host), 0);

    // Whoever has a hand on the host can't give it to themselves.
    let given = host.node.set_rights(viewer.id(), Rights::ALL);
    assert!(matches!(given, Err(Error::Controlled)));
    // The one that asked is still there, and holds nothing that keeps a
    // person from allowing it.
    eventually(|| host.node.sessions().is_empty());
    host.wait_alone();
    host.node.set_rights(viewer.id(), Rights::ALL).unwrap();
    assert_eq!(browser.list("").unwrap().entries.len(), 1);
    // Taking it away counts at once, on the connection that is open.
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    assert!(browser.list("").is_err());
}

#[test]
fn what_is_missing_is_said_at_the_end_that_asked() {
    let (host, viewer) = pair();
    let home = open(&host, &viewer);
    let path = home.join("b.txt").to_str().unwrap().to_owned();
    let browser = viewer.node.browse(host.id()).unwrap();
    let error = browser.fetch(vec![path.clone()]).unwrap_err();
    assert!(error.to_string().contains("folder for received files"));
    downloads(&viewer);
    let rights = Rights {
        files: false,
        ..Rights::ALL
    };
    viewer.node.set_rights(host.id(), rights).unwrap();
    let error = browser.fetch(vec![path]).unwrap_err();
    assert!(error.to_string().contains("may not send files here"));

    lock(&host.system.places).clear();
    let error = browser.list("").unwrap_err().to_string();
    assert!(error.contains("Allow all files first."), "{error}");
    let own = host.dir.path().join("data").to_str().unwrap().to_owned();
    assert!(browser.list(&own).is_err());
    let stranger = farhand_proto::DeviceId([9; 32]);
    assert!(matches!(
        viewer.node.browse(stranger),
        Err(Error::NotPaired)
    ));
}

#[test]
fn a_file_on_its_way_stops_with_the_right_and_one_that_was_sent_does_not() {
    let (host, viewer) = pair();
    let home = open(&host, &viewer);
    let big = home.join("big");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(3 << 30)
        .unwrap();
    downloads(&viewer);
    let browser = viewer.node.browse(host.id()).unwrap();
    let path = big.to_str().unwrap().to_owned();
    assert_eq!(browser.fetch(vec![path]).unwrap(), 1);
    host.node.set_rights(viewer.id(), Rights::FIRST).unwrap();
    let ended = |device: &Device, name: &str| {
        device.events.wait(|event| match event {
            Event::Transfer(status)
                if status.name == name && status.state != TransferState::Running =>
            {
                Some(status.state.clone())
            }
            _ => None,
        })
    };
    let TransferState::Failed(reason) = ended(&host, "big") else {
        panic!("it went through")
    };
    assert!(reason.contains("may not take files"), "{reason}");
    host.node
        .send_files(viewer.id(), vec![home.join("b.txt")])
        .unwrap();
    assert_eq!(ended(&host, "b.txt"), TransferState::Done(None));
}

/// One folder that can't be read is no reason to connect anew, which would
/// ask and tell the person there again.
#[cfg(unix)]
#[test]
fn a_folder_that_does_not_open_leaves_the_connection() {
    let (host, viewer) = pair();
    let home = open(&host, &viewer);
    let browser = viewer.node.browse(host.id()).unwrap();
    let home = home.to_str().unwrap();
    for _ in 0..5 {
        assert!(browser.list(&format!("{home}/nothing")).is_err());
        assert_eq!(browser.list(home).unwrap().entries.len(), 2);
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    assert_eq!(notices(&host), 1);
}
