//! Every message as someone hostile could send it: at random, cut short, and
//! almost right. Reading one may fail and must do nothing else.

use std::io::Cursor;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::*;

/// The same numbers each time, so that a failure can be looked at.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, most: usize) -> usize {
        (self.next() % most as u64) as usize
    }

    fn bytes(&mut self, most: usize) -> Vec<u8> {
        (0..self.below(most)).map(|_| self.next() as u8).collect()
    }

    /// One to four small changes.
    fn change(&mut self, bytes: &mut Vec<u8>) {
        for _ in 0..=self.below(4) {
            let at = self.below(bytes.len().max(1));
            match self.below(5) {
                0 => bytes.truncate(at),
                1 => bytes.insert(at.min(bytes.len()), self.next() as u8),
                // The longest numbers, as lengths and as places.
                2 => {
                    let at = at.min(bytes.len());
                    bytes.splice(at..at, [0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
                }
                _ => {
                    if let Some(byte) = bytes.get_mut(at) {
                        *byte ^= 1 << self.below(8);
                    }
                }
            }
        }
    }
}

fn hurt<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(good: &[T]) {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let mut understood = 0;
    let mut try_it = |bytes: &[u8]| {
        if let Ok(message) = decode::<T>(bytes) {
            understood += 1;
            // What was understood can be said again, and means the same.
            // Numbers can be written in more than one way, and NaN is nobody's
            // equal, so the second reading is held against the third.
            let again = encode(&message).unwrap();
            let same: T = decode(&again).unwrap();
            assert_eq!(encode(&same).unwrap(), again);
        }
        let mut framed = (bytes.len() as u32).to_le_bytes().to_vec();
        framed.extend(bytes);
        let _ = read_frame::<T>(&mut Cursor::new(framed), MAX_MESSAGE);
        let _ = read_frame::<T>(&mut Cursor::new(bytes), MAX_MESSAGE);
    };
    for _ in 0..5_000 {
        try_it(&dice.bytes(80));
    }
    for message in good {
        let bytes = encode(message).unwrap();
        for end in 0..bytes.len().min(200) {
            try_it(&bytes[..end]);
        }
        for _ in 0..2_000 {
            let mut bytes = bytes.clone();
            dice.change(&mut bytes);
            try_it(&bytes);
        }
    }
    assert!(understood > 0, "nothing came near a message");
}

fn info() -> DeviceInfo {
    DeviceInfo {
        name: "هاتف".into(),
        platform: Platform::Android,
        app_version: "0.1.0".into(),
    }
}

fn screens() -> Vec<Screen> {
    let screen = |id| Screen {
        id: ScreenId(id),
        name: format!("DP-{id}"),
        width: 3840,
        height: 2160,
        primary: id == 0,
    };
    (0..3).map(screen).collect()
}

fn video() -> VideoParams {
    VideoParams {
        screen: ScreenId(1),
        codec: Codec::Hevc,
        width: 1920,
        height: 1080,
        fps: 60,
    }
}

#[test]
fn what_a_viewer_says() {
    let request = VideoRequest {
        screen: ScreenId(0),
        codecs: vec![Codec::Hevc, Codec::H264],
        fit: Some((1920, 1080)),
        max_fps: 60,
        max_kbps: 20_000,
    };
    hurt(&[
        ViewerMessage::Hello {
            protocol: PROTOCOL,
            info: info(),
        },
        ViewerMessage::StartVideo(request.clone()),
        ViewerMessage::Received { seq: u64::MAX },
        ViewerMessage::Ping { viewer_us: 1 << 40 },
        ViewerMessage::Bye,
        ViewerMessage::PickFiles,
        ViewerMessage::Power(PowerAct::Restart),
    ]);
    hurt(&[request]);
    hurt(&[info()]);
}

#[test]
fn what_a_host_says() {
    let reason = || String::from("The screen is locked.");
    let audio = AudioParams {
        sample_rate: 48_000,
        channels: 2,
        packet_us: 10_000,
    };
    hurt(&[
        HostMessage::Welcome {
            protocol: PROTOCOL,
            info: info(),
            rights: Rights::ALL,
            screens: screens(),
        },
        HostMessage::Screens(screens()),
        HostMessage::Rights(Rights::NONE),
        HostMessage::Video(video()),
        HostMessage::VideoStopped {
            screen: ScreenId(1),
            reason: reason(),
        },
        HostMessage::Audio(audio),
        HostMessage::AudioStopped { reason: reason() },
        HostMessage::Pong {
            viewer_us: 1,
            host_us: u64::MAX,
        },
        HostMessage::Refused { reason: reason() },
        HostMessage::End(EndReason::Stopped),
        HostMessage::PointerPicture(PointerPicture {
            width: 2,
            height: 2,
            hot: (1, 0),
            scale: 100,
            rgba: vec![7; 16],
        }),
    ]);
    hurt(&[video()]);
    hurt(&[audio]);
    hurt(&[PacketHeader {
        seq: 7,
        key: true,
        captured_us: 1 << 33,
        encoded_us: 1 << 34,
        sent_us: 1 << 35,
        len: 1 << 20,
    }]);
}

#[test]
fn what_comes_on_the_other_streams() {
    hurt(&[
        StreamKind::Input,
        StreamKind::Audio,
        StreamKind::Video,
        StreamKind::Clipboard,
        StreamKind::CopiedFiles,
        StreamKind::File,
        StreamKind::Folder,
    ]);
    hurt(&[
        FolderAsk::List("/home".into()),
        FolderAsk::Fetch(vec!["/home/a".into(), "C:\\b".into()]),
    ]);
    hurt(&[
        FolderAnswer::Folder {
            path: "/home".into(),
            parent: Some("/".into()),
        },
        FolderAnswer::Entries(vec![FolderEntry {
            name: "صورة.jpg".into(),
            path: "/home/صورة.jpg".into(),
            folder: false,
            size: 1 << 40,
        }]),
        FolderAnswer::End { cut: true },
        FolderAnswer::Coming(7),
        FolderAnswer::Refused("No.".into()),
        FolderAnswer::NotAllowed,
    ]);
    let place = |phase| InputEvent::Touch {
        id: 1,
        phase,
        screen: ScreenId(0),
        x: 0.5,
        y: f32::NAN,
    };
    hurt(&[
        place(TouchPhase::Down),
        InputEvent::PointerBy {
            dx: f32::INFINITY,
            dy: -1.0,
        },
        InputEvent::Key {
            key: Key::A,
            down: true,
        },
        InputEvent::Text("مرحبا".into()),
        InputEvent::System(SystemKey::Home),
        InputEvent::ReleaseAll,
    ]);
    hurt(&[ClipboardContent {
        text: Some("text".into()),
        html: Some("<b>text</b>".into()),
        png: Some(vec![0x89; 100]),
    }]);
    hurt(&[FileOffer {
        transfer: [1; 16],
        path: "a/b.txt".into(),
        size: 1 << 40,
        hash: [2; 32],
    }]);
    hurt(&[
        FileAnswer::From(1 << 40),
        FileAnswer::Have,
        FileAnswer::Refused,
        FileAnswer::NoSpace,
    ]);
    hurt(&[
        FileOutcome::Saved,
        FileOutcome::Damaged,
        FileOutcome::Failed("no".into()),
    ]);
}

/// A length that a message only claims doesn't get its memory.
#[test]
fn a_claimed_length_costs_nothing() {
    // `Screens` with 2^32 - 1 of them, and nothing after it.
    let claim = [1, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F];
    assert!(decode::<HostMessage>(&claim).is_err());
    // The same for a picture on the clipboard.
    let claim = [0, 0, 1, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F];
    assert!(decode::<ClipboardContent>(&claim).is_err());
}
