use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use farhand_proto::{HostMessage, VideoRequest, ViewerMessage};

use super::fake::Done;
use super::log::eventually;
use super::raw::{Caller, picture, pictures_within};
use super::setup::{Device, Seen, View, pair, request};

/// Each stream starts at 0 with a key frame, and nothing is missing.
fn assert_whole(view: &View) {
    let mut next = None;
    let mut last_number = None;
    for seen in view.log.all() {
        match seen {
            Seen::Video(_) => next = Some(0),
            Seen::Picture(header, number) => {
                assert_eq!(Some(header.seq), next, "in {header:?}");
                assert!(header.key || header.seq > 0);
                assert!(header.captured_us <= header.encoded_us);
                next = Some(header.seq + 1);
                assert!(last_number.is_none_or(|last| last < number));
                last_number = Some(number);
            }
            _ => {}
        }
    }
}

#[test]
fn pictures_arrive_in_order_and_are_measured() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(50);
    // Of each picture made while one stream runs, none is lost.
    let pictures = view.pictures();
    assert!(pictures.windows(2).all(|two| two[0].1 + 1 == two[1].1));
    assert_whole(&view);

    view.log.clear();
    looking.request_key_frame();
    view.log.until(|seen| {
        seen.iter().rev().find_map(|seen| match seen {
            Seen::Picture(header, _) if header.key => Some(()),
            _ => None,
        })
    });
    let stats = view.log.until(|seen| {
        if let Some(Seen::Picture(header, _)) =
            seen.iter().rfind(|seen| matches!(seen, Seen::Picture(..)))
        {
            looking.shown(header.seq);
        }
        seen.iter().find_map(|seen| match seen {
            Seen::Stats(stats) if stats.glass_us > 0 && stats.fps > 5.0 => Some(*stats),
            _ => None,
        })
    });
    assert!(stats.kbps > 0 && stats.round_trip_us > 0 && !stats.relayed);
    assert!(stats.glass_us < 1_000_000, "{stats:?}");
    assert!(stats.glass_worst_us >= stats.glass_us);

    looking.stop_video();
    host.system
        .log
        .wait(|done| (*done == Done::VideoClosed).then_some(()));
}

/// On a network this quick the answer can be here before the host is done
/// sending. One that got lost that way left the picture standing.
#[test]
fn no_answer_is_missed_when_it_comes_at_once() {
    let (host, viewer) = pair();
    host.system.video.every_us.store(0, Ordering::Relaxed);
    host.system.video.bytes.store(100, Ordering::Relaxed);
    let (looking, view) = viewer.look_at(&host);
    // With one picture at a time no later answer makes up for a lost one.
    host.change(|settings| settings.frames_in_flight = 1);
    looking.start_video(request()).unwrap();
    view.wait_pictures(4_000);
    let streams = view.log.all();
    let streams = streams.iter().filter(|s| matches!(s, Seen::Video(_)));
    assert_eq!(streams.count(), 1, "it took an answer for lost");
}

#[test]
fn a_new_shape_and_a_new_request_start_a_new_stream() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(5);
    host.system.video.width.store(800, Ordering::Relaxed);
    let turned = |seen: &Seen| matches!(seen, Seen::Video(p) if p.width == 800).then_some(());
    view.log.wait(turned);
    view.log
        .wait(|seen| matches!(seen, Seen::Screens(s) if s[0].width == 800).then_some(()));
    view.wait_pictures(20);

    let mut smaller = request();
    smaller.fit = Some((640, 1));
    smaller.max_kbps = 5;
    smaller.max_fps = 999;
    looking.start_video(smaller).unwrap();
    let opened = host.system.log.until(|done| {
        let opened: Vec<_> = done
            .iter()
            .filter_map(|done| match done {
                Done::VideoOpened(request) => Some(request.clone()),
                _ => None,
            })
            .collect();
        (opened.len() == 2).then_some(opened)
    });
    // The host's own limits hold.
    assert_eq!(opened[1].fit, Some((640, 16)));
    assert_eq!((opened[1].max_kbps, opened[1].max_fps), (1_000, 60));
    view.log.clear();
    view.wait_pictures(5);
    host.system
        .log
        .wait(|done| (*done == Done::Kbps(1_000)).then_some(()));
}

