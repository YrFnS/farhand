use std::io::Cursor;

use super::*;
use crate::{
    ClipboardContent, Codec, CopiedFile, CopiedFiles, DeviceId, DeviceInfo, FolderAnswer,
    FolderAsk, FolderEntry, HostMessage, InputEvent, Key, MacAddress, Platform, PointerLook,
    PointerPicture, PowerAct, Reach, Rights, ScreenId, ScreenShape, StreamKind, VideoRequest,
    ViewerMessage, WakeTarget,
};

#[test]
fn a_message_survives_the_trip() {
    let hello = ViewerMessage::Hello {
        protocol: crate::PROTOCOL,
        info: DeviceInfo {
            name: "هاتف".into(),
            platform: Platform::Android,
            app_version: "0.1.0".into(),
        },
    };
    let mut wire = Vec::new();
    write_frame(&mut wire, &hello, MAX_MESSAGE).unwrap();
    let back: ViewerMessage = read_frame(&mut Cursor::new(wire), MAX_MESSAGE).unwrap();
    assert_eq!(back, hello);
}

/// The bytes are the contract between two versions of the app. If this
/// fails, the wire changed: raise `PROTOCOL` and write the new bytes here.
#[test]
fn the_wire_format_is_pinned() {
    let bytes = |m: &InputEvent| encode(m).unwrap();
    assert_eq!(
        bytes(&InputEvent::PointerTo {
            screen: ScreenId(1),
            x: 0.5,
            y: 1.0
        }),
        [0, 1, 0, 0, 0, 0x3f, 0, 0, 0x80, 0x3f]
    );
    assert_eq!(
        bytes(&InputEvent::Key {
            key: Key::A,
            down: true
        }),
        [5, 4, 1]
    );
    assert_eq!(bytes(&InputEvent::ReleaseAll), [8]);
    let request = ViewerMessage::StartVideo(VideoRequest {
        screen: ScreenId(0),
        codecs: vec![Codec::Hevc, Codec::H264],
        fit: None,
        max_fps: 60,
        max_kbps: 20_000,
    });
    assert_eq!(
        encode(&request).unwrap(),
        [1, 0, 2, 1, 0, 0, 60, 0xa0, 0x9c, 1]
    );
    let copied = CopiedFiles(vec![CopiedFile {
        path: "a/b".into(),
        size: 300,
    }]);
    assert_eq!(encode(&copied).unwrap(), [1, 3, b'a', b'/', b'b', 0xac, 2]);
    assert_eq!(encode(&StreamKind::CopiedFiles).unwrap(), [4]);
    assert_eq!(encode(&StreamKind::File).unwrap(), [5]);
    assert_eq!(encode(&StreamKind::Folder).unwrap(), [6]);
    let ask = encode(&FolderAsk::List("/a".into())).unwrap();
    assert_eq!(ask, [0, 2, b'/', b'a']);
    let ask = encode(&FolderAsk::Fetch(vec!["/a".into()])).unwrap();
    assert_eq!(ask, [1, 1, 2, b'/', b'a']);
    let entries = FolderAnswer::Entries(vec![FolderEntry {
        name: "a".into(),
        path: "/a".into(),
        folder: true,
        size: 300,
    }]);
    let bytes = [1, 1, 1, b'a', 2, b'/', b'a', 1, 0xac, 2];
    assert_eq!(encode(&entries).unwrap(), bytes);
    assert_eq!(encode(&FolderAnswer::Coming(3)).unwrap(), [3, 3]);
    assert_eq!(encode(&FolderAnswer::NotAllowed).unwrap(), [5]);
    assert_eq!(encode(&Rights::FIRST).unwrap(), [1, 1, 1, 1, 1, 0]);
    let reach = Reach {
        relays: vec!["ab".into()],
        wake: vec![WakeTarget {
            mac: MacAddress([2, 3, 4, 5, 6, 7]),
            broadcast: vec![[192, 168, 1, 255].into()],
        }],
    };
    let bytes = [1, 2, b'a', b'b', 1, 2, 3, 4, 5, 6, 7, 1, 192, 168, 1, 255];
    let host = encode(&HostMessage::Reach(reach.clone())).unwrap();
    assert_eq!(host, [&[10][..], &bytes].concat());
    let viewer = encode(&ViewerMessage::Reach(reach)).unwrap();
    assert_eq!(viewer, [&[9][..], &bytes].concat());
    let apart = encode(&ViewerMessage::PointerApart(true)).unwrap();
    assert_eq!(apart, [10, 1]);
    let look = encode(&HostMessage::Pointer(PointerLook::Help)).unwrap();
    assert_eq!(look, [11, 13]);
    let shape = ScreenShape {
        width: 1080,
        height: 2400,
        scale: 200,
        fps: 60,
    };
    let own = encode(&ViewerMessage::OwnScreen(Some(shape))).unwrap();
    assert_eq!(own, [11, 1, 0xb8, 8, 0xe0, 18, 0xc8, 1, 60]);
    let own = encode(&HostMessage::OwnScreen(Some(ScreenId(2)))).unwrap();
    assert_eq!(own, [12, 1, 2]);
    let picture = encode(&HostMessage::PointerPicture(PointerPicture {
        width: 1,
        height: 1,
        hot: (0, 0),
        scale: 150,
        rgba: vec![1, 2, 3, 4],
    }));
    assert_eq!(picture.unwrap(), [13, 1, 1, 0, 0, 0x96, 1, 4, 1, 2, 3, 4]);
    assert_eq!(encode(&ViewerMessage::PickFiles).unwrap(), [12]);
    let restart = encode(&ViewerMessage::Power(PowerAct::Restart)).unwrap();
    assert_eq!(restart, [13, 1]);
    let dark = encode(&ViewerMessage::DarkScreen(true)).unwrap();
    assert_eq!(dark, [14, 1]);
    let dark = encode(&HostMessage::DarkScreen(true)).unwrap();
    assert_eq!(dark, [14, 1]);
}

