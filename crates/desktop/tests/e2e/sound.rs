//! What the host plays, out of the viewer's speakers.

use std::time::Duration;

use farhand_linux::testing::{Speakers, eventually, has};
use farhand_platform::SoundCapture;

use crate::alone;
use crate::picture::{paired, prefs};

fn has_pipewire() -> bool {
    let all = [
        "pipewire",
        "wireplumber",
        "pw-play",
        "pw-cli",
        "pw-metadata",
    ];
    all.iter().all(|program| {
        let there = has(program);
        if !there {
            eprintln!("SKIPPED: {program} isn't installed");
        }
        there
    })
}

/// How often a second one side goes from below zero to above.
fn pitch(samples: &[f32], side: usize) -> f64 {
    let one: Vec<f32> = samples.iter().skip(side).step_by(2).copied().collect();
    let ups = one.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    ups as f64 / (one.len() as f64 / 48_000.0)
}

#[test]
fn the_hosts_sound_is_heard_at_the_viewer() {
    alone!();
    if !has_pipewire() {
        return;
    }
    let mut session = paired("", "", &|_| {});
    prefs(&session.viewer, "{}");
    session.host.speakers = Some(Speakers::start());
    session.viewer.speakers = Some(Speakers::start());
    session.start();
    session.connect();
    let host = session.host.speakers.as_ref().unwrap();
    let viewer = session.viewer.speakers.as_ref().unwrap();
    let mut ear = viewer.desktop().open_sound().unwrap();
    let mut player = host.play(20, None);
    let short = Duration::from_millis(300);
    let loud = |samples: &[f32]| samples.iter().any(|s| s.abs() > 0.2);
    eventually("a tone", || {
        ear.next(short)
            .unwrap()
            .filter(|sound| loud(&sound.samples))
    });
    // A busy computer loses a piece now and then, so one good second out of
    // a few is asked for.
    let good = (0..12).any(|_| {
        let mut samples = Vec::new();
        while samples.len() < 48_000 * 2 {
            samples.extend(ear.next(short).unwrap().expect("it still plays").samples);
        }
        // Holes would be zeros in the middle of a tone.
        let silent = samples.chunks(480).filter(|part| !loud(part)).count();
        let (left, right) = (pitch(&samples, 0), pitch(&samples, 1));
        println!("{left:.0} Hz and {right:.0} Hz, {silent} silent pieces of 200");
        silent == 0 && (left - 440.0).abs() < 8.0 && (right - 880.0).abs() < 16.0
    });
    assert!(good);
    _ = player.kill();
    _ = player.wait();
}
