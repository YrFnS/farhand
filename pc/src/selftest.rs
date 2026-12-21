//! Plays the phone on this PC: no Wi-Fi and no decoding, only the PC's part.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{CONFIG, FRAME, FRAME_HEAD, TAP};
use crate::{Options, Result};

const TAPS: u32 = 40;
/// Time for the window to open and the first picture to settle.
const WARM_UP: Duration = Duration::from_secs(4);
/// Uneven on purpose, so taps don't fall in step with the screen refresh.
const GAPS_MS: [u64; 5] = [503, 611, 557, 641, 529];
/// The longest a tap may stay unanswered before it counts as missed.
const PATIENCE: Duration = Duration::from_secs(2);

pub fn run(options: &Options, code: String) -> Result<()> {
    let mut stream = TcpStream::connect(("127.0.0.1", options.port))?;
    stream.set_nodelay(true)?;
    stream.write_all(code.as_bytes())?;
    let mut welcome = [0; 12];
    stream
        .read_exact(&mut welcome)
        .map_err(|_| "the PC side stopped; its reason is above")?;

    let mut taps = stream.try_clone()?;
    thread::spawn(move || {
        thread::sleep(WARM_UP);
        for id in 1..=TAPS {
            let [a, b, c, d] = id.to_be_bytes();
            if taps.write_all(&[TAP, a, b, c, d]).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(GAPS_MS[id as usize % GAPS_MS.len()]));
        }
    });

    let longest_gap = Duration::from_millis(GAPS_MS.into_iter().max().unwrap_or(0));
    let deadline = Instant::now() + WARM_UP + longest_gap * TAPS + PATIENCE;
    stream.set_read_timeout(Some(PATIENCE + WARM_UP))?;
    let mut parts: [Vec<u32>; 3] = Default::default();
    let (mut frames, mut bytes) = (0_u32, 0_usize);
    let mut first = None;
    while parts[0].len() < TAPS as usize && Instant::now() < deadline {
        let mut head = [0; 5];
        stream.read_exact(&mut head)?;
        let mut body = vec![0; u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize];
        stream.read_exact(&mut body)?;
        match head[0] {
            FRAME => {
                first.get_or_insert_with(Instant::now);
                frames += 1;
                bytes += body.len() - FRAME_HEAD;
                let word = |i: usize| {
                    u32::from_be_bytes([
                        body[i * 4],
                        body[i * 4 + 1],
                        body[i * 4 + 2],
                        body[i * 4 + 3],
                    ])
                };
                if word(0) != 0 {
                    for (i, part) in parts.iter_mut().enumerate() {
                        part.push(word(i + 1));
                    }
                }
            }
            CONFIG => {}
            other => return Err(format!("unexpected message {other}").into()),
        }
    }
    let seconds = first.map_or(1.0, |f: Instant| f.elapsed().as_secs_f64());
    // Lets the PC side stop ffmpeg before this program ends.
    _ = stream.shutdown(Shutdown::Both);
    thread::sleep(Duration::from_millis(500));
    println!();
    println!("PC only, from the tap's arrival (no Wi-Fi, no phone):");
    for (name, part) in [
        "click reached the window",
        "new picture drawn",
        "frame encoded",
    ]
    .into_iter()
    .zip(&mut parts)
    {
        println!(
            "  {name:<26} typical {:>6}  worst 5% {:>6}",
            at(part, 50),
            at(part, 95)
        );
    }
    println!(
        "  {} of {TAPS} taps seen, {:.1} frames a second, {:.1} Mbit/s",
        parts[0].len(),
        f64::from(frames) / seconds,
        bytes as f64 * 8.0 / seconds / 1e6
    );
    if parts[0].is_empty() {
        return Err("no tap was seen: is the pattern window in front and full screen?".into());
    }
    Ok(())
}

fn at(values: &mut [u32], percent: usize) -> String {
    values.sort_unstable();
    let index = (values.len() * percent).div_ceil(100).saturating_sub(1);
    values
        .get(index)
        .map_or("-".into(), |v| format!("{:.1} ms", f64::from(*v) / 1000.0))
}

#[cfg(test)]
mod tests {
    use super::at;

    #[test]
    fn percentiles_pick_a_measured_value() {
        let mut values: Vec<u32> = (1..=100).rev().map(|v| v * 1000).collect();
        assert_eq!(at(&mut values, 50), "50.0 ms");
        assert_eq!(at(&mut values, 95), "95.0 ms");
        assert_eq!(at(&mut [7000], 95), "7.0 ms");
        assert_eq!(at(&mut [], 50), "-");
    }
}
