use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use farhand_platform::Copied;
use farhand_proto::{ClipboardContent, CopiedFile, CopiedFiles, Rights, StreamKind};

use super::fake::Done;
use super::log::{PATIENCE, eventually};
use super::raw::Caller;
use super::setup::{Device, pair};
use crate::clipboard::send_content;
use crate::wire::{COPY_REFUSED, read_message, write_message};

fn text(text: &str) -> ClipboardContent {
    ClipboardContent::text(text)
}

fn got(device: &Device) -> Vec<ClipboardContent> {
    device
        .system
        .log
        .all()
        .into_iter()
        .filter_map(|done| match done {
            Done::ClipboardSet(content) => Some(content),
            _ => None,
        })
        .collect()
}

fn ready(host: &Device, viewer: &Device) {
    host.wait_started(crate::Role::Host);
    eventually(|| host.system.clipboard.is_watched() && viewer.system.clipboard.is_watched());
}

#[test]
fn copies_go_both_ways_without_an_echo() {
    let (host, viewer) = pair();
    assert!(!host.system.clipboard.is_watched(), "not before a session");
    let (_looking, _view) = viewer.look_at(&host);
    ready(&host, &viewer);
    host.system.clipboard.copy(text("from the host"));
    eventually(|| got(&viewer) == [text("from the host")]);
    viewer.system.clipboard.copy(text("from the viewer"));
    eventually(|| got(&host) == [text("from the viewer")]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.resize(3 << 20, 9);
    let picture = ClipboardContent {
        png: Some(png),
        ..ClipboardContent::default()
    };
    host.system.clipboard.copy(picture.clone());
    eventually(|| got(&viewer).last() == Some(&picture));
    // Nothing came back that was sent.
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(got(&viewer).len(), 2);
    assert_eq!(got(&host).len(), 1);
}

#[test]
fn a_third_device_gets_only_what_was_copied_here() {
    let (host, viewer) = pair();
    let third = Device::new("third");
    host.events.clear();
    super::setup::join(&host, &third);
    let (_a, _) = viewer.look_at(&host);
    let (_b, _) = third.look_at(&host);
    ready(&host, &viewer);
    eventually(|| host.node.sessions().len() == 2);
    host.system.clipboard.copy(text("for all"));
    eventually(|| got(&viewer).len() == 1 && got(&third).len() == 1);
}

#[test]
fn the_right_and_the_setting_hold_on_each_side() {
    let (host, viewer) = pair();
    // Without control, as nothing can be given to a device that has it.
    let open = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), open).unwrap();
    let (_looking, _view) = viewer.look_at(&host);
    ready(&host, &viewer);
    let closed = Rights {
        clipboard: false,
        ..open
    };
    let both_ways = |marker: &str| {
        host.system.clipboard.copy(text(&format!("host {marker}")));
        viewer
            .system
            .clipboard
            .copy(text(&format!("viewer {marker}")));
    };
    // The other side sends its copy, and the guard has to turn it down.
    let turned_down = |guard: &Device, count: u64| {
        let session = guard.node.shared().sessions.all().remove(0);
        eventually(|| session.copies.load(Ordering::Relaxed) == count);
        std::thread::sleep(Duration::from_millis(50));
        assert!(got(&host).is_empty() && got(&viewer).is_empty());
    };
    // The host's right, the viewer's right, and each one's setting.
    for (step, (guard, guarded)) in [(&host, &viewer), (&viewer, &host)].iter().enumerate() {
        guard.node.set_rights(guarded.id(), closed).unwrap();
        both_ways(&format!("{step} right"));
        turned_down(guard, 1);
        guard.node.set_rights(guarded.id(), open).unwrap();
        guard.change(|settings| settings.sync_clipboard = false);
        both_ways(&format!("{step} setting"));
        turned_down(guard, 2);
        guard.change(|settings| settings.sync_clipboard = true);
    }
    host.system.clipboard.copy(text("host open"));
    eventually(|| got(&viewer) == [text("host open")]);
    viewer.system.clipboard.copy(text("viewer open"));
    eventually(|| got(&host) == [text("viewer open")]);
}