#[test]
fn a_slow_viewer_is_never_flooded() {
    let (host, viewer) = pair();
    host.change(|settings| settings.frames_in_flight = 2);
    let (looking, view) = viewer.look_at(&host);
    view.slow_ms.store(30, Ordering::Relaxed);
    looking.start_video(request()).unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1500) {
        let made = host.system.video.made.load(Ordering::Relaxed);
        let shown = view.pictures().len() as u64;
        // Two unanswered, one waiting for the app and one being made.
        assert!(made <= shown + 4, "{made} made, {shown} shown");
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(view.pictures().len() > 20);
    assert_whole(&view);
    host.system
        .log
        .wait(|done| (*done == Done::Paused(true)).then_some(()));
    host.system
        .log
        .wait(|done| (*done == Done::Paused(false)).then_some(()));
}

#[test]
fn no_more_than_the_window_goes_unanswered_and_a_stall_starts_over() {
    let host = Device::new("host");
    for window in [1, 3] {
        host.change(|settings| settings.frames_in_flight = window);
        let caller = Caller::paired(&host);
        caller.block_on(async {
            let mut control = caller.enter().await;
            control.tell(&ViewerMessage::StartVideo(request())).await;
            let (mut stream, params) = control.video().await;
            assert_eq!(params.width, 1920);
            for seq in 0..10 {
                assert_eq!(picture(&mut stream).await.unwrap().seq, seq);
                control.tell(&ViewerMessage::Received { seq }).await;
            }
            // Now it falls silent.
            let start = Instant::now();
            let more = pictures_within(&mut stream, Duration::from_millis(300)).await;
            assert_eq!(more.len(), usize::from(window));

            // The connection lives, so the host starts over with a key
            // frame and the old stream is given up.
            let (mut newer, _) = control.video().await;
            assert!(start.elapsed() > Duration::from_millis(400));
            assert!(start.elapsed() < Duration::from_secs(5));
            assert!(stream.received_reset().await.unwrap().is_some());
            let first = picture(&mut newer).await.unwrap();
            assert!(first.key && first.seq == 0);
            control.tell(&ViewerMessage::Received { seq: 0 }).await;
            assert_eq!(picture(&mut newer).await.unwrap().seq, 1);
        });
    }
}

#[test]
fn a_lost_screen_comes_back_and_the_viewer_hears_of_it() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(5);
    host.system.video.lost.store(true, Ordering::Relaxed);
    let reason = view.log.wait(|seen| match seen {
        Seen::VideoStopped(reason) => Some(reason.clone()),
        _ => None,
    });
    assert_eq!(reason, "The monitor is off.");
    // Another one is there meanwhile, which the viewer can ask for.
    host.system.video.width.store(1280, Ordering::Relaxed);
    view.log
        .wait(|seen| matches!(seen, Seen::Screens(s) if s[0].width == 1280).then_some(()));
    view.log.clear();
    host.system.video.lost.store(false, Ordering::Relaxed);
    view.wait_pictures(5);
    assert_whole(&view);
}

#[test]
fn a_monitor_that_is_plugged_in_or_pulled_out_is_told_of() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.wait_pictures(5);
    // The screen comes to rest.
    let video = &host.system.video;
    video.every_us.store(60_000_000, Ordering::Relaxed);
    let hears_of = |count| {
        view.log
            .wait(|seen| matches!(seen, Seen::Screens(s) if s.len() == count).then_some(()));
    };
    video.others.store(1, Ordering::Relaxed);
    hears_of(2);
    // The one that is shown goes, and the viewer has to know what is left.
    video.others.store(2, Ordering::Relaxed);
    video.lost.store(true, Ordering::Relaxed);
    looking.start_video(request()).unwrap();
    hears_of(3);
}

