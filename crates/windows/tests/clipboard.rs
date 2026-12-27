//! Replaces what is on the real clipboard, so these run only when asked:
//! `cargo test -p farhand-windows --test clipboard -- --ignored --test-threads=1`
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "a test that stops says enough")]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use farhand_platform::{Clipboard, Copied};
use farhand_proto::ClipboardContent;
use farhand_windows::{WindowsClipboard, WindowsDesktop};
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::core::HSTRING;

const TEXT: u32 = 13;
const DIB: u32 = 8;
const FILES: u32 = 15;
const LIMIT: usize = 1 << 20;

fn watched() -> (WindowsClipboard, Receiver<ClipboardContent>) {
    let clipboard = WindowsClipboard::open(LIMIT).unwrap();
    let (heard, changes) = channel();
    let heard = Mutex::new(heard);
    clipboard
        .watch(Box::new(move |copied| match copied {
            Copied::Content(content) => _ = heard.lock().unwrap().send(content),
            Copied::Files(files) => panic!("{files:?}"),
        }))
        .unwrap();
    (clipboard, changes)
}

fn next(changes: &Receiver<ClipboardContent>) -> ClipboardContent {
    changes.recv_timeout(Duration::from_secs(5)).unwrap()
}

fn nothing(changes: &Receiver<ClipboardContent>) {
    let next = changes.recv_timeout(Duration::from_millis(600));
    assert_eq!(next, Err(RecvTimeoutError::Timeout));
}

fn named(name: &str) -> u32 {
    // SAFETY: the name ends with a zero, as `HSTRING` makes sure.
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

/// Holds the clipboard as another program would, for as long as `during`
/// takes.
fn hold<T>(during: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    // SAFETY: takes no window, which is allowed.
    while unsafe { OpenClipboard(None) }.is_err() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    let result = during();
    // SAFETY: opened above.
    unsafe { CloseClipboard() }.unwrap();
    result
}

/// Copies as another program would.
fn copy(items: &[(u32, &[u8])]) {
    hold(|| {
        // SAFETY: the clipboard is open, and each piece of memory is as large
        // as what goes in and is handed over once.
        unsafe {
            EmptyClipboard().unwrap();
            for (format, bytes) in items {
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
                let start = GlobalLock(memory).cast::<u8>();
                start.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                _ = GlobalUnlock(memory);
                SetClipboardData(*format, Some(HANDLE(memory.0))).unwrap();
            }
        }
    });
}

/// Pastes as another program would.
fn paste(format: u32) -> Vec<u8> {
    hold(|| {
        // SAFETY: the clipboard is open, and the bytes are read up to the
        // size Windows says while they are held in place.
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).unwrap().0);
            let start = GlobalLock(memory).cast::<u8>();
            let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
            _ = GlobalUnlock(memory);
            bytes
        }
    })
}

fn wide(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

fn picture() -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 3, 2);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = (0..24).map(|i| i * 10 + 9).collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    png
}

fn pixels(png: &[u8]) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::Cursor::new(png));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    pixels
}

#[test]
#[ignore = "takes over the clipboard"]
fn other_programs_can_paste_what_is_set() {
    let desktop = WindowsDesktop::new(LIMIT).unwrap();
    let content = ClipboardContent {
        text: Some("one\nاثنان 🎉".into()),
        html: Some("<b>اثنان</b>".into()),
        png: Some(picture()),
    };
    desktop.clipboard().set(&content).unwrap();
    assert!(paste(TEXT).starts_with(&wide("one\r\nاثنان 🎉")));
    let html = String::from_utf8(paste(named("HTML Format"))).unwrap();
    assert!(html.contains("<!--StartFragment--><b>اثنان</b><!--EndFragment-->"));
    assert!(paste(named("PNG")).starts_with(&picture()));
    // Made by the system out of the newer kind, for older programs.
    let dib = paste(DIB);
    assert_eq!(dib[4..12], [3, 0, 0, 0, 2, 0, 0, 0]);
}

#[test]
#[ignore = "takes over the clipboard"]
fn a_copy_goes_from_one_to_the_other_and_not_back() {
    let (one, from_one) = watched();
    let (two, from_two) = watched();
    let text = ClipboardContent {
        text: Some("سلام\n🎉".into()),
        html: Some("<i>سلام</i>".into()),
        png: None,
    };
    one.set(&text).unwrap();
    assert_eq!(next(&from_two), text);
    let image = ClipboardContent {
        png: Some(picture()),
        ..ClipboardContent::default()
    };
    two.set(&image).unwrap();
    let got = next(&from_one);
    assert_eq!(pixels(&got.png.unwrap()), pixels(&picture()));
    nothing(&from_one);
    nothing(&from_two);
}

