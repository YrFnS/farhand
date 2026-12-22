use farhand_proto::{Codec, ScreenId};

use super::*;

#[test]
fn words_are_one_short_line() {
    let text = format!("no\n\u{202E}way\u{7}{}", "x".repeat(60_000));
    let said = words(&text);
    assert!(said.starts_with("no way"), "{said}");
    assert_eq!(said.chars().count(), MOST_WORDS);
    assert_eq!(words(""), "");
}

#[test]
fn screens_are_a_few_with_sane_names_and_sizes() {
    let odd = Screen {
        id: ScreenId(1),
        name: "a\nb".repeat(100),
        width: 0,
        height: u32::MAX,
        primary: true,
    };
    let clean = screens(vec![odd; 1000]);
    assert_eq!(clean.len(), MOST_SCREENS);
    assert!(clean[0].name.starts_with("a b") && clean[0].name.len() <= 64);
    assert_eq!((clean[0].width, clean[0].height), (1, LONGEST_SIDE));
}

#[test]
fn numbers_no_codec_has_are_refused() {
    let video = |width, height, fps| VideoParams {
        screen: ScreenId(0),
        codec: Codec::H264,
        width,
        height,
        fps,
    };
    assert!(is_video(&video(3840, 2160, 60)));
    for odd in [
        video(0, 1080, 60),
        video(1920, u32::MAX, 60),
        video(1920, 1080, 0),
    ] {
        assert!(!is_video(&odd), "{odd:?}");
    }
    let audio = |sample_rate, channels, packet_us| AudioParams {
        sample_rate,
        channels,
        packet_us,
    };
    assert!(is_audio(&audio(48_000, 2, 10_000)));
    for odd in [
        audio(0, 2, 10_000),
        audio(48_000, 0, 10_000),
        audio(u32::MAX, 2, 10_000),
        audio(48_000, 2, 0),
    ] {
        assert!(!is_audio(&odd), "{odd:?}");
    }
}
