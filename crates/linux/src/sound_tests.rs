use super::*;
use crate::testing::{Speakers, need};

const SHORT: Duration = Duration::from_millis(300);

macro_rules! need_pipewire {
    () => {
        need!(
            "pipewire",
            "wireplumber",
            "pw-play",
            "pw-cli",
            "pw-metadata",
            "dbus-run-session"
        )
    };
}

/// Skips the start, then hears about half a second.
fn hear(sound: &mut PipeWireSound) -> (Vec<f32>, Duration) {
    let first = crate::testing::eventually("something plays", || sound.next(SHORT).unwrap());
    assert!(first.captured.elapsed() < Duration::from_millis(200));
    let mut samples = Vec::new();
    let mut span = (None, first.captured);
    while samples.len() < 48_000 {
        let piece = sound.next(SHORT).unwrap().expect("it still plays");
        span.0.get_or_insert(piece.captured);
        span.1 = piece.captured;
        samples.extend(piece.samples);
    }
    (samples, span.1 - span.0.unwrap())
}

/// How often a second one side goes from below zero to above.
fn pitch(samples: &[f32], side: usize) -> f64 {
    let one: Vec<f32> = samples.iter().skip(side).step_by(2).copied().collect();
    let ups = one.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    ups as f64 / (one.len() as f64 / f64::from(SAMPLE_RATE))
}

fn is_the_tone(samples: &[f32]) {
    for (side, wanted) in [(0, 440.0), (1, 880.0)] {
        let pitch = pitch(samples, side);
        // A busy machine loses a piece now and then, before it gets to us.
        let off = (pitch - wanted).abs() / wanted;
        assert!(off < 0.08, "side {side} is at {pitch} Hz");
    }
    let loudest = samples.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
    assert!((0.3..0.7).contains(&loudest), "{loudest}");
}

#[test]
fn the_default_output_is_heard_and_silence_is_nothing() {
    need_pipewire!();
    let speakers = Speakers::start();
    let mut sound = PipeWireSound::open(&speakers.place()).unwrap();
    assert_eq!(sound.next(SHORT).unwrap(), None);

    let mut player = speakers.play(2, None);
    let (samples, span) = hear(&mut sound);
    is_the_tone(&samples);
    // In real time: half a second of sound takes half a second.
    let speed = span.as_secs_f64() / 0.5;
    assert!((0.7..1.3).contains(&speed), "{speed}");
    player.wait().unwrap();
    while sound.next(SHORT).unwrap().is_some() {}
    assert_eq!(sound.next(SHORT).unwrap(), None);

    // An output that isn't the default one is somebody else's.
    let mut elsewhere = speakers.play(1, Some("two"));
    assert_eq!(sound.next(Duration::from_millis(900)).unwrap(), None);
    elsewhere.wait().unwrap();

    // The person picks another output, and we go along.
    speakers.choose("two");
    let mut player = speakers.play(2, None);
    is_the_tone(&hear(&mut sound).0);
    player.kill().unwrap();
    player.wait().unwrap();
}

#[test]
fn an_end_of_pipewire_is_told() {
    need_pipewire!();
    let mut speakers = Speakers::start();
    let place = speakers.place();
    let mut sound = PipeWireSound::open(&place).unwrap();
    speakers.stop();
    let lost = crate::testing::eventually("it ends", || sound.next(SHORT).err());
    assert!(matches!(lost, Error::Lost(_)), "{lost:?}");
    let none = PipeWireSound::open(&place).err().unwrap();
    assert!(
        matches!(&none, Error::Unsupported(why) if why.contains("PipeWire")),
        "{none:?}"
    );
}

#[test]
fn late_sound_is_dropped_oldest_first() {
    let ear = Ear::default();
    let piece = |level: f32| -> Vec<u8> {
        std::iter::repeat_n(level.to_le_bytes(), 960)
            .flatten()
            .collect()
    };
    for level in 1..=50_u8 {
        ear.hear(&piece(f32::from(level)));
    }
    let first = ear.next(SHORT).unwrap().unwrap();
    assert_eq!(first.samples[0], 31.0, "200 ms are 20 pieces");
    // Short pauses belong to the music.
    while ear.next(Duration::ZERO).unwrap().is_some() {}
    ear.hear(&piece(0.0));
    assert!(ear.next(Duration::ZERO).unwrap().is_some());
}
