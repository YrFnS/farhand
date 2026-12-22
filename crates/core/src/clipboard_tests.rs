use super::*;

const LIMIT: usize = 1000;

fn text(text: &str) -> ClipboardContent {
    ClipboardContent::text(text)
}

fn png(width: u32, rest: &[u8]) -> ClipboardContent {
    let mut bytes = PNG_SIGNATURE.to_vec();
    bytes.extend(b"\0\0\0\x0dIHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(9_u32.to_be_bytes());
    bytes.extend(rest);
    ClipboardContent {
        png: Some(bytes),
        ..ClipboardContent::default()
    }
}

/// A device and its clock.
struct Device {
    guard: ClipboardGuard,
    now: Instant,
}

impl Device {
    fn new() -> Self {
        Self {
            guard: ClipboardGuard::new(),
            now: Instant::now(),
        }
    }

    fn after(&mut self, ms: u64) -> &mut Self {
        self.now += Duration::from_millis(ms);
        self
    }

    fn reports(&self, content: &ClipboardContent) -> Option<ClipboardContent> {
        self.guard.outgoing_at(content.clone(), LIMIT, self.now)
    }

    fn gets(&self, content: &ClipboardContent) {
        self.guard.incoming_at(content, self.now);
    }
}

#[test]
fn an_echo_is_known_however_the_system_changed_it() {
    let rich = ClipboardContent {
        text: Some("one\ntwo".into()),
        html: Some("<b>one</b> two".into()),
        png: None,
    };
    let html = ClipboardContent {
        text: None,
        html: Some("<p>a  <i>b</i></p>".into()),
        png: None,
    };
    let wrapped = ClipboardContent {
        html: Some("<html><body>\r\n<!--StartFragment--><p>a <i>b</i></p></body></html>".into()),
        ..ClipboardContent::default()
    };
    let with_picture = ClipboardContent {
        html: Some("<img src=x>".into()),
        ..png(4, b"ours")
    };
    for (set, seen) in [
        (text("a\nb"), text("a\r\nb")),
        (text("a\nb\n"), text("a\r\nb\0")),
        (text("a\rb"), text("a\nb")),
        (rich.clone(), text("one\r\ntwo")),
        (rich.clone(), rich),
        (html.clone(), wrapped),
        (html, text("a b")),
        (png(4, b"ours"), png(4, b"theirs")),
        (with_picture, png(4, b"theirs")),
    ] {
        let device = Device::new();
        device.gets(&set);
        assert_eq!(device.reports(&seen), None, "{set:?} seen as {seen:?}");
        assert_eq!(device.reports(&seen), None, "twice");
        assert!(device.reports(&text("a person's own")).is_some());
    }
}

/// Every device sends to every other. Counts what is sent until all is quiet.
fn settle(devices: &mut [Device], from: usize, copy: ClipboardContent) -> usize {
    let mut reports = VecDeque::from([(from, copy)]);
    let mut sent = 0;
    while let Some((at, seen)) = reports.pop_front() {
        let Some(out) = devices[at].reports(&seen) else {
            continue;
        };
        for other in (0..devices.len()).filter(|&other| other != at) {
            sent += 1;
            assert!(sent < 100, "it goes round for ever");
            devices[other].after(30).gets(&out);
            // This system rewrites it, and tells it twice.
            let changed = ClipboardContent {
                text: out.text.as_ref().map(|t| t.replace('\n', "\r\n")),
                html: None,
                png: out.png.as_ref().map(|p| [p, &b"again"[..]].concat()),
            };
            reports.extend([(other, changed.clone()), (other, changed)]);
        }
    }
    sent
}

#[test]
fn three_devices_get_each_copy_once_and_send_nothing_back() {
    let mut devices = [Device::new(), Device::new(), Device::new()];
    let copies = [text("x\ny"), png(5, b"1"), text("x\ny"), png(5, b"2")];
    for (n, copy) in copies.into_iter().cycle().take(20).enumerate() {
        assert_eq!(settle(&mut devices, n % 3, copy), 2, "copy {n}");
        devices.iter_mut().for_each(|d| {
            d.after(3000);
        });
    }
}

#[test]
fn a_person_who_copies_the_same_again_is_heard() {
    let mut device = Device::new();
    assert!(device.reports(&text("a")).is_some());
    // The system tells the same copy twice.
    assert!(device.after(100).reports(&text("a")).is_none());
    assert!(device.after(2000).reports(&text("a")).is_some());

    // It came from another device first, and was replaced since.
    device.gets(&text("b"));
    assert!(device.after(50).reports(&text("b")).is_none());
    assert!(device.after(900).reports(&text("c")).is_some());
    assert!(device.after(900).reports(&text("b")).is_some());

    // And without anything in between, once the echoes are over.
    device.gets(&text("d"));
    assert!(device.after(50).reports(&text("d")).is_none());
    assert!(device.after(2500).reports(&text("d")).is_some());
}

#[test]
fn late_and_missing_echoes() {
    // A phone that looks at its clipboard only when the app is opened.
    let mut phone = Device::new();
    phone.gets(&text("a"));
    assert!(phone.after(600_000).reports(&text("a")).is_none());

    // Two in a row, of which the system reports only the last.
    phone.gets(&text("b"));
    phone.after(10).gets(&text("c"));
    assert!(phone.after(50).reports(&text("c")).is_none());
    assert!(phone.reports(&text("b")).is_some());

    // Both reported, late.
    phone.after(5000).gets(&text("d"));
    phone.gets(&text("e"));
    assert!(phone.after(100).reports(&text("d")).is_none());
    assert!(phone.reports(&text("e")).is_none());

    // A person's own copy that crosses one from another device.
    phone.after(5000).gets(&text("f"));
    assert!(phone.reports(&text("own")).is_some());
    assert!(phone.after(100).reports(&text("f")).is_none());

    // A picture of the same size long after is another picture.
    phone.after(5000).gets(&png(7, b"1"));
    assert!(phone.after(20_000).reports(&png(7, b"2")).is_some());
}

#[test]
fn what_is_empty_or_too_large_stays_here_and_the_rest_goes() {
    let device = Device::new();
    let all = |text: usize, html: usize, png: usize| ClipboardContent {
        text: Some("t".repeat(text)),
        html: Some("h".repeat(html)),
        png: Some(vec![1; png]),
    };
    let sizes = |text, html, png| {
        let content = device.reports(&all(text, html, png))?;
        let html = content.html.map(|h| h.len());
        Some((
            content.text.map(|t| t.len()),
            html,
            content.png.map(|p| p.len()),
        ))
    };
    assert_eq!(sizes(0, 0, 0), None);
    assert_eq!(device.reports(&ClipboardContent::default()), None);
    assert_eq!(
        sizes(500, 300, 200),
        Some((Some(500), Some(300), Some(200)))
    );
    assert_eq!(sizes(500, 300, 201), Some((Some(500), Some(300), None)));
    assert_eq!(sizes(500, 900, 200), Some((Some(500), None, Some(200))));
    assert_eq!(sizes(1001, 1, 1), None);
    assert_eq!(sizes(0, 0, 1001), None);
}

async fn sent_as(content: &ClipboardContent, max_bytes: usize) -> Result<ClipboardContent> {
    let mut wire = Vec::new();
    write_message(&mut wire, content, usize::MAX).await?;
    receive_content(&mut wire.as_slice(), max_bytes).await
}

#[tokio::test]
async fn a_copy_survives_the_trip_up_to_the_limit() {
    let content = ClipboardContent {
        text: Some("نص".into()),
        html: Some("<b>نص</b>".into()),
        ..png(3, &[7; 200_000])
    };
    let size = content.size();
    let mut wire = Vec::new();
    send_content(&mut wire, &content, size).await.unwrap();
    let back = receive_content(&mut wire.as_slice(), size).await.unwrap();
    assert_eq!(back, content);
    let small = size - 1;
    assert!(
        send_content(&mut Vec::new(), &content, small)
            .await
            .is_err()
    );
    assert!(receive_content(&mut wire.as_slice(), small).await.is_err());
    assert!(
        receive_content(&mut &wire[..wire.len() - 1], size)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn nonsense_is_refused() {
    let mut fake = png(3, b"");
    fake.png.as_mut().unwrap()[0] = 0;
    assert!(sent_as(&fake, LIMIT).await.is_err());
    assert!(sent_as(&ClipboardContent::default(), LIMIT).await.is_err());
    assert!(sent_as(&text("ok"), LIMIT).await.is_ok());
    // A length without the bytes, over the limit and under it.
    assert!(receive_content(&mut &[255; 4][..], LIMIT).await.is_err());
    assert!(
        receive_content(&mut &[100, 0, 0, 0][..], LIMIT)
            .await
            .is_err()
    );
    // Text that is no UTF-8.
    let bad = [5, 0, 0, 0, 1, 1, 0xff, 0, 0];
    assert!(receive_content(&mut &bad[..], LIMIT).await.is_err());
}

#[test]
fn a_pairing_link_never_leaves_by_the_clipboard() {
    let guard = ClipboardGuard::new();
    let link = "farhand:pair?v=1&i=AAAA&s=BBBB&a=";
    let copies = [
        ClipboardContent::text(link),
        ClipboardContent::text(format!("use this: {link}\n")),
        ClipboardContent {
            html: Some(format!("<p>{link}</p>")),
            ..ClipboardContent::default()
        },
    ];
    for copy in copies {
        assert_eq!(guard.outgoing(copy, 1 << 20), None);
    }
    let talk = ClipboardContent::text("how does farhand pair?");
    assert_eq!(guard.outgoing(talk.clone(), 1 << 20), Some(talk));
}