#[test]
fn a_length_over_the_limit_is_refused_before_it_is_read() {
    let mut wire = Cursor::new(u32::MAX.to_le_bytes());
    let result = read_frame::<ViewerMessage>(&mut wire, MAX_MESSAGE);
    assert!(matches!(result, Err(FrameError::TooLarge(_))));
    let big = ClipboardContent::text("x".repeat(MAX_MESSAGE));
    let result = write_frame(&mut Vec::new(), &big, MAX_MESSAGE);
    assert!(matches!(result, Err(FrameError::TooLarge(_))));
}

#[test]
fn leftovers_and_nonsense_are_errors() {
    let mut bytes = encode(&InputEvent::ReleaseAll).unwrap();
    bytes.push(0);
    assert!(decode::<InputEvent>(&bytes).is_err());
    assert!(decode::<InputEvent>(&[200]).is_err());
}

#[test]
fn a_device_id_reads_back_from_its_text() {
    let id = DeviceId(std::array::from_fn(|i| i as u8 * 7));
    assert_eq!(id.to_string().parse(), Ok(id));
    assert!("é".repeat(32).parse::<DeviceId>().is_err());
    assert!("00".parse::<DeviceId>().is_err());
}

#[test]
fn no_two_keys_share_a_number() {
    let mut numbers: Vec<_> = Key::NAMED.iter().map(|(_, key)| key).collect();
    numbers.sort();
    numbers.dedup();
    assert_eq!(numbers.len(), Key::NAMED.len());
}

#[test]
fn the_largest_pointer_fits_in_a_message() {
    let side = PointerPicture::MOST;
    let mut picture = PointerPicture {
        width: side,
        height: side,
        hot: (0, side - 1),
        scale: 1000,
        rgba: vec![0xFF; usize::from(side) * usize::from(side) * 4],
    };
    assert!(picture.is_sound());
    let wire = encode(&HostMessage::PointerPicture(picture.clone())).unwrap();
    assert!(wire.len() <= MAX_MESSAGE);
    picture.hot.1 = side;
    assert!(!picture.is_sound());
    picture.hot.1 = 0;
    picture.rgba.pop();
    assert!(!picture.is_sound());
}