#[test]
fn a_screen_that_can_t_be_shared_says_so_once() {
    let (host, viewer) = pair();
    host.system.video.broken.store(true, Ordering::Relaxed);
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.log
        .wait(|seen| (*seen == Seen::VideoStopped("Nobody agreed to it.".into())).then_some(()));
    // Asking again tries again.
    host.system.video.broken.store(false, Ordering::Relaxed);
    looking.start_video(request()).unwrap();
    view.wait_pictures(3);
}

#[test]
fn a_picture_that_is_too_large_never_leaves() {
    let (host, viewer) = pair();
    host.system.video.bytes.store(9 << 20, Ordering::Relaxed);
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(request()).unwrap();
    view.log
        .wait(|seen| matches!(seen, Seen::VideoStopped(r) if r.contains("large")).then_some(()));
    assert!(view.pictures().is_empty());
    // One of the largest size does.
    host.system.video.bytes.store(8 << 20, Ordering::Relaxed);
    looking.start_video(request()).unwrap();
    view.wait_pictures(2);
}

#[test]
fn sound_comes_after_its_parameters_and_stops() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.set_audio(true);
    view.log.until(|seen| {
        let packets = seen.iter().filter(|s| matches!(s, Seen::AudioPacket(_)));
        (packets.count() > 20).then_some(())
    });
    let all = view.log.all();
    let position = |find: fn(&Seen) -> bool| all.iter().position(find).unwrap();
    assert!(
        position(|s| matches!(s, Seen::Audio(_))) < position(|s| matches!(s, Seen::AudioPacket(_)))
    );
    looking.set_audio(false);
    host.system
        .log
        .wait(|done| (*done == Done::AudioClosed).then_some(()));
    looking.set_audio(true);
    view.log.until(|seen| {
        let params = seen.iter().filter(|s| matches!(s, Seen::Audio(_)));
        (params.count() == 2).then_some(())
    });
}

/// The control stream says the shape as well, before the pictures.
#[test]
fn the_shape_is_told_twice() {
    let host = Device::new("host");
    let caller = Caller::paired(&host);
    caller.block_on(async {
        let mut control = caller.enter().await;
        control.tell(&ViewerMessage::StartVideo(request())).await;
        let told = loop {
            if let HostMessage::Video(params) = control.hear().await {
                break params;
            }
        };
        let (_, params) = control.video().await;
        assert_eq!(params, told);
    });
}

#[test]
fn the_next_session_starts_with_the_rate_that_the_last_one_reached() {
    let (host, viewer) = pair();
    let most = 30_000;
    host.change(|settings| settings.max_kbps = most);
    let wanted = VideoRequest {
        max_kbps: most,
        ..request()
    };
    // Pictures that use the whole rate, 60 a second.
    host.system.video.bytes.store(60_000, Ordering::Relaxed);
    host.system.video.every_us.store(16_000, Ordering::Relaxed);
    let first_rate = || {
        host.system.log.wait(|done| match done {
            Done::Kbps(kbps) => Some(*kbps),
            _ => None,
        })
    };
    let known = || host.node.devices()[0].rates.near;
    let (looking, view) = viewer.look_at(&host);
    looking.start_video(wanted.clone()).unwrap();
    let start = first_rate();
    assert_eq!(known(), 0);
    host.system
        .log
        .wait(|done| (*done == Done::Kbps(most)).then_some(()));
    assert!(start < most);
    looking.end();
    viewer.wait_ended();
    eventually(|| known() == most);
    drop(view);

    host.system.log.clear();
    let (again, _view) = viewer.look_at(&host);
    again.start_video(wanted.clone()).unwrap();
    assert_eq!(first_rate(), most);
}
