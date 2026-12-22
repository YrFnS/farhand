//! What the PC plays, taken from the end of Windows' mixer.

use std::ptr::null_mut;
use std::thread::sleep;
use std::time::{Duration, Instant};

use farhand_platform::{CHANNELS, Result, SAMPLE_RATE, Sound, SoundCapture};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Owned, PCWSTR};

use crate::clock;
use crate::com::Com;
use crate::errors::failed;
use crate::quiet::Quiet;

/// How often to look whether people have switched to other speakers.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// Room for a fifth of a second, in Windows' units of 100 nanoseconds. It
/// adds no delay: sound is taken out as soon as it is there.
const BUFFER: i64 = 2_000_000;
/// "These samples are floating point numbers."
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

pub struct WindowsSound {
    /// `None` while the PC has no speakers, or between two of them.
    speakers: Option<Speakers>,
    looked: Instant,
    quiet: Quiet,
    devices: IMMDeviceEnumerator,
    _com: Com,
}

/// One output, being listened to.
struct Speakers {
    id: String,
    client: IAudioClient,
    packets: IAudioCaptureClient,
    arrived: Owned<HANDLE>,
}

impl WindowsSound {
    /// Works without speakers too, and waits for some.
    pub(crate) fn open() -> Result<Self> {
        let com = Com::new()?;
        // SAFETY: COM is ready on this thread, and the class and the
        // interface belong together.
        let devices: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|e| failed("Windows' sound isn't there", &e))?;
        let speakers = match current(&devices) {
            Ok(Some(device)) => Some(
                Speakers::listen(&device).map_err(|e| failed("the sound can't be captured", &e))?,
            ),
            Ok(None) => None,
            Err(why) => return Err(failed("Windows' sound isn't there", &why)),
        };
        Ok(Self {
            speakers,
            looked: Instant::now(),
            quiet: Quiet::from_the_start(),
            devices,
            _com: com,
        })
    }

    /// Goes over to the output that Windows uses now, if it is another.
    /// Whatever fails is tried again at the next look.
    fn follow(&mut self) {
        self.looked = Instant::now();
        let Ok(Some(device)) = current(&self.devices) else {
            self.speakers = None;
            return;
        };
        let same = self
            .speakers
            .as_ref()
            .is_some_and(|speakers| id(&device).is_ok_and(|id| id == speakers.id));
        if !same {
            self.speakers = Speakers::listen(&device).ok();
        }
    }
}

impl SoundCapture for WindowsSound {
    fn next(&mut self, timeout: Duration) -> Result<Option<Sound>> {
        let deadline = Instant::now() + timeout;
        loop {
            if self.looked.elapsed() >= LOOK_AGAIN {
                self.follow();
            }
            let now = Instant::now();
            let left = deadline.saturating_duration_since(now);
            let until_look = LOOK_AGAIN.saturating_sub(self.looked.elapsed());
            let Some(speakers) = &self.speakers else {
                if left.is_zero() {
                    return Ok(None);
                }
                sleep(left.min(until_look));
                continue;
            };
            match speakers.packet() {
                Ok(Some(sound)) => {
                    let samples = sound.samples.len() as f64;
                    let rate = f64::from(SAMPLE_RATE) * f64::from(CHANNELS);
                    let length = Duration::from_secs_f64(samples / rate);
                    if self.quiet.worth_sending(&sound.samples, length) {
                        return Ok(Some(sound));
                    }
                }
                Ok(None) if left.is_zero() => return Ok(None),
                Ok(None) => speakers.wait(left.min(until_look)),
                // Unplugged, or its settings changed. Look at once, but only
                // once: after that `speakers` is gone or new.
                Err(_) => {
                    self.speakers = None;
                    self.follow();
                }
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
        }
    }
}

/// The output that programs play to, if there is any.
fn current(devices: &IMMDeviceEnumerator) -> windows::core::Result<Option<IMMDevice>> {
    // SAFETY: takes numbers.
    match unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) } {
        Ok(device) => Ok(Some(device)),
        Err(why) if why.code() == ERROR_NOT_FOUND.to_hresult() => Ok(None),
        Err(why) => Err(why),
    }
}

fn id(device: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: the call gives a text of ours to free, which happens after it
    // was copied.
    unsafe {
        let id = device.GetId()?;
        let copy = id.to_string();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok(copy?)
    }
}

impl Speakers {
    fn listen(device: &IMMDevice) -> windows::core::Result<Self> {
        let channels = u16::from(CHANNELS);
        let frame = channels * size_of::<f32>() as u16;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: channels,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(frame),
            nBlockAlign: frame,
            wBitsPerSample: 8 * size_of::<f32>() as u16,
            cbSize: 0,
        };
        // Whatever the speakers run at, Windows turns it into `format`.
        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
            | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // SAFETY: `format` is whole and outlives the call that reads it, and
        // the event outlives the client, which is dropped before it.
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                BUFFER,
                0,
                &raw const format,
                None,
            )?;
            let arrived = Owned::new(CreateEventW(None, false, false, PCWSTR::null())?);
            client.SetEventHandle(*arrived)?;
            let packets = client.GetService()?;
            client.Start()?;
            Ok(Self {
                id: id(device)?,
                client,
                packets,
                arrived,
            })
        }
    }

    /// Until there may be another packet. Nothing comes while nothing plays.
    fn wait(&self, timeout: Duration) {
        let millis = u32::try_from(timeout.as_nanos().div_ceil(1_000_000)).unwrap_or(60_000);
        // SAFETY: the event is open for as long as `self`. Whether it came or
        // the time ran out shows at the next look for a packet.
        _ = unsafe { WaitForSingleObject(*self.arrived, millis) };
    }

    /// The oldest packet that is waiting, about 10 milliseconds long.
    fn packet(&self) -> windows::core::Result<Option<Sound>> {
        // SAFETY: all pointers are to live places. The samples are read
        // before the packet is given back, and exactly as many as there are.
        unsafe {
            if self.packets.GetNextPacketSize()? == 0 {
                return Ok(None);
            }
            let (mut start, mut frames, mut flags, mut time) = (null_mut(), 0, 0, 0);
            self.packets.GetBuffer(
                &raw mut start,
                &raw mut frames,
                &raw mut flags,
                None,
                Some(&raw mut time),
            )?;
            let count = frames as usize * usize::from(CHANNELS);
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            let samples = if silent || start.is_null() {
                vec![0.0; count]
            } else {
                std::slice::from_raw_parts(start.cast::<f32>(), count).to_vec()
            };
            self.packets.ReleaseBuffer(frames)?;
            Ok(Some(Sound {
                captured: clock::at_hundred_nanos(time),
                samples,
            }))
        }
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        // SAFETY: takes nothing.
        _ = unsafe { self.client.Stop() };
    }
}
