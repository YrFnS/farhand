use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use tokio::sync::oneshot;

use crate::util::lock;

/// A media thread that starts when it is first needed. The session can wait
/// for its end without blocking the runtime.
pub(crate) struct Worker {
    name: &'static str,
    state: Mutex<State>,
}

enum State {
    Idle(Box<dyn FnOnce() + Send>),
    Running(oneshot::Receiver<()>),
    Gone,
}

/// The parts of a system that threads wait in promise to come back within
/// their time-outs. One that doesn't is left behind rather than waited for
/// forever.
const PATIENCE: Duration = Duration::from_secs(2);

impl Worker {
    pub(crate) fn new(name: &'static str, work: impl FnOnce() + Send + 'static) -> Self {
        Self {
            name,
            state: Mutex::new(State::Idle(Box::new(work))),
        }
    }

    pub(crate) fn start(&self) {
        let mut state = lock(&self.state);
        if !matches!(*state, State::Idle(_)) {
            return;
        }
        if let State::Idle(work) = std::mem::replace(&mut *state, State::Gone) {
            let (done, end) = oneshot::channel::<()>();
            let thread = thread::Builder::new()
                .name(String::from(self.name))
                .spawn(move || {
                    // Dropped last, whether `work` returns or panics.
                    let _done = done;
                    work();
                });
            if thread.is_ok() {
                *state = State::Running(end);
            }
        }
    }

    /// Waits until the thread has ended, if it ever ran. Whoever calls this
    /// has told it to.
    pub(crate) async fn ended(&self) {
        let state = std::mem::replace(&mut *lock(&self.state), State::Gone);
        if let State::Running(end) = state {
            let _ = tokio::time::timeout(PATIENCE, end).await;
        }
    }
}
