//! Stand-ins for a node behind a handle, to close at bad moments.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use farhand_android::error::{Error, Result};
use farhand_android::events::AppEvents;
use farhand_android::handles::{Owned, Registry};
use farhand_core::{ApprovalId, Event, Events};
use jni::Env;
use jni::objects::JObject;

static THINGS: Registry<Owned<Thing>> = Registry::new();
static LIVING: AtomicI64 = AtomicI64::new(0);

/// Waits for its thread as it ends, as a node does.
struct Thing {
    gone: AtomicBool,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Thing {
    fn new(stop: Arc<AtomicBool>, worker: Option<JoinHandle<()>>) -> Self {
        LIVING.fetch_add(1, Ordering::SeqCst);
        Self {
            gone: AtomicBool::new(false),
            stop,
            worker,
        }
    }
}

impl Drop for Thing {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::SeqCst);
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            worker.join().expect("the worker doesn't panic");
        }
        LIVING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn open() -> i64 {
    THINGS.open(Owned::new(Thing::new(Arc::default(), None)))
}

pub fn using(handle: i64, micros: i64) -> Result<()> {
    let closed = || Error::Text("that thing is closed".into());
    let thing = THINGS.get(handle).ok_or_else(closed)?;
    let end = Instant::now() + Duration::from_micros(micros.unsigned_abs());
    while Instant::now() < end {
        assert!(!thing.gone.load(Ordering::SeqCst), "it ended while in use");
        std::hint::spin_loop();
    }
    Ok(())
}

pub fn close(handle: i64) -> Result<()> {
    if THINGS.close(handle) {
        return Ok(());
    }
    Err(Error::Text("there never was such a thing".into()))
}

pub fn living() -> i64 {
    LIVING.load(Ordering::SeqCst)
}

/// Its thread calls Kotlin over and over with its own handle, so that Kotlin
/// can close it from inside the call.
pub fn open_caller(env: &mut Env<'_>, events: &JObject<'_>) -> Result<i64> {
    let events = AppEvents::new(env, events)?;
    let stop = Arc::<AtomicBool>::default();
    let handle = Arc::<OnceLock<i64>>::default();
    let worker = std::thread::spawn({
        let (stop, handle) = (stop.clone(), handle.clone());
        move || {
            while !stop.load(Ordering::SeqCst) {
                if let Some(handle) = handle.get() {
                    events.event(Event::ApprovalOver(ApprovalId(handle.cast_unsigned())));
                }
                std::thread::yield_now();
            }
        }
    });
    let opened = THINGS.open(Owned::new(Thing::new(stop, Some(worker))));
    let _ = handle.set(opened);
    Ok(opened)
}
