//! Encoder and decoder together, on the processor. No graphics card is
//! needed, and none is tested.

use std::time::Duration;

use farhand_platform::{Decoder, EncodedPicture, Encoder, EncoderSetup, Error};
use farhand_proto::{Codec, ScreenId, VideoParams};

use crate::annexb::{Contents, look, units};
use crate::testing::{Picture, likeness, pattern};
use crate::{VideoDecoder, VideoEncoder, open_encoder, open_encoder_named};

/// Those of the two that this build of FFmpeg has.
fn names() -> Vec<&'static str> {
    let names = [c"libx264", c"libx265"].into_iter().filter(|name| {
        // SAFETY: the name is a string.
        !unsafe { ffmpeg_sys_next::avcodec_find_encoder_by_name(name.as_ptr()) }.is_null()
    });
    let names: Vec<_> = names.map(|name| name.to_str().unwrap()).collect();
    assert!(names.contains(&"libx264"));
    names
}

fn setup() -> EncoderSetup {
    EncoderSetup {
        codecs: vec![Codec::Hevc, Codec::H264],
        fit: None,
        fps: 60,
        kbps: 20_000,
    }
}

fn encoder(name: &str, setup: &EncoderSetup, first: Picture) -> VideoEncoder {
    let encoder = open_encoder_named(setup, &first.frame(), name).unwrap();
    assert_eq!(encoder.name(), name);
    encoder
}

fn decoder(encoder: &VideoEncoder) -> VideoDecoder {
    let mut decoder = VideoDecoder::software().unwrap();
    let (width, height) = encoder.size();
    let params = VideoParams {
        screen: ScreenId(0),
        codec: encoder.codec(),
        width,
        height,
        fps: 60,
    };
    decoder.configure(&params).unwrap();
    decoder
}

fn encode(encoder: &mut VideoEncoder, picture: Picture, key: bool) -> EncodedPicture {
    let frame = picture.frame();
    let out = encoder
        .encode(&frame, key)
        .unwrap()
        .expect("a picture at once");
    assert_eq!(out.captured, frame.captured);
    assert!(out.encoded > out.captured);
    out
}

fn contents(encoder: &VideoEncoder, picture: &EncodedPicture) -> Contents {
    look(encoder.codec(), &picture.bytes).expect("an Annex B picture")
}

#[test]
fn every_picture_comes_out_at_once_and_looks_the_same() {
    for name in names() {
        let mut encoder = encoder(name, &setup(), pattern(640, 360, 0));
        let mut decoder = decoder(&encoder);
        for time in 0..30 {
            let packet = encode(&mut encoder, pattern(640, 360, time), false);
            assert_eq!(packet.key, time == 0, "{name} {time}");
            let shown = decoder
                .decode(&packet.bytes)
                .unwrap()
                .expect("a picture at once");
            // The first ones share one small picture's room with everything.
            let least = if time < 10 { 22.0 } else { 32.0 };
            let like = likeness(&shown, &pattern(640, 360, time));
            assert!(like > least, "{name} {time}: {like} dB");
        }
    }
}

#[test]
fn key_frames_come_when_asked_and_carry_their_parameters() {
    for name in names() {
        let mut encoder = encoder(name, &setup(), pattern(320, 240, 0));
        for time in 0..12 {
            let asked = time == 7 || time == 8;
            let packet = encode(&mut encoder, pattern(320, 240, time), asked);
            let seen = contents(&encoder, &packet);
            assert_eq!(packet.key, asked || time == 0, "{name} {time}");
            assert_eq!(seen.key, packet.key);
            assert_eq!(seen.parameters, packet.key);
            if asked {
                // A decoder that saw nothing before can start here.
                assert!(decoder(&encoder).decode(&packet.bytes).unwrap().is_some());
            }
        }
        // Without a change on the screen, too.
        let again = encoder.encode_again(true).unwrap().unwrap();
        assert!(again.key);
        let shown = decoder(&encoder).decode(&again.bytes).unwrap().unwrap();
        assert!(likeness(&shown, &pattern(320, 240, 11)) > 22.0);
    }
}

#[test]
fn a_picture_sent_again_gets_sharper() {
    for name in names() {
        let mut small = setup();
        small.kbps = 1_500;
        let mut encoder = encoder(name, &small, pattern(640, 360, 0));
        let mut decoder = decoder(&encoder);
        let first = encode(&mut encoder, pattern(640, 360, 1), true);
        let shown = decoder.decode(&first.bytes).unwrap().unwrap();
        let before = likeness(&shown, &pattern(640, 360, 1));
        let mut after = before;
        for _ in 0..12 {
            let again = encoder.encode_again(false).unwrap().unwrap();
            assert!(!again.key);
            let shown = decoder.decode(&again.bytes).unwrap().unwrap();
            after = likeness(&shown, &pattern(640, 360, 1));
        }
        assert!(after > before + 3.0, "{name}: {before} dB, then {after} dB");
    }
}

