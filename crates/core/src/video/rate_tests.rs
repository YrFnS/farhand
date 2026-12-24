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
        Self::starting(First::default(), line_kbps, round_trip, max)
    }

    fn starting(first: First, line_kbps: u32, round_trip: Duration, max: u32) -> Self {
        let start = Instant::now();
        Self {
            start,
            now: start,
            flow: Flow::new(start),
            rate: RateControl::new((500, max), first, start),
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
    let mut rate = RateControl::new((3_000, 50_000), First::default(), now);
    assert_eq!(rate.kbps(), 8_000);
    rate.stalled(now);
    assert_eq!(rate.kbps(), 4_000);
    rate.stalled(now);
    assert_eq!(rate.kbps(), 3_000);
    rate.set_limits(500, 1_000);
    assert_eq!(rate.kbps(), 1_000);
    // A viewer that asks for less than the lowest gets the lowest.
    let low = RateControl::new((3_000, 10), First::default(), now);
    assert_eq!(low.kbps(), 3_000);
}

const HOME: First = First {
    near: true,
    known: 0,
};

#[test]
fn a_home_network_gets_everything_within_two_seconds() {
    let mut network = Network::starting(HOME, 300_000, ms(4), 30_000);
    network.assert_rate(START_NEAR_KBPS, START_NEAR_KBPS);
    network.run(Duration::from_millis(1_500));
    network.assert_rate(30_000, 30_000);
    // And at once the next time.
    let known = network.rate.worth_knowing(0).unwrap();
    let again = First { near: true, known };
    Network::starting(again, 300_000, ms(4), 30_000).assert_rate(30_000, 30_000);
    assert_eq!(network.rate.worth_knowing(known), None, "nothing new");
}

#[test]
fn a_slow_home_network_is_found_as_quickly() {
    for line in [3_000, 6_000, 12_000] {
        let mut network = Network::starting(HOME, line, ms(4), 30_000);
        network.run(Duration::from_secs(2));
        network.assert_rate(line / 3, line * 5 / 4);
        network.run(Duration::from_secs(3));
        network.assert_rate(line / 2, line * 5 / 4);
        assert!(network.rate.worth_knowing(30_000).is_some());
    }
}

#[test]
fn a_known_slow_way_starts_where_it_ended() {
    let first = First {
        near: false,
        known: 3_000,
    };
    let mut network = Network::starting(first, 4_000, ms(60), 30_000);
    network.assert_rate(3_000, 3_000);
    let mut stranger = Network::new(4_000, ms(60), 30_000);
    network.run(Duration::from_secs(1));
    stranger.run(Duration::from_secs(1));
    let (known, unknown) = (network.got_through, stranger.got_through);
    assert!(known > unknown, "{known} pictures against {unknown}");
    // It got better since.
    network.line_kbps = 100_000;
    network.run(Duration::from_secs(40));
    network.assert_rate(20_000, 30_000);
}

#[test]
fn only_what_was_tried_is_remembered() {
    let mut still = Network::starting(HOME, 300_000, ms(4), 30_000);
    still.motion = 0.05;
    still.run(Duration::from_secs(5));
    assert_eq!(still.rate.worth_knowing(0), None);
    // A viewer that asked for less says nothing about the network.
    let mut modest = Network::starting(HOME, 300_000, ms(4), 5_000);
    modest.run(Duration::from_secs(5));
    assert_eq!(modest.rate.worth_knowing(25_000), None);
}

#[test]
fn a_connection_that_breaks_leaves_the_rate_it_had() {
    let mut network = Network::starting(HOME, 300_000, ms(4), 30_000);
    network.run(Duration::from_secs(5));
    let (rate, now) = (&mut network.rate, network.now);
    // Three times nothing, and then the connection is given up.
    for second in 1..=3 {
        rate.stalled(now + Duration::from_secs(second));
    }
    assert!(rate.kbps() < 5_000);
    assert_eq!(rate.worth_knowing(0), Some(30_000));
    assert_eq!(rate.worth_knowing(30_000), None, "nothing new");

    // Something got through after all: then it was the network.
    network.line_kbps = 4_000;
    network.run(Duration::from_secs(3));
    let known = network.rate.worth_knowing(30_000).unwrap();
    assert!(known < 6_000, "{known}");
}
