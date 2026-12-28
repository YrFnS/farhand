use std::sync::atomic::Ordering;

use farhand_proto::PointerPicture;

use super::*;
use crate::testing::eventually;
use stand_in::{LEFT, StandIn};

#[path = "stand_in_tests.rs"]
mod stand_in;

struct Eyes {
    desktop: StandIn,
    watch: PointerWatch,
}

impl Eyes {
    fn open(name: &str) -> Self {
        let desktop = StandIn::start(name);
        let place = Place {
            wayland: desktop.socket.clone(),
            hyprland: Some("/nowhere".into()),
            pipewire: None,
        };
        let watch = PointerWatch::new(place);
        Self { desktop, watch }
    }

    fn shape(&self) -> Option<PointerShape> {
        self.watch.shape(|| Box::new(self.desktop.at()))
    }

    fn wait_for(&self, side: u8) -> Arc<PointerPicture> {
        eventually("the pointer is seen", || match self.shape()? {
            PointerShape::Picture(picture) if picture.width == side => Some(picture),
            PointerShape::Look(_) | PointerShape::Picture(_) => None,
        })
    }

    fn copied(&self) -> u32 {
        self.desktop.copied.load(Ordering::Relaxed)
    }
}

/// All frames that a desktop is asked for cost it a whole picture.
fn rests(eyes: &Eyes) {
    let before = eyes.copied();
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(30));
        eyes.shape();
    }
    assert_eq!(eyes.copied(), before);
}

#[test]
fn the_pointer_is_seen_where_it_comes_to_rest_and_when_the_screen_changes() {
    let eyes = Eyes::open("rest");
    // One more pixel on each side, for a line that may hide.
    let first = eyes.wait_for(22);
    assert_eq!((first.height, first.hot, first.scale), (22, (1, 1), 200));
    let pixel = |x: usize, y: usize| &first.rgba[(y * 22 + x) * 4..][..4];
    assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(5, 5), [0, 0, 0, 255]);
    let line = pixel(1, 1);
    assert!(line.iter().all(|part| *part >= 0xFE), "{line:?}");
    // Twice, as a program may be slow to change it.
    eventually("it looks twice", || (eyes.copied() == 4).then_some(()));
    rests(&eyes);

    // It moves over something else and looks the same: nothing new to tell.
    eyes.desktop.change(false, |scene| {
        scene.at = (LEFT + 250, 60);
        scene.ground = 0x30;
    });
    eventually("it looks again", || {
        eyes.shape();
        (eyes.copied() == 8).then_some(())
    });
    rests(&eyes);
    assert_eq!(eyes.shape(), Some(PointerShape::Picture(first.clone())));

    // A page that has loaded changes it without any movement.
    eyes.desktop.change(true, |scene| scene.pointer = Some(30));
    eyes.wait_for(32);
    eyes.desktop.change(true, |scene| scene.pointer = None);
    eventually("it is hidden", || {
        (eyes.shape()? == PointerShape::Look(PointerLook::Hidden)).then_some(())
    });
    eyes.desktop.change(true, |scene| scene.pointer = Some(20));
    eyes.wait_for(22);
}

#[test]
fn a_hidden_pointer_is_back_while_it_moves() {
    let eyes = Eyes::open("back");
    let first = eyes.wait_for(22);
    eyes.desktop.change(true, |scene| scene.pointer = None);
    eventually("it is hidden", || {
        (eyes.shape()? == PointerShape::Look(PointerLook::Hidden)).then_some(())
    });
    let before = eyes.copied();
    // It never rests, so it can't be looked at.
    eventually("it is back", || {
        eyes.desktop.change(false, |scene| scene.at.0 ^= 1);
        (eyes.shape()? == PointerShape::Picture(first.clone())).then_some(())
    });
    assert!(eyes.copied() <= before + 2);
}

#[test]
fn at_the_screens_edge_the_last_clear_look_stays() {
    let eyes = Eyes::open("edge");
    let first = eyes.wait_for(22);
    // Only a corner of it is on the screen.
    eventually("it has looked", || (eyes.copied() == 4).then_some(()));
    eyes.desktop.change(false, |scene| {
        scene.at = (LEFT + 396, 299);
        scene.pointer = Some(40);
    });
    eventually("it looks again", || {
        eyes.shape();
        (eyes.copied() == 8).then_some(())
    });
    rests(&eyes);
    assert_eq!(eyes.shape(), Some(PointerShape::Picture(first)));
}

#[test]
fn nobody_looks_where_nobody_asks_or_says() {
    let eyes = Eyes::open("rests");
    let ended = || {
        let watch = lock(&eyes.watch.shared);
        (!watch.runs).then_some(watch.not_before.is_some())
    };
    eyes.wait_for(22);
    let failed = eventually("nobody asks any more", ended);
    assert!(!failed);
    eyes.wait_for(22);
    eventually("it ends", ended);

    assert_eq!(eyes.watch.shape(|| Box::new(|| None)), None);
    let failed = eventually("it gives up", ended);
    assert!(failed);
    // It isn't tried again at once.
    assert_eq!(eyes.watch.shape(|| panic!("it has to rest first")), None);
}
