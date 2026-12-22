//! Real fingers, through the touch screen that Windows lets a program make
//! up. One thread owns it: Windows forgets a finger it doesn't hear of for a
//! moment, so somebody has to repeat the ones that lie still.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::thread::{JoinHandle, sleep};
use std::time::Duration;

use farhand_platform::{Error, Result};
use farhand_proto::TouchPhase;
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_NOT_READY, POINT, RECT};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Controls::{
    HSYNTHETICPOINTERDEVICE, POINTER_FEEDBACK_DEFAULT, POINTER_FEEDBACK_MODE, POINTER_TYPE_INFO,
    POINTER_TYPE_INFO_0,
};
use windows::Win32::UI::Input::Pointer::{
    POINTER_FLAG_CANCELED, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE,
    POINTER_FLAG_UP, POINTER_FLAG_UPDATE, POINTER_INFO, POINTER_TOUCH_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    POINTER_INPUT_TYPE, PT_TOUCH, TOUCH_MASK_CONTACTAREA, TOUCH_MASK_ORIENTATION,
    TOUCH_MASK_PRESSURE,
};
use windows::core::{BOOL, PCSTR, s, w};

use super::blocked;
use super::fingers::{Contact, Finger, Fingers, MOST};
use crate::errors::failed;

/// Windows gives a finger up after about a tenth of a second.
const REPEAT: Duration = Duration::from_millis(40);

struct Event {
    id: u8,
    phase: TouchPhase,
    at: (i32, i32),
    answer: SyncSender<Result<()>>,
}

pub struct Touch {
    /// Taken only by `drop`, which ends the thread.
    events: Option<Sender<Event>>,
    thread: Option<JoinHandle<()>>,
}

impl Touch {
    /// `Unsupported` where Windows has no made-up touch screens.
    pub fn open() -> Result<Self> {
        let (events, incoming) = channel();
        let (opened, ready) = sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("touch".into())
            .spawn(move || match Device::open() {
                Ok(device) => {
                    _ = opened.send(Ok(()));
                    run(&device, &incoming);
                }
                Err(why) => _ = opened.send(Err(why)),
            })
            .map_err(|e| Error::Failed(format!("the touch thread did not start: {e}")))?;
        ready.recv().unwrap_or_else(|_| Err(gone()))?;
        Ok(Self {
            events: Some(events),
            thread: Some(thread),
        })
    }

    /// `at` is a pixel, counted from the top left corner of the desktop.
    pub fn send(&self, id: u8, phase: TouchPhase, at: (i32, i32)) -> Result<()> {
        let (answer, done) = sync_channel(1);
        let event = Event {
            id,
            phase,
            at,
            answer,
        };
        let sent = self.events.as_ref().map(|events| events.send(event));
        match sent {
            Some(Ok(())) => done.recv().unwrap_or_else(|_| Err(gone())),
            _ => Err(gone()),
        }
    }
}

fn gone() -> Error {
    Error::Failed("the touch thread stopped".into())
}

