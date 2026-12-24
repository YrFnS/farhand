use std::time::Duration;

use farhand_platform::{Encoder, EncoderSetup};
use farhand_proto::Codec;

use super::{LEAST_KBPS, VideoEncoder, open_encoder_named, worth_a_key_frame};
use crate::choice::{NewRate, every_choice};
use crate::testing::pattern;

const STEP: Duration = Duration::from_millis(250);

/// How often the bitrate changes while the network lets it rise from the
/// first to the second, by 6 % four times a second as `core` does.
fn changes_while_rising(from: u32, to: u32) -> u32 {
    let (mut now, mut wanted, mut since, mut changes) = (from, f64::from(from), Duration::ZERO, 0);
    while wanted < f64::from(to) {
        wanted *= 1.06;
        since += STEP;
        if worth_a_key_frame(now, wanted as u32, since) {
            (now, since) = (wanted as u32, Duration::ZERO);
            changes += 1;
        }
    }
    changes
}

#[test]
fn a_rising_bitrate_costs_few_key_frames() {
    // One for each step would be 23.
    assert!((1..=3).contains(&changes_while_rising(8_000, 30_000)));
}

#[test]
fn a_lower_bitrate_comes_soon() {
    let second = Duration::from_secs(1);
    assert!(worth_a_key_frame(20_000, 17_000, second));
    assert!(!worth_a_key_frame(20_000, 17_000, second / 2));
    assert!(!worth_a_key_frame(20_000, 19_000, 9 * second));
    assert!(!worth_a_key_frame(20_000, 23_000, 9 * second));
}

#[test]
fn nvidia_s_encoders_pay_with_a_key_frame() {
    for choice in every_choice() {
        let nvidia = choice.name.ends_with("_nvenc");
        assert_eq!(choice.new_rate == NewRate::KeyFrame, nvidia);
    }
}

/// No test has such a card, so libx264 is treated as if it were one.
fn as_nvidia(kbps: u32) -> VideoEncoder {
    let setup = EncoderSetup {
        codecs: vec![Codec::H264],
        fit: None,
        fps: 60,
        kbps,
    };
    let mut encoder = open_encoder_named(&setup, &pattern(320, 240, 0).frame(), "libx264").unwrap();
    encoder.running.choice.new_rate = NewRate::KeyFrame;
    encoder
}

#[test]
fn such_an_encoder_keeps_its_bitrate_until_it_is_worth_it() {
    let mut encoder = as_nvidia(8_000);
    let mut time = 0;
    let mut encode = |encoder: &mut VideoEncoder, key| {
        time += 1;
        encoder
            .encode(&pattern(320, 240, time).frame(), key)
            .unwrap()
            .unwrap();
        encoder.running.kbps
    };
    encoder.set_bitrate(8_480);
    assert_eq!(encode(&mut encoder, false), 8_000);
    // One is due anyway.
    assert_eq!(encode(&mut encoder, true), 8_480);
    encoder.set_bitrate(30_000);
    assert_eq!(encode(&mut encoder, false), 8_480);
    encoder.running.since -= Duration::from_secs(2);
    assert_eq!(encode(&mut encoder, false), 30_000);
    encoder.set_bitrate(1);
    encoder.running.since -= Duration::from_secs(1);
    assert_eq!(encode(&mut encoder, false), LEAST_KBPS);
}