#[test]
fn odd_sizes_work() {
    for name in names() {
        for (width, height) in [(1367, 769), (101, 77), (640, 361)] {
            let mut encoder = encoder(name, &setup(), pattern(width, height, 0));
            assert_eq!(encoder.size(), (width & !1, height & !1));
            let mut decoder = decoder(&encoder);
            let packet = encode(&mut encoder, pattern(width, height, 0), false);
            let shown = decoder.decode(&packet.bytes).unwrap().unwrap();
            assert_eq!((shown.width, shown.height), encoder.size());
        }
    }
}

#[test]
fn the_picture_is_scaled_to_fit() {
    let mut fit = setup();
    fit.fit = Some((500, 500));
    let mut encoder = encoder("libx264", &fit, pattern(1280, 720, 0));
    assert_eq!(encoder.size(), (500, 282));
    let mut decoder = decoder(&encoder);
    let packet = encode(&mut encoder, pattern(1280, 720, 0), false);
    let shown = decoder.decode(&packet.bytes).unwrap().unwrap();
    assert_eq!((shown.width, shown.height), (500, 282));
}

#[test]
fn another_size_starts_with_a_key_frame() {
    for name in names() {
        let mut encoder = encoder(name, &setup(), pattern(640, 360, 0));
        let mut decoder = decoder(&encoder);
        for (time, (width, height)) in [(640, 360), (640, 360), (360, 640), (360, 640), (640, 360)]
            .into_iter()
            .enumerate()
        {
            let packet = encode(&mut encoder, pattern(width, height, time as u32), false);
            assert_eq!(packet.key, time % 2 == 0, "{name} {time}");
            assert_eq!(encoder.size(), (width, height));
            // Even a decoder that wasn't told follows.
            let shown = decoder.decode(&packet.bytes).unwrap().unwrap();
            assert!(likeness(&shown, &pattern(width, height, time as u32)) > 22.0);
        }
    }
}

/// Bytes for a second of pictures, without the first few.
fn second(encoder: &mut VideoEncoder) -> (usize, usize) {
    let (mut bytes, mut keys) = (0, 0);
    let mut noise = 1u32;
    for time in 0..60 {
        let mut picture = pattern(320, 240, time);
        // More than any bitrate here has room for.
        for byte in &mut picture.bytes {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = byte.wrapping_add((noise >> 26) as u8);
        }
        let packet = encode(encoder, picture, false);
        keys += usize::from(packet.key);
        if time >= 10 {
            bytes += packet.bytes.len();
        }
    }
    (bytes * 60 / 50 * 8 / 1000, keys)
}

#[test]
fn a_new_bitrate_takes_effect() {
    for name in names() {
        let mut slow = setup();
        slow.kbps = 2_000;
        let mut encoder = encoder(name, &slow, pattern(320, 240, 0));
        let (kbps, _) = second(&mut encoder);
        assert!(
            (1_100..2_400).contains(&kbps),
            "{name}: {kbps} kbit/s, not 2000"
        );
        // libx265 has to start again for this, which it does once a second.
        std::thread::sleep(Duration::from_millis(1100));
        encoder.set_bitrate(8_000);
        let (kbps, keys) = second(&mut encoder);
        assert!(
            (4_400..9_600).contains(&kbps),
            "{name}: {kbps} kbit/s, not 8000"
        );
        assert_eq!(keys, usize::from(name == "libx265"));
    }
}

#[test]
fn a_missing_picture_is_noticed_and_a_key_frame_mends_it() {
    for name in names() {
        let mut encoder = encoder(name, &setup(), pattern(320, 240, 0));
        let mut decoder = decoder(&encoder);
        // FFmpeg 6 paints over the gap in HEVC. The key frame helps there too.
        // SAFETY: only reads a number.
        let new = unsafe { ffmpeg_sys_next::avcodec_version() } >> 16 >= 62;
        let noticed = name == "libx264" || new;
        for time in 0..12 {
            let packet = encode(&mut encoder, pattern(320, 240, time), time == 8);
            if time == 4 {
                continue;
            }
            let shown = decoder.decode(&packet.bytes);
            match time {
                5 if noticed => assert!(matches!(shown, Err(Error::Lost(_))), "{name}"),
                // It has complained; saying so again at once helps nobody.
                6..=7 if noticed => assert!(!matches!(shown, Ok(Some(_))), "{name}"),
                5..=7 => {}
                _ => {
                    let like = likeness(&shown.unwrap().unwrap(), &pattern(320, 240, time));
                    assert!(like > 22.0, "{name} {time}: {like} dB");
                }
            }
        }
    }
}