#[test]
fn a_copy_that_is_too_large_stays() {
    let (host, viewer) = pair();
    host.change(|settings| settings.clipboard_max_bytes = 1000);
    let (_looking, _view) = viewer.look_at(&host);
    ready(&host, &viewer);
    // The host sends no more, and takes no more.
    host.system.clipboard.copy(text(&"x".repeat(2000)));
    viewer.system.clipboard.copy(text(&"y".repeat(2000)));
    host.system.clipboard.copy(text("small"));
    eventually(|| got(&viewer) == [text("small")]);
    viewer.system.clipboard.copy(text("small too"));
    eventually(|| got(&host) == [text("small too")]);
}

#[test]
fn a_clipboard_that_fails_at_first_is_tried_again() {
    let (host, viewer) = pair();
    host.system.clipboard.fails.store(2, Ordering::Relaxed);
    let (_looking, _view) = viewer.look_at(&host);
    ready(&host, &viewer);
    host.system.clipboard.copy(text("late"));
    eventually(|| got(&viewer) == [text("late")]);
    // It was said once, not at each try.
    let said = host.events.all().into_iter().filter(|event| {
        matches!(event, crate::Event::Notice(text) if text.contains("won't reach other devices"))
    });
    assert_eq!(said.count(), 1);
}

/// After a stall several arrive in one go, and the newest has to stay.
#[test]
fn of_two_copies_that_come_together_the_second_stays() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    caller.block_on(async {
        let control = caller.enter().await;
        for round in 0..100 {
            let mut streams = Vec::new();
            for which in ["old", "new"] {
                let mut stream = control.conn.open_uni().await.unwrap();
                write_message(&mut stream, &StreamKind::Clipboard)
                    .await
                    .unwrap();
                let content = text(&format!("{which} {round}"));
                send_content(&mut stream, &content, 1000).await.unwrap();
                stream.finish().unwrap();
                streams.push(stream);
            }
            for stream in streams {
                // Until the host has read it, or doesn't want it any more.
                let _ = stream.stopped().await;
            }
            let newest = text(&format!("new {round}"));
            eventually(|| got(&host).contains(&newest));
            assert_eq!(got(&host).pop(), Some(newest));
        }
    });
}

fn files(device: &Device) -> Vec<Vec<PathBuf>> {
    let files = |done| match done {
        Done::FilesSet(files) => Some(files),
        _ => None,
    };
    device
        .system
        .log
        .all()
        .into_iter()
        .filter_map(files)
        .collect()
}

#[test]
fn copied_files_can_be_pasted_with_both_rights() {
    let (host, viewer) = pair();
    // Without control, as nothing can be given to a device that has it.
    let open = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(viewer.id(), open).unwrap();
    let folder = tempfile::TempDir::new().unwrap();
    let file = |name: &str, size: usize| {
        let path = folder.path().join(name);
        std::fs::write(&path, vec![b'x'; size]).unwrap();
        path
    };
    let copy = |device: &Device, path: &Path| {
        let files = Copied::Files(vec![path.to_owned()]);
        device.system.clipboard.copied(files);
    };
    let (_looking, _view) = viewer.look_at(&host);
    ready(&host, &viewer);
    copy(&host, &file("a.txt", 3000));
    eventually(|| files(&viewer).len() == 1);
    let there = files(&viewer).remove(0);
    assert_eq!(there.len(), 1);
    assert!(there[0].ends_with("a.txt") && !there[0].starts_with(folder.path()));
    assert_eq!(std::fs::read(&there[0]).unwrap(), vec![b'x'; 3000]);

    // A device that may only have the clipboard gets and gives no files.
    let closed = Rights {
        files: false,
        ..open
    };
    host.node.set_rights(viewer.id(), closed).unwrap();
    copy(&host, &file("b.txt", 1));
    copy(&viewer, &file("c.txt", 1));
    host.system.clipboard.copy(text("still goes"));
    eventually(|| got(&viewer) == [text("still goes")]);
    // The limit is the one for every copy.
    host.node.set_rights(viewer.id(), open).unwrap();
    host.change(|settings| settings.clipboard_max_bytes = 1000);
    copy(&host, &file("large.txt", 1001));
    copy(&viewer, &file("d.txt", 1000));
    eventually(|| files(&host).len() == 1);
    assert!(files(&host)[0][0].ends_with("d.txt"));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(files(&viewer).len(), 1);
}

