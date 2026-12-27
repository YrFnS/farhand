use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use farhand_platform::PointerShape::{Look, Picture};
use farhand_proto::{EndReason, InputEvent, PointerLook, PointerPicture, ScreenId};

use super::fake::Done;
use super::log::eventually;
use super::setup::{Seen, View, pair, request};
use crate::util::lock;

fn looks(view: &View) -> Vec<PointerLook> {
    let look = |seen| match seen {
        Seen::Pointer(look) => Some(look),
        _ => None,
    };
    view.log.all().into_iter().filter_map(look).collect()
}

#[test]
fn a_viewer_that_draws_the_pointer_hears_what_it_looks_like() {
    let (host, viewer) = pair();
    // A still screen: the pointer changes without any picture.
    host.system
        .video
        .every_us
        .store(10_000_000, Ordering::Relaxed);
    let (looking, view) = viewer.look_at(&host);
    *lock(&host.system.look) = Some(Look(PointerLook::Text));
    looking.start_video(request()).unwrap();
    host.system
        .log
        .wait(|done| matches!(done, Done::VideoOpened(_)).then_some(()));
    std::thread::sleep(Duration::from_millis(150));
    assert!(looks(&view).is_empty(), "nobody asked yet");
    assert!(!host.system.log.all().contains(&Done::Pointer(false)));

    looking.set_pointer_apart(true);
    host.system
        .log
        .wait(|done| (*done == Done::Pointer(false)).then_some(()));
    view.log
        .wait(|seen| matches!(seen, Seen::Pointer(PointerLook::Text)).then_some(()));
    *lock(&host.system.look) = Some(Look(PointerLook::Hidden));
    view.log
        .wait(|seen| matches!(seen, Seen::Pointer(PointerLook::Hidden)).then_some(()));
    // Each once, however often the host looks.
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(looks(&view), [PointerLook::Text, PointerLook::Hidden]);

    // A source that is opened anew starts with the pointer in its pictures.
    host.system.log.clear();
    let mut smaller = request();
    smaller.max_fps = 30;
    looking.start_video(smaller).unwrap();
    host.system
        .log
        .wait(|done| (*done == Done::Pointer(false)).then_some(()));

    looking.set_pointer_apart(false);
    host.system
        .log
        .wait(|done| (*done == Done::Pointer(true)).then_some(()));
    view.log.clear();
    *lock(&host.system.look) = Some(Look(PointerLook::Hand));
    std::thread::sleep(Duration::from_millis(150));
    assert!(looks(&view).is_empty());
}

#[test]
fn a_system_that_cannot_tell_still_leaves_the_pointer_out() {
    let (host, viewer) = pair();
    let (looking, view) = viewer.look_at(&host);
    looking.set_pointer_apart(true);
    looking.start_video(request()).unwrap();
    host.system
        .log
        .wait(|done| (*done == Done::Pointer(false)).then_some(()));
    view.wait_pictures(10);
    assert!(looks(&view).is_empty());
}

#[test]
fn a_system_that_only_shows_the_pointer_sends_its_picture() {
    let (host, viewer) = pair();
    let picture = PointerPicture {
        width: 2,
        height: 1,
        hot: (1, 0),
        scale: 100,
        rgba: vec![0, 0, 0, 255, 255, 255, 255, 128],
    };
    *lock(&host.system.look) = Some(Picture(Arc::new(picture.clone())));
    let (looking, view) = viewer.look_at(&host);
    looking.set_pointer_apart(true);
    looking.start_video(request()).unwrap();
    let pictures = || {
        let mut all = view.log.all();
        all.retain(|seen| matches!(seen, Seen::PointerPicture(_)));
        all
    };
    eventually(|| !pictures().is_empty());
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(pictures(), [Seen::PointerPicture(picture.clone())]);

    // One whose numbers don't fit is never drawn.
    let wrong = PointerPicture {
        hot: (2, 0),
        ..picture
    };
    *lock(&host.system.look) = Some(Picture(Arc::new(wrong)));
    assert_eq!(view.wait_ended(), EndReason::Failed);
    assert_eq!(pictures().len(), 1);
}

#[test]
fn the_devices_own_mouse_is_seen_until_the_viewer_moves_again() {
    let (host, viewer) = pair();
    let every_us = &host.system.video.every_us;
    every_us.store(10_000_000, Ordering::Relaxed);
    let place = |x: i32| *lock(&host.system.pointer_at) = Some((x, 0));
    let changes = |shown: bool| {
        host.system
            .log
            .wait(|done| (*done == Done::Pointer(shown)).then_some(()));
        host.system.log.clear();
    };
    let (looking, _view) = viewer.look_at(&host);
    place(10);
    looking.set_pointer_apart(true);
    looking.start_video(request()).unwrap();
    changes(false);
    // The viewer's own movement says nothing new.
    let to = |x: f32| InputEvent::PointerTo {
        screen: ScreenId(0),
        x,
        y: 0.5,
    };
    looking.input(to(0.2));
    host.system
        .log
        .wait(|done| (*done == Done::Input(to(0.2))).then_some(()));
    place(20);
    std::thread::sleep(Duration::from_millis(700));
    assert!(!host.system.log.all().contains(&Done::Pointer(true)));

    place(30);
    changes(true);
    // It stays seen where it was left.
    std::thread::sleep(Duration::from_millis(500));
    assert!(!host.system.log.all().contains(&Done::Pointer(false)));
    looking.input(to(0.3));
    changes(false);
}
