//! The clipboard and files between two PCs.

use std::fs;
use std::io::Write;
use std::process::Stdio;

use farhand_linux::testing::eventually;

use crate::notes::Notes;
use crate::pc::Pc;
use crate::picture::paired;
use crate::{alone, need};

fn copy(pc: &Pc, kind: &str, bytes: &[u8]) {
    let mut program = pc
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

fn arrives(pc: &Pc, kind: &str, bytes: &[u8]) {
    eventually(&format!("{kind} on {}", pc.name), || {
        let output = pc
            .program("wl-paste")
            .args(["--no-newline", "--type", kind])
            .output()
            .unwrap();
        (output.status.success() && output.stdout == bytes).then_some(())
    });
}

fn picture(width: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut png = png::Encoder::new(&mut bytes, width, 100);
    png.set_color(png::ColorType::Rgb);
    let mut png = png.write_header().unwrap();
    let pixels: Vec<u8> = (0..width * 300).map(|n| (n * 7 % 251) as u8).collect();
    png.write_image_data(&pixels).unwrap();
    drop(png);
    bytes
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn what_is_copied_on_one_is_pasted_on_the_other() {
    let _alone = alone();
    need(&["wl-copy"]);
    let mut session = paired("", "", &|_| {});
    session.start();
    session.connect();
    eventually("the session", || {
        let said = session.host.ask(&["status"]).unwrap();
        said.contains("laptop: Controls this PC").then_some(())
    });
    let (host, viewer) = (&session.host, &session.viewer);
    for (from, to, width) in [(host, viewer, 200), (viewer, host, 201)] {
        let arabic = format!("مرحبًا بالعالم، من {} 😀", from.name);
        copy(from, "text/plain;charset=utf-8", arabic.as_bytes());
        arrives(to, "text/plain;charset=utf-8", arabic.as_bytes());
        let html = format!("<b>سلام</b> from {}", from.name);
        copy(from, "text/html", html.as_bytes());
        arrives(to, "text/html", html.as_bytes());
        // Of another size each time, because for a few seconds a device
        // takes a picture like the one it was just given for that one.
        let picture = picture(width);
        copy(from, "image/png", &picture);
        arrives(to, "image/png", &picture);
        let long = from.name.repeat(400_000);
        copy(from, "text/plain", long.as_bytes());
        arrives(to, "text/plain", long.as_bytes());
        // As a file manager copies a folder, and pastes it there.
        let folder = from.home.join(format!("صور {}", from.name));
        fs::create_dir_all(folder.join("inside")).unwrap();
        fs::write(folder.join("inside/a.txt"), from.name).unwrap();
        let address = format!("file://{}\r\n", folder.display());
        copy(from, "text/uri-list", address.as_bytes());
        let pasted = eventually("a copied folder", || {
            let kind = "x-special/gnome-copied-files";
            let list = to.program("wl-paste").args(["--type", kind]).output();
            let list = String::from_utf8(list.unwrap().stdout).unwrap();
            let address = list.strip_prefix("copy\nfile://")?.trim().to_owned();
            address.ends_with(&from.name).then_some(address)
        });
        let pasted = pasted
            .replace("%20", " ")
            .replace("%D8%B5%D9%88%D8%B1", "صور");
        let text = fs::read_to_string(format!("{pasted}/inside/a.txt")).unwrap();
        assert_eq!(text, from.name);
        assert!(!pasted.starts_with(&*folder.to_string_lossy()));
    }
}

#[test]
#[ignore = "scripts/e2e.sh runs it"]
fn files_and_a_folder_arrive_whole() {
    let _alone = alone();
    let mut session = paired("", "", &|_| {});
    session.start();
    let (host, viewer) = (&session.host, &session.viewer);
    let (notes, sender) = (Notes::on(host), Notes::on(viewer));
    let from = viewer.home.join("to send");
    fs::create_dir_all(from.join("photos/صور")).unwrap();
    let big: Vec<u8> = (0..30_000_000_u32)
        .map(|n| (n.wrapping_mul(n) >> 7) as u8)
        .collect();
    fs::write(from.join("film.bin"), &big).unwrap();
    fs::write(from.join("photos/صور/one.txt"), "واحد").unwrap();
    fs::write(from.join("photos/empty"), "").unwrap();
    // As someone in that folder types it, with no session open.
    let said = viewer
        .program(env!("CARGO_BIN_EXE_farhand"))
        .current_dir(&from)
        .args(["send", "de", "film.bin", "photos"])
        .output()
        .unwrap();
    assert!(said.status.success(), "{said:?}");
    let to = host.home.join("Downloads");
    eventually("the files", || {
        let film = fs::read(to.join("film.bin")).ok()?;
        let text = fs::read_to_string(to.join("photos/صور/one.txt")).ok()?;
        let empty = fs::read(to.join("photos/empty")).ok()?;
        (film == big && text == "واحد" && empty.is_empty()).then_some(())
    });
    // Nobody has the window open there, so the desktop says it.
    notes.wait_for("laptop", "3 files arrived");
    // The other way, and the same name again.
    let file = host.home.join("film.bin");
    let to = viewer.home.join("Downloads");
    for (text, name) in [("first", "film.bin"), ("second", "film (1).bin")] {
        fs::write(&file, text).unwrap();
        let file = file.display().to_string();
        host.ask(&["send", "laptop", &file]).unwrap();
        eventually(name, || {
            let there = fs::read(to.join(name)).ok()?;
            (there == text.as_bytes()).then_some(())
        });
    }
    // One that can't get through is told of too.
    fs::remove_dir_all(host.home.join("Downloads")).unwrap();
    fs::write(host.home.join("Downloads"), "in the way").unwrap();
    let file = file.display().to_string();
    viewer.ask(&["send", "desk", &file]).unwrap();
    sender.wait_for("desk", "film.bin didn't get through");
    assert!(viewer.ask(&["send", "desk", "/no/such/file"]).is_err());
    assert!(viewer.ask(&["send", "nobody", &file]).is_err());
}
