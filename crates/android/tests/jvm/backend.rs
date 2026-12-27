//! Uses a Kotlin backend the way a hosted session does.

use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use farhand_android::backend::Backend;
use farhand_android::error::{Error, Result};
use farhand_platform::{Copied, HostBackend};
use farhand_proto::{InputEvent, Key, PointerButton, ScreenId, SystemKey, TouchPhase};
use jni::Env;
use jni::objects::JObject;

use crate::{on_a_core_thread, samples};

const TIMEOUT: Duration = Duration::from_millis(250);

/// Every call once, on one core thread, and what came of each in words.
pub fn try_all(env: &mut Env<'_>, backend: &JObject<'_>) -> Result<Vec<String>> {
    let backend = Backend::new(env, backend)?;
    on_a_core_thread(move || {
        let mut said = vec![format!("screens {:?}", backend.screens())];
        said.extend(video(&backend));
        said.extend(audio(&backend));
        said.extend(input(&backend));
        said.extend(clipboard(&backend));
        said.push(format!("places {:?}", backend.places()));
        said.extend(dark(&backend));
        said
    })
}

/// Lit by itself, lit on a wish, and given up.
fn dark(backend: &Backend) -> Vec<String> {
    let mut said = Vec::new();
    for (turn, light) in [false, true, false].into_iter().enumerate() {
        let (told, hears) = channel();
        let on_light = Box::new(move |why| told.send(why).expect("the check waits"));
        let dark = match backend.darken(on_light) {
            Ok(dark) => dark,
            Err(error) => return vec![format!("darken {error:?}")],
        };
        if turn == 0 {
            said.push(format!(
                "lit {:?}",
                hears.recv().expect("it lights up by itself")
            ));
        }
        if light {
            dark.light();
        } else {
            drop(dark);
        }
        // Whatever was wanted is no news, and the thread that waits for some
        // has ended.
        assert!(hears.recv().is_err());
    }
    said
}

fn video(backend: &Backend) -> Vec<String> {
    let mut said = Vec::new();
    let mut source = match backend.open_video(&samples::request(Some((1280, 720)))) {
        Ok(source) => source,
        Err(error) => return vec![format!("open_video {error:?}")],
    };
    said.push(format!("video params {:?}", source.params()));
    source.request_key_frame();
    source.set_bitrate(5_000);
    source.set_paused(true);
    source.set_paused(false);
    for _ in 0..12 {
        said.push(match source.next(TIMEOUT) {
            Ok(None) => "no picture".into(),
            Ok(Some(picture)) => {
                let age = Instant::now() - picture.captured;
                let took = picture.encoded - picture.captured;
                let near = |time: Duration, millis: u64| {
                    time >= Duration::from_millis(millis)
                        && time < Duration::from_millis(millis + 200)
                };
                format!(
                    "picture {:?} key {} captured 20 ms ago {} encoded after 5 ms {}",
                    picture.bytes,
                    picture.key,
                    near(age, 20),
                    near(took, 5) && took < Duration::from_millis(6),
                )
            }
            Err(error) => format!("picture {error:?}"),
        });
    }
    said.push(format!("video params again {:?}", source.params()));
    said
}

fn audio(backend: &Backend) -> Vec<String> {
    let mut source = match backend.open_audio() {
        Ok(source) => source,
        Err(error) => return vec![format!("open_audio {error:?}")],
    };
    let mut said = vec![format!("audio params {:?}", source.params())];
    for _ in 0..2 {
        said.push(match source.next(TIMEOUT) {
            Ok(packet) => format!("sound {:?}", packet.map(|packet| packet.bytes)),
            Err(error) => format!("sound {error:?}"),
        });
    }
    said
}

fn input(backend: &Backend) -> Vec<String> {
    let mut sink = match backend.open_input() {
        Ok(sink) => sink,
        Err(error) => return vec![format!("open_input {error:?}")],
    };
    let events = [
        InputEvent::PointerTo {
            screen: ScreenId(u32::MAX),
            x: 0.25,
            y: 1.0,
        },
        InputEvent::PointerBy { dx: -3.5, dy: 4.0 },
        InputEvent::Button {
            button: PointerButton::Forward,
            down: true,
        },
        InputEvent::Scroll { dx: 0.0, dy: -1.0 },
        InputEvent::Touch {
            id: 255,
            phase: TouchPhase::Cancel,
            screen: ScreenId(1),
            x: 0.5,
            y: 0.75,
        },
        InputEvent::Key {
            key: Key::ENTER,
            down: false,
        },
        InputEvent::Text(samples::NAME.into()),
        InputEvent::System(SystemKey::SecureAttention),
        InputEvent::ReleaseAll,
    ];
    events
        .iter()
        .map(|event| format!("input {:?}", sink.send(event)))
        .collect()
}

fn clipboard(backend: &Backend) -> Vec<String> {
    let Some(clipboard) = backend.clipboard() else {
        return vec!["no clipboard".into()];
    };
    let (sender, copies) = std::sync::mpsc::channel();
    let watch = |mark: &'static str| {
        let sender = sender.clone();
        clipboard.watch(Box::new(move |copied| {
            let Copied::Content(content) = copied else {
                return;
            };
            // The checks end when nobody listens any more.
            let _ = sender.send(format!("{mark} {content:?}"));
        }))
    };
    let mut said = vec![format!("watch {:?}", watch("first"))];
    said.push(format!("watch {:?}", watch("second")));
    said.push(format!("set {:?}", clipboard.set(&samples::clipboard())));
    let files = ["/a/صورة.jpg", "/a/b"].map(PathBuf::from);
    said.push(format!("files {:?}", clipboard.set_files(&files)));
    drop(clipboard);
    // The core asks for it again each time, and still wants to hear.
    let again = backend.clipboard().map(|it| it.set(&samples::clipboard()));
    said.push(format!("set {again:?}"));
    said.extend(copies.try_iter());
    said
}

/// Reads `pictures` pictures and adds up their first bytes.
pub fn pump(env: &mut Env<'_>, backend: &JObject<'_>, pictures: i32) -> Result<i64> {
    let backend = Backend::new(env, backend)?;
    on_a_core_thread(move || {
        let failed = |error: farhand_platform::Error| Error::Text(error.to_string());
        let mut source = backend
            .open_video(&samples::request(None))
            .map_err(failed)?;
        let mut sum = 0;
        for _ in 0..pictures {
            let picture = source.next(TIMEOUT).map_err(failed)?;
            let picture = picture.ok_or_else(|| Error::Text("no picture came".into()))?;
            sum += picture.bytes.first().copied().map_or(0, i64::from);
        }
        Ok(sum)
    })?
}
