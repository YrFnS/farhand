use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use farhand_proto::VideoRequest;

use super::flow::{Answer, Flow};
use super::pointer::Hand;
use crate::util::lock;
use crate::wanted::Wanted;

/// What the session tells the video thread.
pub(crate) struct VideoDesk {
    pub(super) wanted: Wanted<VideoRequest>,
    pub(super) key: AtomicBool,
    /// The viewer draws the pointer itself.
    pub(super) pointer_apart: AtomicBool,
    /// What the viewer does with the pointer here.
    pub(crate) hand: Hand,
    pub(super) flow: Mutex<Answers>,
}

pub(super) struct Answers {
    pub flow: Flow,
    /// Came in since the thread last looked. At most as many as were sent.
    pub new: Vec<Answer>,
}

impl VideoDesk {
    pub(crate) fn new() -> Self {
        Self {
            wanted: Wanted::new(),
            key: AtomicBool::new(false),
            pointer_apart: AtomicBool::new(false),
            hand: Hand::default(),
            flow: Mutex::new(Answers {
                flow: Flow::new(Instant::now()),
                new: Vec::new(),
            }),
        }
    }

    pub(crate) fn start(&self, request: VideoRequest) {
        self.wanted.set(Some(request));
    }

    pub(crate) fn stop(&self) {
        self.wanted.set(None);
    }

    pub(crate) fn close(&self) {
        self.wanted.close();
    }

    pub(crate) fn key_frame(&self) {
        self.key.store(true, Ordering::Relaxed);
        self.wanted.poke();
    }

    pub(crate) fn set_pointer_apart(&self, apart: bool) {
        self.pointer_apart.store(apart, Ordering::Relaxed);
        self.wanted.poke();
    }

    pub(crate) fn received(&self, seq: u64) {
        let mut answers = lock(&self.flow);
        if let Some(answer) = answers.flow.answered(seq, Instant::now()) {
            answers.new.push(answer);
            drop(answers);
            self.wanted.poke();
        }
    }

    /// Something the thread checks has changed, such as the rights.
    pub(crate) fn wake(&self) {
        self.wanted.poke();
    }
}
