use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::process::Stdio;
use std::sync::mpsc::{Receiver, channel};

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_device_v1::{
    self as device, ZwlrDataControlDeviceV1,
};
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_manager_v1::ZwlrDataControlManagerV1;
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_offer_v1::ZwlrDataControlOfferV1;
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_source_v1::{
    self as source, ZwlrDataControlSourceV1,
};

use farhand_platform::Copied;

use super::*;
use crate::testing::{Sway, need};
use crate::wire::ignore_events;

const SOON: Duration = Duration::from_secs(5);
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot much of a picture";

fn copy(sway: &Sway, kind: &str, bytes: &[u8]) {
    let mut program = sway
        .program("wl-copy")
        .args(["--type", kind])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    program.stdin.take().unwrap().write_all(bytes).unwrap();
    assert!(program.wait().unwrap().success());
}

fn paste(sway: &Sway, kind: &str) -> Vec<u8> {
    let output = sway
        .program("wl-paste")
        .args(["--no-newline", "--type", kind])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output.stdout
}

fn watched(sway: &Sway) -> (Arc<LinuxClipboard>, Receiver<ClipboardContent>) {
    let clipboard = sway.desktop().clipboard().unwrap();
    let (news, heard) = channel();
    clipboard
        .watch(Box::new(move |copied| match copied {
            Copied::Content(content) => _ = news.send(content),
            Copied::Files(files) => panic!("{files:?}"),
        }))
        .unwrap();
    (clipboard, heard)
}

/// A program that offers whatever a test wants. `None` never answers.
#[derive(Default)]
struct Other {
    seat: Option<WlSeat>,
    offers: HashMap<&'static str, Option<Vec<u8>>>,
    /// Keeps the pipes open that are never answered.
    stuck: Vec<OwnedFd>,
}