#[test]
#[ignore = "takes over the clipboard"]
fn copies_of_other_programs_are_reported() {
    let (_clipboard, changes) = watched();
    copy(&[(TEXT, &wide("a\r\nb"))]);
    assert_eq!(next(&changes), ClipboardContent::text("a\nb"));
    // A picture that only has pixels: blue and red, side by side.
    let mut dib = vec![0; 40];
    dib[..16].copy_from_slice(&[40, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0]);
    dib.extend([255, 0, 0, 0, 0, 255, 0, 0]);
    copy(&[(DIB, &dib)]);
    let png = next(&changes).png.unwrap();
    assert_eq!(pixels(&png), [0, 0, 255, 255, 0, 0]);
    // Many copies in a row, of which the last one counts.
    for i in 0..5 {
        copy(&[(TEXT, &wide(&i.to_string()))]);
    }
    let mut last = next(&changes);
    while let Ok(newer) = changes.recv_timeout(Duration::from_millis(300)) {
        last = newer;
    }
    assert_eq!(last, ClipboardContent::text("4"));
}

#[test]
#[ignore = "takes over the clipboard"]
fn secrets_and_huge_copies_are_not_reported() {
    let (_clipboard, changes) = watched();
    let (zero, one) = (0_u32.to_le_bytes(), 1_u32.to_le_bytes());
    let secret = wide("secret");
    for (mark, value) in [
        ("ExcludeClipboardContentFromMonitorProcessing", &one),
        ("Clipboard Viewer Ignore", &one),
        ("CanIncludeInClipboardHistory", &zero),
        ("CanUploadToCloudClipboard", &zero),
    ] {
        copy(&[(TEXT, &secret), (named(mark), value)]);
        nothing(&changes);
    }
    copy(&[(TEXT, &wide(&"x".repeat(LIMIT + 1)))]);
    nothing(&changes);
    let fine = [
        (TEXT, &secret[..]),
        (named("CanIncludeInClipboardHistory"), &one),
    ];
    copy(&fine);
    assert_eq!(next(&changes), ClipboardContent::text("secret"));
}

#[test]
#[ignore = "takes over the clipboard"]
fn a_program_that_holds_the_clipboard_is_waited_for() {
    let (clipboard, changes) = watched();
    let clipboard = Arc::new(clipboard);
    let setter = Arc::clone(&clipboard);
    let set = hold(|| {
        let set = std::thread::spawn(move || setter.set(&ClipboardContent::text("later")));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!set.is_finished());
        set
    });
    set.join().unwrap().unwrap();
    assert!(paste(TEXT).starts_with(&wide("later")));
    // One that never lets go is an error in the end, not a hang.
    let start = Instant::now();
    hold(|| clipboard.set(&ClipboardContent::text("never")).unwrap_err());
    assert!(start.elapsed() < Duration::from_secs(4));
    nothing(&changes);
}

#[test]
#[ignore = "takes over the clipboard"]
fn it_can_be_set_while_a_change_is_reported() {
    let clipboard = Arc::new(WindowsClipboard::open(LIMIT).unwrap());
    let (heard, changes) = channel();
    let heard = Mutex::new(heard);
    let setter = Arc::downgrade(&clipboard);
    clipboard
        .watch(Box::new(move |_| {
            let set = setter
                .upgrade()
                .unwrap()
                .set(&ClipboardContent::text("answer"));
            _ = heard.lock().unwrap().send(set);
        }))
        .unwrap();
    copy(&[(TEXT, &wide("question"))]);
    let set = changes.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(set, Ok(()));
    assert!(paste(TEXT).starts_with(&wide("answer")));
}

#[test]
#[ignore = "takes over the clipboard"]
fn copied_files_go_both_ways() {
    let clipboard = WindowsClipboard::open(LIMIT).unwrap();
    let (heard, changes) = channel();
    let heard = Mutex::new(heard);
    clipboard
        .watch(Box::new(move |copied| {
            _ = heard.lock().unwrap().send(copied);
        }))
        .unwrap();
    let files = [r"C:\a b.txt", r"C:\صورة"].map(PathBuf::from).to_vec();
    let mut list = vec![0; 20];
    (list[0], list[16]) = (20, 1);
    list.extend(files.iter().flat_map(|file| wide(file.to_str().unwrap())));
    list.extend([0, 0]);
    copy(&[(TEXT, &wide("their names")), (FILES, &list)]);
    let copied = changes.recv_timeout(Duration::from_secs(5));
    assert_eq!(copied, Ok(Copied::Files(files.clone())));
    clipboard.set_files(&files).unwrap();
    assert!(paste(FILES).starts_with(&list));
    let next = changes.recv_timeout(Duration::from_millis(600));
    assert_eq!(next, Err(RecvTimeoutError::Timeout));
}
