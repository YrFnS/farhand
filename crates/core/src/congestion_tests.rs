use super::*;

/// A line of this speed with a long queue before it, and a sender that always
/// has more. `others` is a queue that someone else keeps there. Returns the
/// share of the line that was used and the longest queue of our own after the
/// first two seconds.
fn run(mbit: f64, way: Duration, others: Duration) -> (f64, Duration) {
    let line = mbit * 125.0; // bytes in a millisecond
    let start = Instant::now();
    let mut limit = Limit::new(start, 1200);
    // The usual one doubles with each round trip until something is lost,
    // which is never here.
    let mut usual = 12_000.0_f64;
    let mut smooth = way;
    let mut through = 0.0;
    let mut longest = Duration::ZERO;
    let seconds = 20;
    for ms in 0..seconds * 1000 {
        let now = start + Duration::from_millis(ms);
        let on_the_way = line * way.as_secs_f64() * 1000.0;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let window = (usual as u64).min(limit.bytes);
        #[expect(clippy::cast_precision_loss)]
        let window_bytes = window as f64;
        // What is on its way and doesn't fit on the line waits in the queue.
        let queue = (window_bytes - on_the_way).max(0.0);
        let waiting = Duration::from_secs_f64(queue / line / 1000.0);
        let theirs = if ms > 3000 { others } else { Duration::ZERO };
        smooth = (smooth * 7 + way + waiting + theirs) / 8;
        if usual < 2.0 * window_bytes {
            usual *= 2.0_f64.powf(0.001 / smooth.as_secs_f64());
        }
        limit.was_full = true;
        limit.follow(now, smooth, window);
        if ms >= 2000 {
            through += (window_bytes / on_the_way).min(1.0);
            longest = longest.max(waiting);
        }
    }
    #[expect(clippy::cast_precision_loss)]
    let used = through / ((seconds - 2) * 1000) as f64;
    (used, longest)
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn it_fills_the_line_and_not_the_queue() {
    for (mbit, way) in [(5.0, ms(10)), (50.0, ms(5)), (300.0, ms(3)), (20.0, ms(80))] {
        let (used, longest) = run(mbit, way, Duration::ZERO);
        assert!(used > 0.9, "{mbit} Mbps, {way:?}: used {used:.2}");
        assert!(longest < ms(60), "{mbit} Mbps, {way:?}: {longest:?}");
    }
}

#[test]
fn it_doesn_t_give_way_to_someone_else_s_queue_forever() {
    let (used, _) = run(50.0, ms(5), ms(100));
    assert!(used > 0.7, "used {used:.2}");
}

#[test]
fn a_few_packets_may_always_leave() {
    let start = Instant::now();
    let mut limit = Limit::new(start, 1200);
    limit.follow(start, ms(1), 100_000);
    for step in 1..6 {
        limit.follow(start + ms(1000 * step), ms(900), limit.bytes.min(9_000));
    }
    assert_eq!(limit.bytes, 4800);
}
