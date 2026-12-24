//! What the PC plays, through PipeWire. It hands over what the default output
//! gets, and its session manager moves us along when the person picks another.

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use farhand_platform::{CHANNELS, Error, Result, SAMPLE_RATE, Sound, SoundCapture};
use pipewire::context::ContextRc;
use pipewire::main_loop::MainLoopRc;
use pipewire::properties::properties;
use pipewire::spa::param::ParamType;
use pipewire::spa::param::audio::{AudioFormat, AudioInfoRaw};
use pipewire::spa::pod::serialize::PodSerializer;
use pipewire::spa::pod::{Object, Pod, Value};
use pipewire::spa::utils::{Direction, SpaTypes};
use pipewire::stream::{Stream, StreamBox, StreamFlags, StreamState};
use pipewire::{channel, keys};

use crate::place::Place;

/// How much sound arrives at once: 10 ms, half a packet for the encoder.
const PIECE: &str = "480/48000";
/// Sound older than this is late. What came first goes first then.
const MOST_WAITING: usize = 200 * SAMPLES_PER_MS;
const SAMPLES_PER_MS: usize = SAMPLE_RATE as usize / 1000 * CHANNELS as usize;
/// A pause this long is silence. A shorter one belongs to the music.
const PAUSE: Duration = Duration::from_millis(500);
const START: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Heard {
    pieces: VecDeque<Sound>,
    samples: usize,
    last_loud: Option<Instant>,
    /// Why it stopped.
    over: Option<String>,
}

#[derive(Default)]
struct Ear {
    heard: Mutex<Heard>,
    news: Condvar,
}

impl Ear {
    fn hear(&self, bytes: &[u8]) {
        let captured = Instant::now();
        let samples: Vec<f32> = bytes
            .as_chunks()
            .0
            .iter()
            .map(|sample| f32::from_le_bytes(*sample))
            .collect();
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        if samples.iter().any(|sample| *sample != 0.0) {
            heard.last_loud = Some(captured);
        } else if heard.last_loud.is_none_or(|last| captured - last > PAUSE) {
            return;
        }
        heard.samples += samples.len();
        heard.pieces.push_back(Sound { captured, samples });
        while heard.samples > MOST_WAITING {
            let Some(old) = heard.pieces.pop_front() else {
                break;
            };
            heard.samples -= old.samples.len();
        }
        drop(heard);
        self.news.notify_one();
    }

    fn end(&self, why: String) {
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        heard.over.get_or_insert(why);
        drop(heard);
        self.news.notify_one();
    }

    fn next(&self, timeout: Duration) -> Result<Option<Sound>> {
        let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut heard, _) = self
            .news
            .wait_timeout_while(heard, timeout, |heard| {
                heard.pieces.is_empty() && heard.over.is_none()
            })
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(sound) = heard.pieces.pop_front() {
            heard.samples -= sound.samples.len();
            return Ok(Some(sound));
        }
        match &heard.over {
            Some(why) => Err(Error::Lost(why.clone())),
            None => Ok(None),
        }
    }
}

struct Stop;

pub struct PipeWireSound {
    ear: Arc<Ear>,
    stop: channel::Sender<Stop>,
    thread: Option<JoinHandle<()>>,
}

impl PipeWireSound {
    pub(crate) fn open(place: &Place) -> Result<Self> {
        let ear = Arc::new(Ear::default());
        let (stop, stopped) = channel::channel();
        let (started, start) = sync_channel(1);
        let (thread_ear, remote) = (ear.clone(), place.pipewire.clone());
        let thread = Builder::new()
            .name("sound".into())
            .spawn(move || {
                let result = listen(&thread_ear, stopped, remote.as_deref(), &started);
                if let Err(e) = result {
                    // One of the two gets it, by how far it came.
                    _ = started.try_send(Err(e.to_string()));
                    thread_ear.end(format!("The PC's sound stopped: {e}."));
                }
            })
            .map_err(|e| Error::Failed(format!("The PC's sound can't start: {e}.")))?;
        let sound = Self {
            ear,
            stop,
            thread: Some(thread),
        };
        match start.recv_timeout(START) {
            Ok(Ok(())) => Ok(sound),
            Ok(Err(e)) => Err(Error::Unsupported(format!(
                "The PC's sound can't be heard: PipeWire doesn't answer ({e}). Install pipewire \
                 and wireplumber and sign in again."
            ))),
            Err(_) => Err(Error::Failed("PipeWire doesn't respond.".into())),
        }
    }
}

