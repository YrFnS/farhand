use super::super::flow::Flow;
use super::*;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// A line of a certain speed and length, with a camera at one end that
/// takes a picture 60 times a second when it is allowed to.
struct Network {
    start: Instant,
    now: Instant,
    flow: Flow,
    rate: RateControl,
    window: u8,
    line_kbps: u32,
    round_trip: Duration,
    /// How much of its rate the picture uses.
    motion: f64,
    /// Milliseconds from one picture to the next.
    every: u32,
    seq: u64,
    line_free: Instant,
    arriving: VecDeque<(u64, Instant)>,
    got_through: u64,
    noise: u32,
}

impl Network {
    fn new(line_kbps: u32, round_trip: Duration, max: u32) -> Self {
        let start = Instant::now();
        Self {
            start,
            now: start,
            flow: Flow::new(start),
            rate: RateControl::new(500, max, start),
            window: 3,
            line_kbps,
            round_trip,
            motion: 1.0,
            every: 16,
            seq: 0,
            line_free: start,
            arriving: VecDeque::new(),
            got_through: 0,
            noise: 1,
        }
    }

    /// Between 0.7 and 1.3, the same in every run.
    fn wobble(&mut self) -> f64 {
        self.noise = self.noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        0.7 + f64::from(self.noise >> 16 & 0x7FFF) / 32_768.0 * 0.6
    }

    fn run(&mut self, time: Duration) {
        let end = self.now + time;
        self.got_through = 0;
        let mut tick = 0;
        while self.now < end {
            self.now += ms(1);
            tick += 1;
            while let Some((seq, _)) = self.arriving.front().copied().filter(|a| a.1 <= self.now) {
                self.arriving.pop_front();
                let answer = self.flow.answered(seq, self.now).unwrap();
                self.rate.answered(answer, self.round_trip);
                self.got_through += 1;
            }
            if tick % self.every == 0 && self.flow.has_room(self.window) {
                let mut bytes = f64::from(self.rate.kbps()) * 1000.0 / 8.0 / 60.0;
                bytes *= self.wobble() * self.motion;
                if self.seq == 0 {
                    bytes *= 8.0;
                }
                let line = f64::from(self.line_kbps) * 1000.0 / 8.0;
                self.line_free =
                    self.line_free.max(self.now) + Duration::from_secs_f64(bytes / line);
                let arrives = self.line_free + self.round_trip;
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                self.flow.sent(self.seq, bytes as usize, self.now);
                self.arriving.push_back((self.seq, arrives));
                self.seq += 1;
            }
            self.rate.step(self.now);
        }
    }

    fn assert_rate(&self, from: u32, to: u32) {
        let kbps = self.rate.kbps();
        assert!(
            (from..=to).contains(&kbps),
            "{kbps} kbps on a {} kbps line after {:?}",
            self.line_kbps,
            self.now - self.start
        );
    }
}

#[test]
fn a_fast_network_gets_to_the_ceiling() {
    let mut network = Network::new(300_000, ms(4), 30_000);
    network.run(Duration::from_secs(12));
    network.assert_rate(29_000, 30_000);
}

/// A film has 24 pictures a second, and each gets a sixtieth of the rate.
#[test]
fn few_pictures_get_to_the_ceiling_too() {
    let mut network = Network::new(300_000, ms(4), 30_000);
    network.every = 42;
    network.run(Duration::from_secs(12));
    network.assert_rate(29_000, 30_000);
}

#[test]
fn a_slow_line_is_found_within_two_seconds_and_kept() {
    let lines = [
        (3_000, ms(20), 4_000),
        (1_500, ms(10), 2_000),
        // Over a long way not every picture has its turn, so the rate for all
        // of them is more than what really goes over the line.
        (5_000, ms(60), 9_000),
    ];
    for (line, round_trip, most) in lines {
        let mut network = Network::new(line, round_trip, 30_000);
        network.run(Duration::from_secs(2));
        network.assert_rate(line / 3, most);
        for _ in 0..200 {
            network.run(Duration::from_millis(100));
            network.assert_rate(line / 2, most);
        }
        network.run(Duration::from_secs(5));
        assert!(network.got_through > 125, "{}", network.got_through);
    }
}

#[test]
fn a_line_that_gets_slower_is_followed_down_and_up_again() {
    let mut network = Network::new(40_000, ms(10), 30_000);
    network.run(Duration::from_secs(10));
    network.assert_rate(24_000, 30_000);

    network.line_kbps = 4_000;
    network.run(Duration::from_secs(2));
    network.assert_rate(1_500, 4_000);

    network.line_kbps = 40_000;
    network.run(Duration::from_secs(30));
    network.assert_rate(24_000, 30_000);
}

#[test]
fn most_pictures_get_through_on_a_slow_line() {
    let mut network = Network::new(4_000, ms(15), 30_000);
    network.run(Duration::from_secs(5));
    network.run(Duration::from_secs(10));
    assert!(
        network.got_through > 450,
        "{} pictures in 10 s",
        network.got_through
    );
}

#[test]
fn a_still_picture_doesn_t_raise_the_rate() {
    let mut network = Network::new(300_000, ms(4), 30_000);
    network.motion = 0.05;
    network.run(Duration::from_secs(10));
    network.assert_rate(START_KBPS, START_KBPS);
}

#[test]
fn a_stall_halves_and_limits_hold() {
    let now = Instant::now();
    let mut rate = RateControl::new(3_000, 50_000, now);
    assert_eq!(rate.kbps(), 8_000);
    rate.stalled(now);
    assert_eq!(rate.kbps(), 4_000);
    rate.stalled(now);
    assert_eq!(rate.kbps(), 3_000);
    rate.set_limits(500, 1_000);
    assert_eq!(rate.kbps(), 1_000);
    // A viewer that asks for less than the lowest gets the lowest.
    assert_eq!(RateControl::new(3_000, 10, now).kbps(), 3_000);
}
