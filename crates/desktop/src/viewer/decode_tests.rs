use farhand_proto::{Codec, ScreenId};

use super::*;

const PARAMS: VideoParams = VideoParams {
    screen: ScreenId(0),
    codec: Codec::H264,
    width: 64,
    height: 64,
    fps: 60,
};

fn waiting(queue: &Queue) -> Vec<u64> {
    let numbers = queue.items.iter().filter_map(|item| match item {
        Item::Picture { seq, .. } => Some(*seq),
        Item::Params(_) => None,
    });
    numbers.collect()
}

#[test]
fn nothing_is_left_out_while_it_keeps_up() {
    let mut queue = Queue::default();
    queue.params(PARAMS);
    for seq in 0..11 {
        assert!(!queue.picture(seq, seq == 0, &[]));
    }
    assert_eq!(waiting(&queue), (0..11).collect::<Vec<_>>());
}

#[test]
fn falling_behind_asks_once_and_starts_at_a_key_frame() {
    let mut queue = Queue::default();
    queue.params(PARAMS);
    let asked = (0..20).filter(|seq| queue.picture(*seq, *seq == 0, &[]));
    assert_eq!(asked.collect::<Vec<_>>(), [11]);
    assert_eq!(waiting(&queue), [0; 0]);
    // The change of stream is still ahead of the decoder.
    assert_eq!(queue.items.front(), Some(&Item::Params(PARAMS)));
    assert!(!queue.picture(20, true, &[]));
    assert!(!queue.picture(21, false, &[]));
    assert_eq!(waiting(&queue), [20, 21]);
}

#[test]
fn a_key_frame_that_comes_late_needs_no_other() {
    let mut queue = Queue::default();
    for seq in 0..MOST as u64 {
        queue.picture(seq, seq == 0, &[]);
    }
    assert!(!queue.picture(99, true, &[]));
    assert_eq!(waiting(&queue), [99]);
}

#[test]
fn a_new_stream_leaves_the_old_one_behind() {
    let mut queue = Queue::default();
    queue.params(PARAMS);
    queue.picture(0, true, &[]);
    queue.params(PARAMS);
    assert_eq!(queue.items, [Item::Params(PARAMS)]);
}

/// Takes a moment to go, as a graphics card's decoder does.
struct SlowToGo(Arc<std::sync::atomic::AtomicBool>);

impl Drop for SlowToGo {
    fn drop(&mut self) {
        thread::sleep(std::time::Duration::from_millis(200));
        self.0.store(true, Ordering::Release);
    }
}

impl Sink for SlowToGo {
    fn frame(&self, _: Frame, _: u64) {}
    fn need_key(&self) {}
    fn failed(&self, _: String) {}
}

#[test]
fn nothing_of_a_decoder_is_left_after_closing_all() {
    let gone = Arc::new(false.into());
    drop(Feed::start(SlowToGo(Arc::clone(&gone))));
    close_all();
    assert!(gone.load(Ordering::Acquire));
}
