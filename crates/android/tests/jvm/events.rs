//! Tells a Kotlin app everything that the core can.

use farhand_android::error::{Error, Result};
use farhand_android::events::{AppEvents, Watcher};
use farhand_core::{ApprovalId, Event, Events, SessionId, TransferState, ViewerEvents};
use farhand_proto::{EndReason, PacketHeader, PointerLook, PointerPicture, ScreenId};
use jni::Env;
use jni::objects::JObject;

use crate::{on_a_core_thread, samples};

pub fn node(env: &mut Env<'_>, events: &JObject<'_>) -> Result<()> {
    let events = AppEvents::new(env, events)?;
    on_a_core_thread(move || {
        let all = [
            Event::Approval {
                id: ApprovalId(1),
                device: samples::device(),
                name: samples::NAME.into(),
            },
            Event::ApprovalOver(ApprovalId(1)),
            Event::Paired(samples::paired(None)),
            Event::PairingFailed("wrong code".into()),
            Event::PairingClosed,
            Event::DevicesChanged,
            Event::NearbyChanged,
            Event::SessionStarted(samples::session()),
            Event::SessionEnded {
                id: SessionId(u64::MAX),
                reason: EndReason::Unpaired,
            },
            Event::Transfer(samples::transfer(TransferState::Running)),
            Event::FilesWanted(samples::device()),
            Event::Notice("disk full".into()),
        ];
        for event in all {
            events.event(event);
        }
    })
}

pub fn viewer(env: &mut Env<'_>, events: &JObject<'_>) -> Result<()> {
    let events = Watcher::new(env, events)?;
    on_a_core_thread(move || {
        events.welcome(&samples::info(), &samples::rights(), &samples::screens());
        events.screens(&samples::screens());
        events.rights(&samples::rights());
        events.video(&samples::video());
        events.picture(&header(5, 4), &[1, 2, 3, 255]);
        events.picture(&header(6, 0), &[]);
        events.video_stopped("the screen went away");
        events.audio(&samples::audio());
        events.audio_packet(&[9, 8]);
        events.audio_stopped("muted");
        events.stats(&samples::stats());
        events.pointer(PointerLook::Help);
        events.pointer_picture(&PointerPicture {
            width: 2,
            height: 1,
            hot: (1, 0),
            scale: 150,
            rgba: vec![1, 2, 3, 4, 5, 6, 7, 255],
        });
        events.own_screen(None);
        events.own_screen(Some(ScreenId(2)));
        events.dark_screen(true);
        events.refused("not allowed");
        events.ended(EndReason::Version);
    })
}

fn header(seq: u64, len: u32) -> PacketHeader {
    PacketHeader {
        seq,
        key: seq % 2 == 1,
        captured_us: 0,
        encoded_us: 0,
        sent_us: 0,
        len,
    }
}

/// Shows `pictures` pictures. Each byte is the picture's number.
pub fn pump(env: &mut Env<'_>, events: &JObject<'_>, pictures: i32, size: i32) -> Result<()> {
    let events = Watcher::new(env, events)?;
    let size = usize::try_from(size).map_err(|error| Error::Text(error.to_string()))?;
    on_a_core_thread(move || {
        let mut bytes = vec![0; size];
        for seq in 0..u64::try_from(pictures).unwrap_or(0) {
            bytes.fill(seq.to_le_bytes()[0]);
            events.picture(&header(seq, 0), &bytes);
        }
    })
}