/// Not only when the copy begins.
#[test]
fn files_on_their_way_stop_when_they_may_not_go_any_more() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    // Without control, as nothing can be given to a device that has it.
    let open = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(caller.id(), open).unwrap();
    let no_files = Rights {
        files: false,
        ..open
    };
    let no_clipboard = Rights {
        clipboard: false,
        ..open
    };
    let folder = tempfile::TempDir::new().unwrap();
    caller.block_on(async {
        let control = caller.enter().await;
        eventually(|| host.system.clipboard.is_watched());
        for (round, closed) in [Some(no_files), Some(no_clipboard), None]
            .into_iter()
            .enumerate()
        {
            let path = folder.path().join(round.to_string());
            // More than can be on its way while nobody reads it.
            std::fs::write(&path, vec![b'x'; 12 << 20]).unwrap();
            host.system.clipboard.copied(Copied::Files(vec![path]));
            let begun = async {
                let mut stream = control.conn.accept_uni().await.unwrap();
                let kind: StreamKind = read_message(&mut stream).await.unwrap();
                assert_eq!(kind, StreamKind::CopiedFiles);
                stream
            };
            let mut stream = tokio::time::timeout(PATIENCE, begun).await.unwrap();
            match closed {
                Some(rights) => host.node.set_rights(caller.id(), rights).unwrap(),
                None => host.change(|settings| settings.sync_clipboard = false),
            }
            let rest = tokio::time::timeout(PATIENCE, stream.read_to_end(16 << 20)).await;
            assert!(rest.unwrap().is_err(), "all of it went, round {round}");
            host.node.set_rights(caller.id(), open).unwrap();
        }
    });
}

/// On a slow line a small copy is written at once and leaves much later.
#[test]
fn a_small_file_that_has_not_left_yet_stays() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    let open = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(caller.id(), open).unwrap();
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("small");
    std::fs::write(&path, vec![b'x'; 1_500_000]).unwrap();
    caller.block_on(async {
        let control = caller.enter().await;
        eventually(|| host.system.clipboard.is_watched());
        // The caller's only thread sleeps, so it confirms nothing.
        let (asleep, sleeps) = std::sync::mpsc::channel();
        let (wake, woken) = std::sync::mpsc::channel::<()>();
        caller.runtime.spawn(async move {
            asleep.send(()).unwrap();
            let _ = woken.recv();
        });
        sleeps.recv().unwrap();
        host.system.clipboard.copied(Copied::Files(vec![path]));
        std::thread::sleep(Duration::from_millis(300));
        let closed = Rights {
            files: false,
            ..open
        };
        host.node.set_rights(caller.id(), closed).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        wake.send(()).unwrap();
        let all = async {
            let mut stream = control.conn.accept_uni().await.unwrap();
            stream.read_to_end(2_000_000).await
        };
        let all = tokio::time::timeout(PATIENCE, all).await.unwrap();
        assert!(all.is_err(), "all of it went");
    });
}

#[test]
fn files_that_may_not_come_any_more_are_turned_down_at_once() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    let open = Rights {
        control: false,
        ..Rights::FIRST
    };
    host.node.set_rights(caller.id(), open).unwrap();
    caller.block_on(async {
        let control = caller.enter().await;
        let mut stream = control.conn.open_uni().await.unwrap();
        let kind = StreamKind::CopiedFiles;
        write_message(&mut stream, &kind).await.unwrap();
        let list = CopiedFiles(vec![CopiedFile {
            path: "a".into(),
            size: 1000,
        }]);
        write_message(&mut stream, &list).await.unwrap();
        // It is taking them in.
        let folder = host.node.shared().store.folder().join("copied");
        eventually(|| folder.exists());
        let closed = Rights {
            files: false,
            ..open
        };
        host.node.set_rights(caller.id(), closed).unwrap();
        let why = tokio::time::timeout(PATIENCE, stream.stopped()).await;
        assert_eq!(why.unwrap().unwrap(), Some(COPY_REFUSED));
    });
}