impl Drop for Touch {
    fn drop(&mut self) {
        // The thread lets go of every finger once nobody can send any more.
        self.events = None;
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

fn run(device: &Device, events: &Receiver<Event>) {
    let mut fingers = Fingers::default();
    loop {
        let still = fingers.still_there();
        let event = if still.is_empty() {
            events.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            events.recv_timeout(REPEAT)
        };
        match event {
            Ok(event) => {
                let report = fingers.report(event.id, event.phase, event.at);
                _ = event.answer.send(device.report(&report));
            }
            Err(RecvTimeoutError::Timeout) => {
                // The next movement tells people if it doesn't work.
                _ = device.report(&still);
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    _ = device.report(&fingers.cancel_all());
}

type Create = unsafe extern "system" fn(
    POINTER_INPUT_TYPE,
    u32,
    POINTER_FEEDBACK_MODE,
) -> HSYNTHETICPOINTERDEVICE;
type Inject =
    unsafe extern "system" fn(HSYNTHETICPOINTERDEVICE, *const POINTER_TYPE_INFO, u32) -> BOOL;
type Destroy = unsafe extern "system" fn(HSYNTHETICPOINTERDEVICE);

struct Device {
    handle: HSYNTHETICPOINTERDEVICE,
    inject: Inject,
    destroy: Destroy,
}

impl Device {
    /// Looks the calls up as it goes. A program that names them the ordinary
    /// way doesn't start at all where one is missing, as under Wine.
    fn open() -> Result<Self> {
        // SAFETY: the types above are those of user32's functions of these
        // names in Microsoft's documentation, and user32 is never unloaded.
        let (create, inject, destroy) = unsafe {
            (
                find::<Create>(s!("CreateSyntheticPointerDevice")),
                find::<Inject>(s!("InjectSyntheticPointerInput")),
                find::<Destroy>(s!("DestroySyntheticPointerDevice")),
            )
        };
        let (Some(create), Some(inject), Some(destroy)) = (create, inject, destroy) else {
            return Err(Error::Unsupported(
                "this Windows has no touch input for programs".into(),
            ));
        };
        // SAFETY: takes numbers.
        let handle = unsafe { create(PT_TOUCH, MOST as u32, POINTER_FEEDBACK_DEFAULT) };
        if handle.is_invalid() {
            let why = windows::core::Error::from_thread();
            return Err(failed("Windows made no touch screen", &why));
        }
        Ok(Self {
            handle,
            inject,
            destroy,
        })
    }

    fn report(&self, fingers: &[Finger]) -> Result<()> {
        if fingers.is_empty() {
            return Ok(());
        }
        let contacts: Vec<_> = fingers.iter().map(contact).collect();
        for _ in 0..5 {
            // SAFETY: the pointer and the count are those of `contacts`, each
            // made whole by `contact`, and the handle is open until `drop`.
            let done =
                unsafe { (self.inject)(self.handle, contacts.as_ptr(), contacts.len() as u32) };
            if done.as_bool() {
                return Ok(());
            }
            let why = windows::core::Error::from_thread();
            if why.code() == ERROR_ACCESS_DENIED.to_hresult() {
                return Err(blocked::refused());
            }
            // Two reports came too close together for it.
            if why.code() != ERROR_NOT_READY.to_hresult() {
                return Err(failed("Windows took no touch", &why));
            }
            sleep(Duration::from_millis(1));
        }
        Err(Error::Failed("Windows is too busy to take touches".into()))
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: the handle came from `open` and this is its only owner.
        unsafe { (self.destroy)(self.handle) };
    }
}

/// # Safety
/// `F` must be the type of the function of that name in user32.
unsafe fn find<F: Copy>(name: PCSTR) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    // SAFETY: the names are constants with a zero at their end.
    let function = unsafe { GetProcAddress(GetModuleHandleW(w!("user32.dll")).ok()?, name) }?;
    // SAFETY: both are plain function pointers, and the caller vouches for
    // what is behind this one.
    Some(unsafe { std::mem::transmute_copy(&function) })
}

fn contact(finger: &Finger) -> POINTER_TYPE_INFO {
    let here = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
    let flags = match finger.contact {
        Contact::Down => here | POINTER_FLAG_DOWN,
        Contact::Held => here | POINTER_FLAG_UPDATE,
        Contact::Up => POINTER_FLAG_UP,
        Contact::Cancelled => POINTER_FLAG_UP | POINTER_FLAG_CANCELED,
    };
    let (x, y) = finger.at;
    let touch = POINTER_TOUCH_INFO {
        pointerInfo: POINTER_INFO {
            pointerType: PT_TOUCH,
            pointerId: finger.slot,
            pointerFlags: flags,
            ptPixelLocation: POINT { x, y },
            ..POINTER_INFO::default()
        },
        touchMask: TOUCH_MASK_CONTACTAREA | TOUCH_MASK_ORIENTATION | TOUCH_MASK_PRESSURE,
        // A small finger, upright, pressing as hard as most.
        rcContact: RECT {
            left: x - 2,
            top: y - 2,
            right: x + 2,
            bottom: y + 2,
        },
        orientation: 90,
        pressure: 512,
        ..POINTER_TOUCH_INFO::default()
    };
    POINTER_TYPE_INFO {
        r#type: PT_TOUCH,
        Anonymous: POINTER_TYPE_INFO_0 { touchInfo: touch },
    }
}
