use std::io::{Read, pipe};
use std::thread;

use super::*;

fn content() -> ClipboardContent {
    ClipboardContent {
        text: Some("text".into()),
        html: Some("<b>html</b>".into()),
        png: None,
    }
}

#[test]
fn only_what_is_there_is_offered_and_every_copy_is_marked() {
    let offered = Offered::new(&content());
    let kinds = offered.kinds();
    assert!(kinds.contains(&"text/html") && kinds.contains(&"UTF8_STRING"));
    assert!(!kinds.contains(&"image/png"));
    assert!(kinds.contains(&MARK));
    assert_eq!(offered.bytes("text/plain"), b"text");
    assert_eq!(offered.bytes("text/html"), b"<b>html</b>");
    assert_eq!(offered.bytes("image/png"), b"");
}

#[test]
fn a_slow_reader_gets_everything_and_one_that_leaves_ends_it() {
    let big = "x".repeat(3 << 20);
    let offered = Arc::new(Offered::new(&ClipboardContent::text(big.clone())));
    let (mut from, to) = pipe().unwrap();
    offered.send("text/plain".into(), to.into());
    let (left, to) = pipe().unwrap();
    offered.send("text/plain".into(), to.into());
    drop(left);
    let mut all = Vec::new();
    let mut piece = vec![0; 1 << 20];
    loop {
        let count = from.read(&mut piece).unwrap();
        if count == 0 {
            break;
        }
        all.extend_from_slice(&piece[..count]);
        thread::sleep(Duration::from_micros(100));
    }
    assert!(all == big.as_bytes());
    let end = Instant::now() + Duration::from_secs(5);
    while offered.readers.load(Ordering::Acquire) > 0 {
        assert!(Instant::now() < end, "a writer never ended");
        thread::sleep(Duration::from_millis(1));
    }
}