#[test]
fn a_picture_the_decoder_skips_counts_as_lost() {
    for name in names() {
        let mut encoder = encoder(name, &setup(), pattern(320, 240, 0));
        let mut decoder = decoder(&encoder);
        for time in 0..9 {
            let mut packet = encode(&mut encoder, pattern(320, 240, time), time == 7);
            if time == 4 {
                spoil(name, &mut packet.bytes);
            }
            let shown = decoder.decode(&packet.bytes);
            match time {
                4 => assert!(matches!(shown, Err(Error::Lost(_))), "{name}"),
                5..=6 => assert!(!matches!(shown, Ok(Some(_))), "{name} {time}"),
                _ => {
                    let like = likeness(&shown.unwrap().unwrap(), &pattern(320, 240, time));
                    assert!(like > 22.0, "{name} {time}: {like} dB");
                }
            }
        }
    }
}

/// Makes the picture one that FFmpeg wouldn't decode. The HEVC one now claims
/// to belong to a second layer, which FFmpeg skips without a word.
fn spoil(name: &str, picture: &mut [u8]) {
    let starts: Vec<usize> = picture
        .windows(3)
        .enumerate()
        .filter(|(_, bytes)| bytes == &[0, 0, 1])
        .map(|(at, _)| at + 3)
        .collect();
    for start in starts {
        if name == "libx265" {
            picture[start + 1] |= 0x08;
        } else {
            picture[start + 1..start + 9].fill(0x55);
        }
    }
}

#[test]
fn garbage_doesnt_wedge_the_decoder() {
    for name in names() {
        let mut encoder = encoder(name, &setup(), pattern(320, 240, 0));
        let mut decoder = decoder(&encoder);
        let key = encode(&mut encoder, pattern(320, 240, 0), true);
        let delta = encode(&mut encoder, pattern(320, 240, 1), false);
        // Nothing can start with a picture that builds on another.
        assert!(decoder.decode(&delta.bytes).is_err());
        assert!(decoder.decode(&key.bytes).unwrap().is_some());
        for bytes in [
            &b""[..],
            b"hello",
            &[0, 0, 1],
            &[0, 0, 0, 1, 0x65, 0xff, 0xff, 0, 0, 1],
        ] {
            let _ = decoder.decode(bytes);
        }
        for cut in [5, 30, key.bytes.len() / 2] {
            let _ = decoder.decode(&key.bytes[..cut]);
        }
        let shown = decoder.decode(&key.bytes).unwrap().expect("a picture");
        assert!(likeness(&shown, &pattern(320, 240, 0)) > 22.0);
    }
}

#[test]
fn a_processor_prefers_h264() {
    let first = pattern(320, 240, 0).frame();
    let any = open_encoder(&setup(), &first).unwrap();
    // On a machine with a graphics card encoder that one wins.
    if any.name().starts_with("lib") {
        assert_eq!(any.name(), "libx264");
        assert!(!any.failures().is_empty());
    }
    let mut hevc = setup();
    hevc.codecs = vec![Codec::Hevc];
    if names().contains(&"libx265") {
        assert_eq!(open_encoder(&hevc, &first).unwrap().codec(), Codec::Hevc);
    }
    hevc.codecs.clear();
    assert!(matches!(
        open_encoder(&hevc, &first),
        Err(Error::Unsupported(_))
    ));
    assert!(open_encoder_named(&setup(), &first, "libnothing").is_err());
}

#[test]
fn a_shown_picture_outlives_its_decoder() {
    let mut encoder = encoder("libx264", &setup(), pattern(320, 240, 0));
    let mut decoder = decoder(&encoder);
    let shown: Vec<_> = (0..5)
        .map(|time| {
            let packet = encode(&mut encoder, pattern(320, 240, time), true);
            decoder.decode(&packet.bytes).unwrap().unwrap()
        })
        .collect();
    drop((encoder, decoder));
    // On another thread, as a window would.
    std::thread::spawn(move || {
        for (time, frame) in shown.iter().enumerate() {
            assert!(likeness(frame, &pattern(320, 240, time as u32)) > 22.0);
        }
    })
    .join()
    .unwrap();
}

#[test]
fn no_unit_is_lost_between_start_codes() {
    let bytes = [
        0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4, 5,
    ];
    let found: Vec<_> = units(&bytes).collect();
    assert_eq!(found, [&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 4, 5]]);
    let seen = look(Codec::H264, &bytes).unwrap();
    assert!(seen.key && seen.parameters);
    assert_eq!(look(Codec::H264, &bytes[1..]), Some(seen));
    assert_eq!(look(Codec::H264, &bytes[2..]), None);
}
