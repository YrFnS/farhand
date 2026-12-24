use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use farhand_platform::{AudioPacket, AudioSource, Result, Sound, SoundCapture};

use crate::sound::open_encoder;
use crate::{OpusDecoder, OpusSource};

const SECOND: usize = 48_000;
const WAIT: Duration = Duration::from_millis(10);

struct Script(VecDeque<Option<Sound>>);

impl SoundCapture for Script {
    fn next(&mut self, _timeout: Duration) -> Result<Option<Sound>> {
        Ok(self.0.pop_front().flatten())
    }
}

/// 440 Hz on the left and 660 Hz on the right.
fn tone(moments: std::ops::Range<usize>) -> Vec<f32> {
    let wave = |i: usize, hertz: f32| 0.5 * (i as f32 * hertz * TAU / SECOND as f32).sin();
    moments
        .flat_map(|i| [wave(i, 440.0), wave(i, 660.0)])
        .collect()
}

fn sound(captured: Instant, samples: Vec<f32>) -> Option<Sound> {
    Some(Sound { captured, samples })
}

fn source(script: Vec<Option<Sound>>) -> OpusSource {
    OpusSource::new(Box::new(Script(script.into())), 128).unwrap()
}

fn all(source: &mut OpusSource) -> Vec<AudioPacket> {
    std::iter::from_fn(|| source.next(WAIT).unwrap()).collect()
}

/// How alike two sounds of one channel are, from -1 to 1.
fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    dot(a, b) / (dot(a, a) * dot(b, b)).sqrt()
}

fn channel(samples: &[f32], which: usize) -> Vec<f32> {
    samples.iter().skip(which).step_by(2).copied().collect()
}

#[test]
fn a_tone_survives_the_trip() {
    survives(source);
}

#[test]
fn it_does_so_without_libopus() {
    if open_encoder(c"opus", 128).is_err() {
        // `scripts/ffmpeg.sh` makes one with libopus alone.
        assert!(open_encoder(c"libopus", 128).is_ok());
        return;
    }
    survives(|script| {
        let encoder = open_encoder(c"opus", 128).unwrap();
        OpusSource::with(Box::new(Script(script.into())), encoder).unwrap()
    });
}

fn survives(source: impl Fn(Vec<Option<Sound>>) -> OpusSource) {
    // In pieces of a length that has nothing to do with a packet's.
    let start = Instant::now();
    let script = (0..SECOND / 441)
        .map(|i| sound(start, tone(i * 441..(i + 1) * 441)))
        .collect();
    let mut source = source(script);
    let params = source.params();
    assert_eq!((params.sample_rate, params.channels), (48_000, 2));
    let packets = all(&mut source);
    let mut decoder = OpusDecoder::new().unwrap();
    let heard: Vec<f32> = packets
        .iter()
        .flat_map(|p| decoder.decode(&p.bytes))
        .collect();
    assert!(heard.len() >= SECOND * 2 * 9 / 10);
    let sent = tone(0..SECOND);
    for which in [0, 1] {
        let (sent, heard) = (channel(&sent, which), channel(&heard, which));
        // The codec itself delays by a few milliseconds.
        let (late, best) = (0..1000)
            .map(|late| {
                (
                    late,
                    correlation(&sent[4800..14_400], &heard[4800 + late..][..9600]),
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert!(best > 0.99, "channel {which}: {best} at {late}");
        // The two tones aren't mixed up.
        let other = channel(&tone(0..SECOND), 1 - which);
        assert!(correlation(&other[4800..14_400], &heard[4800..14_400]).abs() < 0.1);
    }
}

#[test]
fn packets_are_10_ms_and_carry_the_time_of_their_first_sample() {
    let start = Instant::now();
    let ms = Duration::from_millis;
    let script = vec![
        sound(start, tone(0..1200)),             // 25 ms
        sound(start + ms(25), tone(1200..1440)), // 5 ms
        sound(start + ms(90), tone(1440..1920)), // 10 ms, after a gap
    ];
    let mut source = source(script);
    if source.params().packet_us != 10_000 {
        return; // this build has no libopus
    }
    let packets = all(&mut source);
    let times: Vec<_> = packets
        .iter()
        .map(|p| (p.captured - start).as_millis())
        .collect();
    assert_eq!(times, [0, 10, 20, 90]);
    assert!(packets.iter().all(|p| (3..500).contains(&p.bytes.len())));
}

#[test]
fn the_end_of_a_sound_isnt_kept_for_the_next() {
    let mut source = source(vec![sound(Instant::now(), tone(0..100)), None, None]);
    // FFmpeg's own encoder does keep it. It gives the silence no packet, and
    // the next sound pushes this one out.
    if source.params().packet_us == 10_000 {
        assert!(source.next(WAIT).unwrap().is_some());
    }
    assert!(source.next(WAIT).unwrap().is_none());
}

#[test]
fn a_missing_packet_fades_out_and_the_next_one_plays() {
    let mut source = source(vec![sound(Instant::now(), tone(0..SECOND / 5))]);
    let packets = all(&mut source);
    let mut decoder = OpusDecoder::new().unwrap();
    let mut last = Vec::new();
    for packet in &packets[..10] {
        last = decoder.decode(&packet.bytes);
    }
    let loud = |samples: &[f32]| samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let first = decoder.conceal();
    assert_eq!(first.len(), last.len());
    assert!((first[0] - last[last.len() - 2]).abs() < 0.02, "a click");
    assert!(loud(&first[..200]) > 0.3 && loud(&first[first.len() - 20..]) < 0.05);
    // Rubbish counts as missing, and two in a row are silence.
    let second = decoder.decode(&[0xff; 3]);
    assert_eq!((second.len(), loud(&second)), (last.len(), 0.0));
    assert!(loud(&decoder.decode(&packets[12].bytes)) > 0.3);
    assert!(!OpusDecoder::new().unwrap().decode(&[]).is_empty());
}
