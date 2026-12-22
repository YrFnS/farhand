use super::*;

fn pair() -> (Arc<Ring>, Reader) {
    let ring = Arc::new(Ring::new());
    let reader = Reader {
        ring: Arc::clone(&ring),
        filling: true,
    };
    (ring, reader)
}

fn count(from: usize, n: usize) -> Vec<f32> {
    (from..from + n).map(|n| n as f32).collect()
}

#[test]
fn it_waits_for_a_little_then_plays_in_order() {
    let (ring, mut reader) = pair();
    let mut out = vec![9.0; samples(10)];
    ring.write(&count(1, samples(10)));
    reader.fill(&mut out);
    assert!(out.iter().all(|sample| *sample == 0.0), "too early");
    ring.write(&count(1 + samples(10), samples(10)));
    reader.fill(&mut out);
    assert_eq!(out, count(1, samples(10)));
    reader.fill(&mut out);
    assert_eq!(out, count(1 + samples(10), samples(10)));
}

#[test]
fn it_never_falls_far_behind() {
    let (ring, mut reader) = pair();
    let mut written = 1;
    let mut out = vec![0.0; samples(10)];
    for _ in 0..40 {
        ring.write(&count(written, samples(10)));
        written += samples(10);
    }
    reader.fill(&mut out);
    // What the ring had room for counts as written.
    let newest = ring.written.load(Ordering::Relaxed);
    let behind = newest - reader.ring.read.load(Ordering::Relaxed);
    assert!(behind <= samples(60), "{behind}");
    assert_eq!(out[0] as usize % 2, 1, "left stays left");
}

#[test]
fn a_gap_is_silence_and_a_new_start() {
    let (ring, mut reader) = pair();
    ring.write(&count(1, samples(20)));
    let mut out = vec![0.0; samples(15)];
    reader.fill(&mut out);
    reader.fill(&mut out);
    assert_eq!(out[samples(5) - 1], samples(20) as f32);
    assert_eq!(out[samples(5)], 0.0);
    assert!(reader.filling);
}
