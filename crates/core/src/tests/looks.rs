//! A system that gives each screen's picture to one session at a time.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use farhand_proto::{HostMessage, ViewerMessage};

use super::raw::Caller;
use super::setup::{Device, Seen, join, pair, request};

#[test]
fn the_second_device_waits_for_the_first() {
    let (host, viewer) = pair();
    host.system.video.once.store(true, Ordering::Relaxed);
    let other = Device::new("other");
    join(&host, &other);
    let (first, seen) = viewer.look_at(&host);
    first.start_video(request()).unwrap();
    seen.wait_pictures(3);

    let (second, waits) = other.look_at(&host);
    second.start_video(request()).unwrap();
    let why = waits.log.wait(|seen| match seen {
        Seen::VideoStopped(why) => Some(why.clone()),
        _ => None,
    });
    assert!(why.starts_with("Another device looks at that screen"));
    assert!(waits.pictures().is_empty());
    // Nothing of it is the first one's trouble.
    assert!(!seen.log.has(|seen| matches!(seen, Seen::VideoStopped(_))));
    first.stop_video();
    waits.wait_pictures(3);
}

/// A phone that lost its connection, or whose app was ended, calls again at
/// once. Here the first call is one that nobody reads any more.
#[test]
fn a_device_that_comes_back_takes_the_screen_from_itself() {
    let host = Device::new("host");
    host.system.video.once.store(true, Ordering::Relaxed);
    let caller = Caller::paired(&host);
    caller.block_on(async {
        let mut old = caller.enter().await;
        old.tell(&ViewerMessage::StartVideo(request())).await;
        let _unread = old.video().await;

        let start = Instant::now();
        let mut new = caller.enter().await;
        new.tell(&ViewerMessage::StartVideo(request())).await;
        let _ = new.video().await;
        assert!(start.elapsed() < Duration::from_secs(1), "it had to wait");
        loop {
            if let HostMessage::VideoStopped { reason, .. } = old.hear().await {
                assert!(reason.contains("newer session"), "{reason}");
                break;
            }
        }
        // The older one can have it back.
        old.tell(&ViewerMessage::StartVideo(request())).await;
        let _ = old.video().await;
    });
}