impl SoundCapture for PipeWireSound {
    fn next(&mut self, timeout: Duration) -> Result<Option<Sound>> {
        self.ear.next(timeout)
    }
}

impl Drop for PipeWireSound {
    fn drop(&mut self) {
        _ = self.stop.send(Stop);
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

/// Runs PipeWire's loop until it is told to stop or the connection ends.
fn listen(
    ear: &Arc<Ear>,
    stopped: channel::Receiver<Stop>,
    remote: Option<&Path>,
    started: &SyncSender<Result<(), String>>,
) -> Result<(), pipewire::Error> {
    pipewire::init();
    let main = MainLoopRc::new(None)?;
    let quit = main.clone();
    let _stop = stopped.attach(main.loop_(), move |_| quit.quit());
    let context = ContextRc::new(&main, None)?;
    let remote =
        remote.map(|path| properties! { *keys::REMOTE_NAME => path.to_string_lossy().as_ref() });
    let core = context.connect_rc(remote)?;
    let (quit, core_ear) = (main.clone(), ear.clone());
    let _errors = core
        .add_listener_local()
        .error(move |object, _, _, why| {
            // Errors of other objects are the stream's to tell.
            if object == pipewire::core::PW_ID_CORE {
                core_ear.end(format!("The PC's sound stopped: {why}."));
                quit.quit();
            }
        })
        .register();
    let stream = StreamBox::new(
        &core,
        "farhand",
        properties! {
            *keys::APP_NAME => "farhand",
            *keys::NODE_NAME => "farhand",
            *keys::MEDIA_TYPE => "Audio",
            *keys::MEDIA_CATEGORY => "Capture",
            *keys::MEDIA_ROLE => "Screen",
            *keys::NODE_LATENCY => PIECE,
            // What an output plays, not what a microphone hears.
            *keys::STREAM_CAPTURE_SINK => "true",
            // Lets the output sleep while nothing plays.
            *keys::NODE_PASSIVE => "true",
        },
    )?;
    let (quit, state_ear) = (Rc::new(main.clone()), ear.clone());
    let _listener = stream
        .add_local_listener_with_user_data(ear.clone())
        .state_changed(move |_, _, _, new| {
            if let StreamState::Error(why) = new {
                state_ear.end(format!("The PC's sound stopped: {why}."));
                quit.quit();
            }
        })
        .process(|stream, ear| take(stream, ear))
        .register()?;
    let format = format();
    let mut params: Vec<&Pod> = Pod::from_bytes(&format).into_iter().collect();
    // Without the flag for a real-time thread, `process` runs here, where it
    // may wait for memory and locks.
    stream.connect(
        Direction::Input,
        None,
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    _ = started.try_send(Ok(()));
    main.run();
    Ok(())
}

fn take(stream: &Stream, ear: &Ear) {
    while let Some(mut buffer) = stream.dequeue_buffer() {
        let Some(data) = buffer.datas_mut().first_mut() else {
            continue;
        };
        let (offset, size) = (data.chunk().offset() as usize, data.chunk().size() as usize);
        if let Some(bytes) = data
            .data()
            .and_then(|bytes| bytes.get(offset..offset.checked_add(size)?))
            .filter(|bytes| !bytes.is_empty())
        {
            ear.hear(bytes);
        }
    }
}

/// The one format farhand uses. PipeWire converts from what the output has.
fn format() -> Vec<u8> {
    /// `SPA_AUDIO_CHANNEL_FL` and `SPA_AUDIO_CHANNEL_FR`.
    const LEFT_RIGHT: [u32; 2] = [3, 4];
    let mut info = AudioInfoRaw::new();
    info.set_format(AudioFormat::F32LE);
    info.set_rate(SAMPLE_RATE);
    info.set_channels(CHANNELS.into());
    let mut position = info.position();
    position[..2].copy_from_slice(&LEFT_RIGHT);
    info.set_position(position);
    let object = Value::Object(Object {
        type_: SpaTypes::ObjectParamFormat.as_raw(),
        id: ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    });
    PodSerializer::serialize(Cursor::new(Vec::new()), &object)
        .map(|(cursor, _)| cursor.into_inner())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "sound_tests.rs"]
mod tests;
