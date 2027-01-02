//! A PC that nobody has signed in to: who gets in, and what there is to do.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use farhand_proto::{
    ALPN_KNOCK, ALPN_PAIR, ALPN_SESSION, ClipboardContent, DeviceId, DeviceInfo, EndReason,
    FileAnswer, InputEvent, Key, Platform, Rights, StreamKind,
};

use super::fake::{Done, FakeSystem};
use super::log::{Log, PATIENCE, eventually};
use super::raw::{Caller, listens_at};
use super::setup::{Device, Seen, Tell, View, join, request, settings};
use crate::pairing::link::PairingLink;
use crate::wire::{COPY_REFUSED, Close, open_uni, read_message, write_message};
use crate::{Door, Error, Event, NodeConfig, Settings, Viewer, knock};

const AT_THE_DOOR: Rights = Rights {
    view: true,
    control: true,
    clipboard: false,
    files: false,
    unattended: true,
    browse: false,
};

struct Pc {
    door: Door,
    events: Arc<Log<Event>>,
    system: Arc<FakeSystem>,
}

impl Pc {
    fn at(dir: &Path) -> Self {
        let (events, system) = (Arc::new(Log::new()), Arc::new(FakeSystem::new()));
        let door = Door::start(NodeConfig {
            data_dir: dir.into(),
            platform: Platform::Windows,
            app_version: "test".into(),
            // A door keeps to itself, whatever these say.
            first_settings: Settings {
                discoverable: true,
                new_device_rights: Rights::ALL,
                ..settings("the PC")
            },
            backend: Arc::clone(&system) as _,
            events: Arc::new(Tell(Arc::clone(&events))),
        });
        Self {
            door: door.unwrap(),
            events,
            system,
        }
    }

    /// The device was told of the door, as one that is paired with the PC is.
    fn is_known_to(&self, device: &Device) {
        let store = &device.node.shared().store;
        let info = DeviceInfo {
            name: "the PC's door".into(),
            platform: Platform::Windows,
            app_version: "test".into(),
        };
        store.pair(self.door.id(), &info).unwrap();
        let addresses = listens_at(self.door.shared());
        store.seen(self.door.id(), &addresses).unwrap();
    }

    fn allows(&self, device: &Device) {
        self.is_known_to(device);
        let name = &device.node.settings().device_name;
        self.door.allow(device.id(), name, Platform::Linux).unwrap();
    }

    fn look(&self, device: &Device) -> (Viewer, Arc<View>) {
        let view = Arc::new(View::new());
        let looking = device.node.connect(self.door.id(), view.clone()).unwrap();
        (looking, view)
    }

    fn is_shut_to(&self, device: &Device) {
        let (_looking, view) = self.look(device);
        assert_eq!(view.wait_ended(), EndReason::Unpaired);
        assert_eq!(view.log.all(), [Seen::Ended(EndReason::Unpaired)]);
    }

    /// Nobody got further than the handshake, and nobody here was bothered.
    fn was_left_alone(&self) {
        assert!(self.door.sessions().is_empty());
        assert_eq!(self.events.all(), []);
        assert_eq!(self.system.log.all(), []);
    }

    fn wait_alone(&self) {
        let shared = self.door.shared();
        eventually(|| !shared.guard.hands(&shared.sessions));
    }
}

fn welcome(view: &View) -> Rights {
    view.log.wait(|seen| match seen {
        Seen::Welcome(_, rights, _) => Some(*rights),
        Seen::Ended(reason) => panic!("it ended: {reason:?}"),
        _ => None,
    })
}

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn an_allowed_device_looks_and_controls_and_nobody_is_asked() {
    let (dir, viewer) = (folder(), Device::new("viewer"));
    let pc = Pc::at(dir.path());
    pc.allows(&viewer);
    let (looking, view) = pc.look(&viewer);
    assert_eq!(welcome(&view), AT_THE_DOOR);
    looking.start_video(request()).unwrap();
    view.wait_pictures(3);
    looking.input(InputEvent::Text("1234".into()));
    eventually(|| pc.system.inputs() == [InputEvent::Text("1234".into())]);
    assert_eq!(pc.door.sessions()[0].name, "viewer");

    pc.door.stop_all();
    assert_eq!(view.wait_ended(), EndReason::Stopped);
    eventually(|| pc.door.sessions().is_empty());
    let asked = |event: &Event| matches!(event, Event::Approval { .. } | Event::Notice(_));
    assert!(!pc.events.has(asked), "{:?}", pc.events.all());
}

#[test]
fn a_stranger_gets_no_further_than_the_handshake() {
    let dir = folder();
    let pc = Pc::at(dir.path());
    let stranger = Caller::of([7; 32], pc.door.shared());
    stranger.block_on(async {
        for alpn in [ALPN_SESSION, ALPN_KNOCK] {
            let conn = stranger.call(alpn).await;
            let closed = tokio::time::timeout(PATIENCE, conn.closed()).await.unwrap();
            assert_eq!(Close::of(&closed), Some(Close::End(EndReason::Unpaired)));
        }
    });
    pc.was_left_alone();
}

