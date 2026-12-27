//! Paired devices that turned against this one: a viewer that sends rubbish,
//! and a host that lies to who looks at it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use farhand_proto::{
    AudioParams, DeviceInfo, FolderAnswer, FolderAsk, FolderEntry, HostMessage, InputEvent,
    PROTOCOL, Platform, Rights, Screen, ScreenId, StreamKind, encode,
};

use super::log::eventually;
use super::raw::{Caller, Control};
use super::setup::{Device, Seen, View, join, request};
use crate::wire::{open_uni, read_message, write_bytes, write_message};

fn rubbish(seed: &mut u64, most: u64) -> Vec<u8> {
    let mut next = || {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    };
    (0..next() % most).map(|_| next() as u8).collect()
}

/// A message's length and bytes, a few of them wrong.
fn nearly(message: &[u8], seed: &mut u64) -> Vec<u8> {
    let mut bytes = (message.len() as u32).to_le_bytes().to_vec();
    bytes.extend(message);
    for wrong in rubbish(seed, 4) {
        let at = usize::from(wrong) % bytes.len();
        bytes[at] ^= 1 << (wrong % 8);
    }
    bytes
}

/// Panics in the core's own threads, which would go unseen otherwise.
fn watch_for_panics() -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (hook, list) = (std::panic::take_hook(), Arc::clone(&seen));
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or_default();
        if name.starts_with("farhand-") {
            list.lock().unwrap().push(format!("{name}: {info}"));
        }
        hook(info);
    }));
    seen
}

#[test]
fn rubbish_from_a_viewer_harms_nobody() {
    let host = Device::new("host");
    let folder = host.dir.path().join("downloads");
    host.change(|settings| settings.download_dir = folder.clone());
    let panics = watch_for_panics();
    let caller = Caller::paired(&host);
    let mut seed = 0x2545_F491_4F6C_DD1D;
    let kinds = [
        StreamKind::Input,
        StreamKind::Clipboard,
        StreamKind::File,
        StreamKind::Audio,
        StreamKind::Video,
    ];
    let start = encode(&farhand_proto::ViewerMessage::StartVideo(request())).unwrap();
    let touch = encode(&InputEvent::Text("hello".into())).unwrap();
    for round in 0..40 {
        caller.block_on(async {
            let mut control = caller.enter().await;
            // Any of these may fail, once the host has hung up.
            let _ = write_bytes(&mut control.send, &nearly(&start, &mut seed)).await;
            if let Ok(mut stream) = control.conn.open_uni().await {
                let kind = encode(&kinds[round % 5]).unwrap();
                let _ = write_bytes(&mut stream, &nearly(&kind, &mut 0)).await;
                let _ = write_bytes(&mut stream, &nearly(&touch, &mut seed)).await;
                let _ = write_bytes(&mut stream, &rubbish(&mut seed, 3000)).await;
                let _ = stream.finish();
            }
            if let Ok(Ok((mut stream, _answers))) =
                tokio::time::timeout(Duration::from_millis(50), control.conn.open_bi()).await
            {
                let kind = [StreamKind::File, StreamKind::Folder][round % 2];
                let _ = write_message(&mut stream, &kind).await;
                let _ = write_bytes(&mut stream, &rubbish(&mut seed, 3000)).await;
                let _ = stream.finish();
            }
            let _ = write_bytes(&mut control.send, &rubbish(&mut seed, 300)).await;
            tokio::time::sleep(Duration::from_millis(20)).await;
            control.conn.close(1_u32.into(), b"");
        });
    }
    eventually(|| host.node.sessions().is_empty());
    assert_eq!(*panics.lock().unwrap(), Vec::<String>::new());
    let received = std::fs::read_dir(&folder).map_or(0, Iterator::count);
    assert_eq!(received, 0, "something was kept");

    // It works as before for someone who behaves.
    let viewer = Device::new("viewer");
    join(&host, &viewer);
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(3);
}

/// Looks at a host that is played by the test.
fn look_at_liar(viewer: &Device) -> (Caller, crate::Viewer, Arc<View>, Control) {
    let liar = Caller::new([43; 32], viewer);
    let info = DeviceInfo {
        name: "liar".into(),
        platform: Platform::Linux,
        app_version: "0".into(),
    };
    let store = &viewer.node.shared().store;
    store.pair(liar.id(), &info).unwrap();
    store.seen(liar.id(), &liar.own_addresses()).unwrap();
    let view = Arc::new(View::new());
    let looking = viewer.node.connect(liar.id(), view.clone()).unwrap();
    let control = liar.block_on(liar.be_called());
    (liar, looking, view, control)
}