ignore_events!(Other: WlSeat, ZwlrDataControlManagerV1, ZwlrDataControlOfferV1);

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Other {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        _: device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(Other, ZwlrDataControlDeviceV1, [
        device::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for Other {
    fn event(
        other: &mut Self,
        _: &ZwlrDataControlSourceV1,
        event: source::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let source::Event::Send { mime_type, fd } = event {
            match &other.offers[mime_type.as_str()] {
                Some(bytes) => File::from(fd).write_all(bytes).unwrap(),
                None => other.stuck.push(fd),
            }
        }
    }
}

fn offer(sway: &Sway, offers: &[(&'static str, Option<&[u8]>)]) -> Link<Other> {
    let mut link = Link::open(&sway.place, Other::default()).unwrap();
    let manager: ZwlrDataControlManagerV1 = link.bind(2).unwrap();
    let seat: WlSeat = link.bind(1).unwrap();
    let device = manager.get_data_device(&seat, &link.handle(), ());
    let source = manager.create_data_source(&link.handle(), ());
    for (kind, bytes) in offers {
        source.offer((*kind).into());
        let bytes = bytes.map(<[u8]>::to_vec);
        link.state.offers.insert(kind, bytes);
    }
    link.state.seat = Some(seat);
    device.set_selection(Some(&source));
    link.sync().unwrap();
    link
}

/// Lets the other program answer for a while.
fn answer(link: &mut Link<Other>, most: Duration) {
    _ = link
        .wait(std::time::Instant::now() + most, |_| false)
        .unwrap();
}

#[test]
fn what_other_programs_copy_arrives() {
    need!("sway", "swaymsg", "wl-copy", "wl-paste");
    let sway = Sway::start("");
    copy(&sway, "text/plain", b"from before");
    let (_clipboard, heard) = watched(&sway);

    copy(&sway, "text/plain;charset=utf-8", "مرحبا 😀".as_bytes());
    let first = heard.recv_timeout(SOON).unwrap();
    assert_eq!(first, ClipboardContent::text("مرحبا 😀"));
    copy(&sway, "text/html", b"<b>bold</b>");
    let html = heard.recv_timeout(SOON).unwrap().html;
    assert_eq!(html.as_deref(), Some("<b>bold</b>"));
    copy(&sway, "image/png", PNG);
    let png = heard.recv_timeout(SOON).unwrap().png;
    assert_eq!(png.as_deref(), Some(PNG));
    let big = "0123456789".repeat(1 << 20);
    copy(&sway, "text/plain", big.as_bytes());
    assert!(heard.recv_timeout(SOON).unwrap().text.unwrap() == big);

    // Nothing farhand carries, something that only says it is a picture, and
    // an empty clipboard.
    copy(&sway, "application/x-other", b"?");
    copy(&sway, "image/png", b"GIF89a");
    let cleared = sway.program("wl-copy").arg("--clear").status().unwrap();
    assert!(cleared.success());
    assert!(heard.recv_timeout(Duration::from_millis(500)).is_err());
}

/// The setting goes to 256 MB, so nothing below that may be dropped here.
#[test]
fn a_very_large_copy_arrives_up_to_the_limit() {
    need!("sway", "wl-copy");
    let sway = Sway::start("");
    let (_clipboard, heard) = watched(&sway);
    copy(&sway, "text/plain", &vec![b'x'; 70 << 20]);
    let content = heard.recv_timeout(SOON * 4).unwrap();
    assert_eq!(content.text.map(|text| text.len()), Some(70 << 20));
}

#[test]
fn a_copy_in_several_forms_comes_as_one() {
    need!("sway", "swaymsg");
    let sway = Sway::start("");
    let (_clipboard, heard) = watched(&sway);
    let mut other = offer(
        &sway,
        &[
            ("text/plain", Some(b"plain")),
            ("text/html", Some(b"<i>plain</i>")),
            ("image/png", Some(PNG)),
            ("STRING", Some(b"worse")),
            ("x-kde-passwordManagerHint", Some(b"public")),
        ],
    );
    answer(&mut other, Duration::from_millis(500));
    let content = heard.recv_timeout(SOON).unwrap();
    assert_eq!(content.text.as_deref(), Some("plain"));
    assert_eq!(content.html.as_deref(), Some("<i>plain</i>"));
    assert_eq!(content.png.as_deref(), Some(PNG));
    assert!(heard.try_recv().is_err());
}

#[test]
fn passwords_stay_here() {
    need!("sway", "swaymsg");
    let sway = Sway::start("");
    let (_clipboard, heard) = watched(&sway);
    for hint in [&b"secret"[..], b"secret\n", b""] {
        let mut other = offer(
            &sway,
            &[
                ("text/plain", Some(b"hunter2")),
                ("x-kde-passwordManagerHint", Some(hint)),
            ],
        );
        answer(&mut other, Duration::from_millis(300));
        assert!(heard.try_recv().is_err());
    }
}

#[test]
fn a_program_that_never_answers_holds_nothing_up() {
    need!("sway", "swaymsg", "wl-copy", "wl-paste");
    let sway = Sway::start("");
    let (clipboard, heard) = watched(&sway);
    let mut stuck = offer(&sway, &[("text/plain", None)]);
    answer(&mut stuck, Duration::from_millis(200));
    assert_eq!(stuck.state.stuck.len(), 1);
    // Both ways go on at once.
    copy(&sway, "text/plain", b"next");
    let next = heard.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(next, ClipboardContent::text("next"));
    clipboard.set(&ClipboardContent::text("ours")).unwrap();
    assert_eq!(paste(&sway, "text/plain"), b"ours");
}

#[test]
fn what_farhand_puts_there_can_be_pasted() {
    need!("sway", "swaymsg", "wl-copy", "wl-paste");
    let sway = Sway::start("");
    let (clipboard, heard) = watched(&sway);
    let big = "سلام ".repeat(10 << 20 >> 3);
    let content = ClipboardContent {
        text: Some(big.clone()),
        html: Some("<p>سلام</p>".into()),
        png: Some(PNG.to_vec()),
    };
    clipboard.set(&content).unwrap();
    assert!(paste(&sway, "text/plain;charset=utf-8") == big.as_bytes());
    assert!(paste(&sway, "UTF8_STRING") == big.as_bytes());
    assert_eq!(paste(&sway, "text/html"), "<p>سلام</p>".as_bytes());
    assert_eq!(paste(&sway, "image/png"), PNG);

    // Our own copies are not news, and the next one replaces the last.
    clipboard.set(&ClipboardContent::text("second")).unwrap();
    assert_eq!(paste(&sway, "text/plain"), b"second");
    let types = sway
        .program("wl-paste")
        .arg("--list-types")
        .output()
        .unwrap();
    let types = String::from_utf8(types.stdout).unwrap();
    assert!(
        types.contains("text/plain") && !types.contains("image/png"),
        "{types}"
    );
    clipboard.set(&ClipboardContent::default()).unwrap();
    let empty = sway.program("wl-paste").output().unwrap();
    assert!(!empty.status.success());
    assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
}

#[test]
fn a_desktop_that_ends_closes_the_clipboard() {
    need!("sway", "swaymsg");
    let sway = Sway::start("");
    let desktop = sway.desktop();
    let clipboard = desktop.clipboard().unwrap();
    assert!(Arc::ptr_eq(&clipboard, &desktop.clipboard().unwrap()));
    _ = sway.program("swaymsg").arg("exit").output();
    crate::testing::eventually("the clipboard closes", || {
        (!clipboard.is_open()).then_some(())
    });
    let lost = clipboard.set(&ClipboardContent::text("late")).unwrap_err();
    assert!(matches!(lost, Error::Lost(_)), "{lost:?}");
    assert!(clipboard.watch(Box::new(|_| {})).is_err());
    assert!(desktop.clipboard().is_err());
}

#[test]
fn copied_files_go_both_ways() {
    need!("sway", "swaymsg", "wl-copy", "wl-paste");
    let sway = Sway::start("");
    let clipboard = sway.desktop().clipboard().unwrap();
    let (news, heard) = channel();
    clipboard
        .watch(Box::new(move |copied| _ = news.send(copied)))
        .unwrap();
    // As a file manager does it, with the names as text beside them.
    let mut other = offer(
        &sway,
        &[
            ("text/plain", Some(b"/a b")),
            ("text/uri-list", Some(b"file:///a%20b\r\nfile:///c\r\n")),
        ],
    );
    answer(&mut other, Duration::from_millis(500));
    let files = vec![PathBuf::from("/a b"), PathBuf::from("/c")];
    assert_eq!(heard.recv_timeout(SOON), Ok(Copied::Files(files.clone())));
    // A link that was copied in a browser stays a text.
    let mut other = offer(
        &sway,
        &[
            ("text/plain", Some(b"https://example.com")),
            ("text/uri-list", Some(b"https://example.com")),
        ],
    );
    answer(&mut other, Duration::from_millis(500));
    let link = ClipboardContent::text("https://example.com");
    assert_eq!(heard.recv_timeout(SOON), Ok(Copied::Content(link)));

    clipboard.set_files(&files).unwrap();
    let list = b"file:///a%20b\r\nfile:///c\r\n";
    assert_eq!(paste(&sway, "text/uri-list"), list);
    let gnome = paste(&sway, "x-special/gnome-copied-files");
    assert_eq!(gnome, b"copy\nfile:///a%20b\nfile:///c");
    assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
}