/// The person's farhand and the door are two devices, and trust in one is
/// none in the other.
#[test]
fn a_device_that_is_paired_with_the_pc_is_not_let_in_by_that() {
    let (host, viewer) = (Device::new("host"), Device::new("viewer"));
    join(&host, &viewer);
    let dir = folder();
    let pc = Pc::at(dir.path());
    assert_ne!(pc.door.id(), host.id());
    pc.is_known_to(&viewer);
    pc.is_shut_to(&viewer);
    pc.was_left_alone();
    viewer.look_at(&host);

    // Not even a door that was given the person's own folder takes that list
    // for its own.
    let Device { node, dir, .. } = host;
    drop(node);
    let pc = Pc::at(&dir.path().join("data"));
    assert_eq!(pc.door.allowed(), []);
    pc.is_known_to(&viewer);
    pc.is_shut_to(&viewer);
    pc.was_left_alone();
}

#[test]
fn nobody_pairs_with_a_door() {
    let (dir, device) = (folder(), Device::new("device"));
    let pc = Pc::at(dir.path());
    pc.allows(&device);
    pc.events
        .wait(|event| (*event == Event::DevicesChanged).then_some(()));
    pc.events.clear();
    for key in [[7; 32], [8; 32]] {
        let caller = Caller::of(key, pc.door.shared());
        assert!(caller.block_on(caller.try_call(ALPN_PAIR)).is_none());
    }
    // Someone made up a QR code for it.
    let link = PairingLink {
        id: pc.door.id(),
        secret: [1; 16],
        addresses: listens_at(pc.door.shared()),
        relay: None,
    };
    for device in [&device, &Device::new("stranger")] {
        device.node.pair_with_link(&link.format()).unwrap();
        device
            .events
            .wait(|event| matches!(event, Event::PairingFailed(_)).then_some(()));
    }
    assert_eq!(pc.door.allowed().len(), 1);
    pc.was_left_alone();
}

#[test]
fn a_device_that_is_taken_off_the_list_is_out_at_once() {
    let (dir, viewer) = (folder(), Device::new("viewer"));
    let pc = Pc::at(dir.path());
    pc.allows(&viewer);
    let (looking, view) = pc.look(&viewer);
    welcome(&view);
    looking.start_video(request()).unwrap();
    view.wait_pictures(1);
    let down = InputEvent::Key {
        key: Key::A,
        down: true,
    };
    looking.input(down.clone());
    eventually(|| pc.system.inputs() == [down.clone()]);

    pc.door.disallow(viewer.id()).unwrap();
    assert_eq!(view.wait_ended(), EndReason::Unpaired);
    for done in [Done::Released, Done::VideoClosed] {
        pc.system.log.wait(|seen| (*seen == done).then_some(()));
    }
    eventually(|| pc.door.sessions().is_empty());
    assert_eq!(pc.door.allowed(), []);
    looking.input(down.clone());
    pc.is_shut_to(&viewer);
    assert_eq!(pc.system.inputs(), [down]);
    let again = pc.door.disallow(viewer.id());
    assert!(matches!(again, Err(Error::NotPaired)), "{again:?}");
}

/// Also by someone who fills the disk first.
#[test]
fn a_device_is_out_also_when_that_cannot_be_saved() {
    let (dir, viewer) = (folder(), Device::new("viewer"));
    let pc = Pc::at(dir.path());
    pc.allows(&viewer);
    let (_looking, view) = pc.look(&viewer);
    welcome(&view);
    let blocked = dir.path().join("allowed.json.new");
    eventually(|| std::fs::create_dir(&blocked).is_ok());
    assert!(pc.door.disallow(viewer.id()).is_err());
    assert_eq!(view.wait_ended(), EndReason::Unpaired);
    pc.is_shut_to(&viewer);
}

#[test]
fn who_controls_the_pc_through_the_door_lets_no_friend_in() {
    let (dir, viewer) = (folder(), Device::new("viewer"));
    let friend = Device::new("friend");
    let pc = Pc::at(dir.path());
    pc.allows(&viewer);
    let (looking, view) = pc.look(&viewer);
    welcome(&view);
    eventually(|| !pc.door.sessions().is_empty());
    let allow = || pc.door.allow(friend.id(), "friend", Platform::Linux);
    assert!(matches!(allow(), Err(Error::Controlled)));
    drop(looking);
    view.wait_ended();
    eventually(|| pc.door.sessions().is_empty());
    assert!(matches!(allow(), Err(Error::Controlled)));
    pc.wait_alone();
    allow().unwrap();
    assert_eq!(pc.door.allowed().len(), 2);
}