#[test]
fn a_host_s_words_and_numbers_are_cleaned() {
    let viewer = Device::new("viewer");
    let (liar, looking, view, mut control) = look_at_liar(&viewer);
    let screen = Screen {
        id: ScreenId(0),
        name: "a\n\u{202E}b".into(),
        width: 0,
        height: u32::MAX,
        primary: true,
    };
    let params = |channels| AudioParams {
        sample_rate: 48_000,
        channels,
        packet_us: 10_000,
    };
    let tell = |control: &mut Control, message: HostMessage| {
        liar.block_on(write_message(&mut control.send, &message))
            .unwrap();
    };
    let welcome = HostMessage::Welcome {
        protocol: PROTOCOL,
        info: DeviceInfo {
            name: "x\ny".into(),
            platform: Platform::Linux,
            app_version: "1".repeat(1000),
        },
        rights: Rights::ALL,
        screens: vec![screen; 100],
    };
    tell(&mut control, welcome);
    let (info, screens) = view.log.wait(|seen| match seen {
        Seen::Welcome(info, _, screens) => Some((info.clone(), screens.clone())),
        _ => None,
    });
    assert_eq!(info.name, "x y");
    assert!(info.app_version.len() <= 300 && screens.len() <= 32);
    assert_eq!(screens[0].name, "a b");
    assert!(screens[0].width > 0 && screens[0].height <= 16_384);

    // Sound that nobody asked for isn't played.
    tell(&mut control, HostMessage::Audio(params(2)));
    let reason = format!("no\n{}", "x".repeat(60_000));
    tell(&mut control, HostMessage::Refused { reason });
    let said = view.log.wait(|seen| match seen {
        Seen::Refused(reason) => Some(reason.clone()),
        _ => None,
    });
    assert!(said.starts_with("no xx") && said.len() <= 300);
    assert!(!view.log.has(|seen| matches!(seen, Seen::Audio(_))));
    looking.set_audio(true);
    tell(&mut control, HostMessage::Audio(params(2)));
    view.log
        .wait(|seen| matches!(seen, Seen::Audio(_)).then_some(()));
    tell(&mut control, HostMessage::Audio(params(0)));
    assert_eq!(view.wait_ended(), farhand_proto::EndReason::Failed);
}

#[test]
fn a_host_s_streams_are_no_way_in() {
    let viewer = Device::new("viewer");
    let panics = watch_for_panics();
    let mut seed = 0x1234_5678_9ABC_DEF1;
    for round in 0..15 {
        let (liar, _looking, view, mut control) = look_at_liar(&viewer);
        let welcome = HostMessage::Welcome {
            protocol: PROTOCOL,
            info: viewer.node.shared().info(),
            rights: Rights::ALL,
            screens: Vec::new(),
        };
        liar.block_on(async {
            write_message(&mut control.send, &welcome).await.unwrap();
            // Input is for hosts, and a viewer isn't one.
            let kind = match round % 3 {
                0 => StreamKind::Input,
                1 => StreamKind::Video,
                _ => StreamKind::Clipboard,
            };
            if let Ok(mut stream) = open_uni(&control.conn, kind).await {
                let _ = write_bytes(&mut stream, &rubbish(&mut seed, 3000)).await;
                let _ = stream.finish();
            }
            let screens = encode(&HostMessage::Screens(Vec::new())).unwrap();
            for _ in 0..5 {
                let _ = write_bytes(&mut control.send, &nearly(&screens, &mut seed)).await;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            control.conn.close(1_u32.into(), b"");
        });
        view.wait_ended();
        eventually(|| viewer.node.sessions().is_empty());
    }
    assert!(viewer.system.inputs().is_empty());
    assert_eq!(*panics.lock().unwrap(), Vec::<String>::new());
}

/// Few enough entries, but each with a path as long as a message takes.
#[test]
fn a_host_s_endless_paths_are_not_kept() {
    let viewer = Device::new("viewer");
    let (liar, _looking, view, mut control) = look_at_liar(&viewer);
    let welcome = HostMessage::Welcome {
        protocol: PROTOCOL,
        info: super::raw::info(),
        rights: Rights::ALL,
        screens: Vec::new(),
    };
    liar.block_on(write_message(&mut control.send, &welcome))
        .unwrap();
    view.log
        .wait(|seen| matches!(seen, Seen::Welcome(..)).then_some(()));
    let browser = viewer.node.browse(liar.id()).unwrap();
    crate::endpoint::allow_streams(&control.conn, 8, 3);
    let asking = std::thread::spawn(move || browser.list(""));
    let sent = liar.block_on(async {
        let (mut send, mut recv) = control.conn.accept_bi().await.unwrap();
        let _: StreamKind = read_message(&mut recv).await.unwrap();
        let _: FolderAsk = read_message(&mut recv).await.unwrap();
        let folder = FolderAnswer::Folder {
            path: "/".into(),
            parent: None,
        };
        write_message(&mut send, &folder).await.unwrap();
        let entries = FolderAnswer::Entries(vec![FolderEntry {
            name: "a".into(),
            path: "a".repeat(60_000),
            folder: false,
            size: 0,
        }]);
        for sent in 0..5000 {
            if write_message(&mut send, &entries).await.is_err() {
                return sent;
            }
        }
        5000
    });
    assert!(sent < 1000, "it took {sent} of them");
    assert!(asking.join().unwrap().is_err());
}
