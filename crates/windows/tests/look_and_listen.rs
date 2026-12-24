//! What this PC shows and plays. Nothing here changes anything on it, but the
//! capture needs a real screen: Wine has none to give.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test that stops says enough")]

use std::time::{Duration, Instant};

use farhand_platform::{CaptureOptions, Pixels, ScreenCapture, SoundCapture};
use farhand_windows::{WindowsDesktop, use_real_pixels};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY};
use windows::core::PCWSTR;

fn desktop() -> WindowsDesktop {
    use_real_pixels();
    WindowsDesktop::new(1 << 20).unwrap()
}

#[test]
fn the_screens_have_names_and_keep_their_ids() {
    let desktop = desktop();
    let screens = desktop.screens();
    assert!(!screens.is_empty());
    assert!(screens[0].primary);
    assert!(screens[1..].iter().all(|screen| !screen.primary));
    for screen in &screens {
        assert!(!screen.name.is_empty());
        assert!(screen.width > 0 && screen.height > 0);
    }
    assert_eq!(desktop.screens(), screens);
    println!("{screens:?}");
}

/// Prints what it found, so that a run on a real PC says something.
#[test]
#[ignore = "needs a real Windows, where nobody uses the screen meanwhile"]
fn the_first_picture_comes_even_if_nothing_moves() {
    let desktop = desktop();
    for screen in desktop.screens() {
        for memory_only in [true, false] {
            let options = CaptureOptions {
                screen: screen.id,
                max_fps: 60,
            };
            let start = Instant::now();
            let mut capture = desktop.open_capture(&options, memory_only).unwrap();
            let opened = start.elapsed();
            let frame = capture.next_frame(Duration::ZERO).unwrap().unwrap();
            println!(
                "{}: open {opened:?}, all {:?}",
                screen.name,
                start.elapsed()
            );
            assert_eq!((frame.width, frame.height), (screen.width, screen.height));
            assert_eq!(capture.size(), (screen.width, screen.height));
            match &frame.pixels {
                Pixels::Cpu(cpu) => {
                    let bytes = (*cpu.bytes).as_ref();
                    assert_eq!(bytes.len(), (screen.width * screen.height * 4) as usize);
                    let first = &bytes[..3];
                    let plain = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|pixel| pixel[..3] == *first);
                    assert!(!plain, "the whole screen has one colour");
                }
                Pixels::Texture(lent) => assert!(!lent.texture.is_null()),
                Pixels::DmaBuf(_) => panic!("that is Linux"),
            }
            let start = Instant::now();
            let mut frames = 0;
            while start.elapsed() < Duration::from_secs(2) {
                let next = capture.next_frame(Duration::from_millis(100)).unwrap();
                frames += u32::from(next.is_some());
            }
            println!("{}: {frames} pictures in 2 s", screen.name);
            assert!(frames <= 122);
        }
    }
}

/// Silent or not, with speakers or without, it answers in time.
#[test]
fn the_sound_opens_and_does_not_hang() {
    let desktop = desktop();
    let mut sound = desktop.open_sound().unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        let asked = Instant::now();
        let heard = sound.next(Duration::from_millis(100)).unwrap();
        assert!(asked.elapsed() < Duration::from_millis(900));
        if let Some(heard) = heard {
            assert!(heard.samples.len().is_multiple_of(2));
            assert!(heard.captured <= Instant::now());
        }
    }
}

/// A second and a half of a 440 Hz tone, as a WAV file at another rate and
/// with other samples than farhand's.
fn tone() -> Vec<u8> {
    const RATE: u32 = 44_100;
    let count = RATE * 3 / 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + count * 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend((count * 2).to_le_bytes());
    for i in 0..count {
        let turns = f64::from(i) * 440.0 / f64::from(RATE);
        let sample = (turns * std::f64::consts::TAU).sin() * 9000.0;
        wav.extend((sample as i16).to_le_bytes());
    }
    wav
}

#[test]
#[ignore = "plays a tone, and needs speakers with nothing else playing"]
fn a_tone_is_heard_at_its_own_pitch() {
    let desktop = desktop();
    let mut sound = desktop.open_sound().unwrap();
    assert_eq!(sound.next(Duration::from_millis(500)), Ok(None));
    let tone = tone();
    let playing = PCWSTR(tone.as_ptr().cast());
    // SAFETY: with this flag the pointer is to a whole WAV file in memory,
    // which lives on past the last use below.
    let played = unsafe { PlaySoundW(playing, None, SND_MEMORY | SND_ASYNC) };
    assert!(played.as_bool());
    let (mut left, mut late) = (Vec::new(), Duration::ZERO);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Some(heard) = sound.next(Duration::from_millis(100)).unwrap() {
            late = late.max(heard.captured.elapsed());
            left.extend(heard.samples.iter().step_by(2).copied());
        }
    }
    // Without the silence around it.
    let loud = |sample: &f32| sample.abs() > 0.05;
    let first = left.iter().position(loud).unwrap();
    let last = left.iter().rposition(loud).unwrap();
    let left = &left[first..=last];
    let seconds = left.len() as f64 / 48_000.0;
    let waves = left
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    println!("{seconds:.3} s, {waves} waves, at most {late:?} late");
    assert!((1.4..1.6).contains(&seconds));
    assert!((waves as f64 / seconds - 440.0).abs() < 5.0);
}