#[test]
fn a_viewer_is_told_that_there_are_no_files_and_no_clipboard() {
    let (dir, viewer) = (folder(), Device::new("viewer"));
    let pc = Pc::at(dir.path());
    pc.allows(&viewer);
    let (looking, view) = pc.look(&viewer);
    welcome(&view);
    looking.pick_files();
    let refused = view.log.wait(|seen| match seen {
        Seen::Refused(text) => Some(text.clone()),
        _ => None,
    });
    assert!(refused.contains("signed in"), "{refused}");
    let text = ClipboardContent::text("secret");
    assert!(viewer.node.send_clipboard(pc.door.id(), &text).is_err());
    let browser = viewer.node.browse(pc.door.id()).unwrap();
    assert!(matches!(browser.list(""), Err(Error::Refused(_))));

    std::thread::sleep(Duration::from_millis(300));
    assert!(!pc.system.clipboard.is_watched());
    let did = |done: &Done| matches!(done, Done::ClipboardSet(_) | Done::FilesSet(_));
    assert!(!pc.system.log.has(did));
    let wanted = |event: &Event| matches!(event, Event::FilesWanted(_) | Event::Notice(_));
    assert!(!pc.events.has(wanted), "{:?}", pc.events.all());
}

#[test]
fn a_door_keeps_its_key_and_its_list_and_gives_no_more_than_it_has() {
    let (dir, viewer) = (folder(), Device::new("viewer"));
    let pc = Pc::at(dir.path());
    pc.allows(&viewer);
    let (id, allowed) = (pc.door.id(), pc.door.allowed());
    drop(pc);
    let pc = Pc::at(dir.path());
    assert_eq!((pc.door.id(), pc.door.allowed()), (id, allowed));
    drop(pc);

    // A file that says more, or that someone has to be asked first.
    let file = dir.path().join("allowed.json");
    let write = |rights: Rights| {
        let text = std::fs::read(&file).unwrap();
        let mut list: serde_json::Value = serde_json::from_slice(&text).unwrap();
        list[0]["rights"] = serde_json::to_value(rights).unwrap();
        std::fs::write(&file, list.to_string()).unwrap();
    };
    write(Rights::ALL);
    let pc = Pc::at(dir.path());
    pc.is_known_to(&viewer);
    let (looking, view) = pc.look(&viewer);
    assert_eq!(welcome(&view), AT_THE_DOOR);
    drop((looking, pc));

    write(Rights {
        unattended: false,
        ..AT_THE_DOOR
    });
    let pc = Pc::at(dir.path());
    pc.is_known_to(&viewer);
    let (_looking, view) = pc.look(&viewer);
    assert_eq!(view.wait_ended(), EndReason::NotAllowed);
    pc.was_left_alone();
}

/// The same from one that doesn't ask what it may.
#[test]
fn files_and_copies_that_come_anyway_are_turned_down() {
    let dir = folder();
    let pc = Pc::at(dir.path());
    let caller = Caller::of([9; 32], pc.door.shared());
    pc.door
        .allow(caller.id(), "caller", Platform::Linux)
        .unwrap();
    caller.block_on(async {
        let control = caller.enter().await;
        for kind in [StreamKind::Clipboard, StreamKind::CopiedFiles] {
            let stream = open_uni(&control.conn, kind).await.unwrap();
            let why = tokio::time::timeout(PATIENCE, stream.stopped()).await;
            assert_eq!(why.unwrap().unwrap(), Some(COPY_REFUSED), "{kind:?}");
        }
        let (mut send, mut recv) = control.conn.open_bi().await.unwrap();
        write_message(&mut send, &StreamKind::File).await.unwrap();
        let answer: FileAnswer = read_message(&mut recv).await.unwrap();
        assert_eq!(answer, FileAnswer::Refused);
    });
    let did = |done: &Done| matches!(done, Done::ClipboardSet(_) | Done::FilesSet(_));
    assert!(!pc.system.log.has(did));
    // There is no folder for them either, which is nobody's business here.
    let told = |event: &Event| matches!(event, Event::Notice(_) | Event::Transfer(_));
    assert!(!pc.events.has(told), "{:?}", pc.events.all());
}

#[test]
fn allowing_a_device_once_more_gives_it_what_a_new_one_gets() {
    let dir = folder();
    let pc = Pc::at(dir.path());
    let id = DeviceId([5; 32]);
    let allow = |name: &str| pc.door.allow(id, name, Platform::Android).unwrap();
    allow("phone");
    let store = &pc.door.shared().store;
    store.set_rights(id, Rights::NONE).unwrap();
    allow("new phone");
    let listed = &pc.door.allowed()[0];
    assert_eq!(
        (listed.name.as_str(), listed.rights),
        ("new phone", AT_THE_DOOR)
    );
}

/// Without a relay, everything it does on the network answers a call.
#[test]
fn a_door_calls_nobody_and_looks_for_nobody() {
    let (dir, device) = (folder(), Device::new("device"));
    let pc = Pc::at(dir.path());
    pc.allows(&device);
    let shared = pc.door.shared();
    assert!(!shared.nearby.is_heard());
    // It knows where the device is, and a person's farhand would knock there.
    let addresses = listens_at(device.node.shared());
    shared.store.seen(device.id(), &addresses).unwrap();
    shared.knocks.again();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(device.node.shared().knocks.from(pc.door.id()), None);

    // One that knocks gets its answer, and no strike for it.
    let caller = Caller::of([9; 32], shared);
    pc.door
        .allow(caller.id(), "caller", Platform::Android)
        .unwrap();
    caller.block_on(async {
        let conn = caller.call(ALPN_KNOCK).await;
        assert!(knock::seen_at(&conn.closed().await).is_some());
    });
}
