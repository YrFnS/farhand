use std::io::Write;
use std::thread;

use super::*;

fn drained(
    most: usize,
    deadline: Duration,
    write: impl FnOnce(std::io::PipeWriter) + Send + 'static,
) -> Option<Vec<u8>> {
    let (from, to) = pipe().unwrap();
    thread::spawn(move || write(to));
    drain(from.into(), most, Instant::now() + deadline, &|| true)
}

#[test]
fn a_copy_is_read_to_its_end() {
    let whole: Vec<u8> = (0..300_000_u32).map(|n| n as u8).collect();
    let expected = whole.clone();
    let read = drained(1 << 20, PATIENCE, move |mut to| {
        for piece in whole.chunks(70_000) {
            to.write_all(piece).unwrap();
            thread::sleep(Duration::from_millis(5));
        }
    });
    assert_eq!(read.unwrap(), expected);
}

#[test]
fn too_much_or_too_slow_is_dropped_whole() {
    let too_much = drained(1000, PATIENCE, |mut to| {
        _ = to.write_all(&[0; 1001]);
    });
    assert_eq!(too_much, None);
    let started = Instant::now();
    let too_slow = drained(1000, Duration::from_millis(200), |mut to| {
        to.write_all(b"half").unwrap();
        thread::sleep(Duration::from_secs(2));
    });
    assert_eq!(too_slow, None);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_newer_copy_ends_the_read_of_an_old_one() {
    let (from, _to) = pipe().unwrap();
    let started = Instant::now();
    let read = drain(from.into(), 10, started + PATIENCE, &|| {
        started.elapsed() < Duration::from_millis(100)
    });
    assert_eq!(read, None);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn texts_come_in_a_few_forms() {
    assert_eq!(text("grün 😀".into()), "grün 😀");
    assert_eq!(text(b"old\0".to_vec()), "old");
    assert_eq!(text(vec![0xFF, 0xFE, b'h', 0, 0x33, 0x06]), "hس");
    assert_eq!(text(b"bad \xC3 byte".to_vec()), "bad \u{FFFD} byte");
}
