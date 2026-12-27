use std::fs;
use std::io::Write;
use std::path::Path;

use tempfile::TempDir;
use tokio::io::{AsyncReadExt, DuplexStream, copy, duplex, split};

use super::*;
use crate::Result;

/// Bytes that don't repeat, so that a piece in the wrong place shows.
pub(super) fn noise(len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    blake3::Hasher::new().finalize_xof().fill(&mut bytes);
    bytes
}

pub(super) fn outgoing(folder: &Path, name: &str, bytes: &[u8]) -> Outgoing {
    let path = folder.join("source");
    fs::write(&path, bytes).unwrap();
    Outgoing {
        path,
        relative: name.to_owned(),
        size: bytes.len() as u64,
        fence: None,
    }
}

pub(super) struct Run {
    pub sent: Result<()>,
    pub kept: Result<PathBuf>,
    pub sender_saw: Vec<u64>,
    pub receiver_saw: Vec<u64>,
}

async fn run_over(file: &Outgoing, folder: &Path, ends: (DuplexStream, DuplexStream)) -> Run {
    let (mut sender_saw, mut receiver_saw) = (Vec::new(), Vec::new());
    let sending = async {
        let (mut from, mut to) = split(ends.0);
        send_file(file, &mut to, &mut from, &mut |n| sender_saw.push(n)).await
    };
    let receiving = async {
        let (mut from, mut to) = split(ends.1);
        let mut offered = false;
        let mut on_offer = |_: &farhand_proto::FileOffer| offered = true;
        let mut on_progress = |n| receiver_saw.push(n);
        let kept = receive_file(folder, &mut to, &mut from, &mut on_offer, &mut on_progress).await;
        assert!(offered || kept.is_err());
        kept
    };
    let (sent, kept) = tokio::join!(sending, receiving);
    Run {
        sent,
        kept,
        sender_saw,
        receiver_saw,
    }
}

pub(super) async fn run(file: &Outgoing, folder: &Path) -> Run {
    run_over(file, folder, duplex(100_000)).await
}

/// The line breaks once the sender has sent `bytes`.
async fn run_cut(file: &Outgoing, folder: &Path, bytes: u64) -> Run {
    let (sender, near) = duplex(10_000);
    let (far, receiver) = duplex(10_000);
    let line = async move {
        let (near_from, mut near_to) = split(near);
        let (mut far_from, mut far_to) = split(far);
        let mut near_from = near_from.take(bytes);
        tokio::select! {
            _ = copy(&mut near_from, &mut far_to) => {}
            _ = copy(&mut far_from, &mut near_to) => {}
        }
    };
    tokio::join!(run_over(file, folder, (sender, receiver)), line).0
}

#[tokio::test(flavor = "multi_thread")]
async fn files_of_every_size_and_name_arrive_whole() {
    let dir = TempDir::new().unwrap();
    let folder = dir.path().join("not made yet");
    let sizes = [
        0,
        1,
        FEW_AND_ONE,
        CHUNK - 1,
        CHUNK,
        CHUNK + 1,
        5 * CHUNK + 77,
    ];
    for (n, size) in sizes.into_iter().enumerate() {
        let bytes = noise(size);
        let name = format!("صور/بغداد {n}/🎉.jpg");
        let file = outgoing(dir.path(), &name, &bytes);
        let run = run(&file, &folder).await;
        run.sent.unwrap();
        let kept = run.kept.unwrap();
        assert_eq!(kept, folder.join(&name));
        assert!(fs::read(kept).unwrap() == bytes, "{size}");
        for saw in [run.sender_saw, run.receiver_saw] {
            assert!(saw.is_sorted());
            assert_eq!(*saw.last().unwrap(), size as u64);
        }
        assert!(!folder.join(partial::PRIVATE_FOLDER).exists());
    }
}
const FEW_AND_ONE: usize = 64 * 1024 + 1;

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_arrives_as_it_was() {
    let dir = TempDir::new().unwrap();
    let from = dir.path().join("مجلد");
    let names = ["a", "b/a", "b/ج/a.txt", "b/empty"];
    for name in names {
        let path = from.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = if name == "b/empty" { "" } else { name };
        fs::write(path, bytes).unwrap();
    }
    let into = TempDir::new().unwrap();
    for file in collect(std::slice::from_ref(&from)).unwrap() {
        run(&file, into.path()).await.kept.unwrap();
    }
    for name in names {
        let there = fs::read(into.path().join("مجلد").join(name)).unwrap();
        assert_eq!(there, fs::read(from.join(name)).unwrap());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_break_anywhere_carries_on_from_there() {
    let dir = TempDir::new().unwrap();
    let bytes = noise(3 * CHUNK + 1234);
    let file = outgoing(dir.path(), "a/b.bin", &bytes);
    let whole = bytes.len() as u64;
    let cuts = [
        0,
        3,
        50,
        200,
        5000,
        70_000,
        CHUNK as u64,
        CHUNK as u64 + 99,
        whole,
    ];
    for cut in cuts {
        let folder = TempDir::new().unwrap();
        let broken = run_cut(&file, folder.path(), cut).await;
        assert!(broken.sent.is_err() && broken.kept.is_err(), "{cut}");
        let reached = broken.receiver_saw.last().copied().unwrap_or(0);
        assert!(!folder.path().join("a").exists());
        let run = run(&file, folder.path()).await;
        run.sent.unwrap();
        assert!(fs::read(run.kept.unwrap()).unwrap() == bytes);
        // Not one byte that had arrived is sent again.
        assert_eq!(run.receiver_saw[0], reached, "{cut}");
        assert_eq!(run.sender_saw[0], reached);
        assert!(cut < 5000 || reached > 0);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn many_breaks_in_a_row_still_get_there() {
    let dir = TempDir::new().unwrap();
    let folder = TempDir::new().unwrap();
    let bytes = noise(CHUNK * 2);
    let file = outgoing(dir.path(), "b.bin", &bytes);
    let mut tries = 0;
    let kept = loop {
        tries += 1;
        if let Ok(kept) = run_cut(&file, folder.path(), 150_000).await.kept {
            break kept;
        }
        assert!(tries < 20);
    };
    assert!(tries > 5 && fs::read(kept).unwrap() == bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_it_keeps_what_arrived() {
    let dir = TempDir::new().unwrap();
    let folder = TempDir::new().unwrap();
    let bytes = noise(8 * CHUNK);
    let file = outgoing(dir.path(), "b.bin", &bytes);
    let (a, b) = duplex(10_000);
    let (mut a_from, mut a_to) = split(a);
    let (mut b_from, mut b_to) = split(b);
    let (halfway, stop) = tokio::sync::oneshot::channel();
    let mut halfway = Some(halfway);
    let mut on_progress = |n: u64| {
        if n > 4 * CHUNK as u64 {
            halfway.take().map(|h| h.send(()));
        }
    };
    let (mut on_sent, mut on_offer) = (|_| {}, |_: &farhand_proto::FileOffer| {});
    tokio::select! {
        _ = send_file(&file, &mut a_to, &mut a_from, &mut on_sent) => panic!("ended"),
        _ = receive_file(folder.path(), &mut b_to, &mut b_from, &mut on_offer, &mut on_progress)
            => panic!("ended"),
        _ = stop => {}
    }
    let run = run(&file, folder.path()).await;
    assert!(fs::read(run.kept.unwrap()).unwrap() == bytes);
    assert!(run.receiver_saw[0] >= 3 * CHUNK as u64);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_file_again_is_already_there() {
    let dir = TempDir::new().unwrap();
    let folder = TempDir::new().unwrap();
    // Another file has its name, so the first try is kept as "a (1)".
    fs::write(folder.path().join("a.bin"), noise(1000).repeat(2)).unwrap();
    let file = outgoing(dir.path(), "a.bin", &noise(2000));
    let first = run(&file, folder.path()).await.kept.unwrap();
    assert_eq!(first, folder.path().join("a (1).bin"));
    let again = run(&file, folder.path()).await;
    again.sent.unwrap();
    assert_eq!(again.kept.unwrap(), first);
    assert_eq!(
        (again.sender_saw, again.receiver_saw),
        (vec![2000], vec![2000])
    );
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn several_at_once_with_one_name_are_all_kept() {
    let folder = TempDir::new().unwrap();
    let runs = (1..=12).map(|n| {
        let into = folder.path().to_owned();
        tokio::spawn(async move {
            let dir = TempDir::new().unwrap();
            // Two of each: the same file twice at once is fine too.
            let bytes = noise(n / 2 * 100_000 + 1);
            let file = outgoing(dir.path(), "x/same.bin", &bytes);
            let kept = run(&file, &into).await.kept.unwrap();
            assert!(fs::read(kept).unwrap() == bytes);
        })
    });
    for run in runs.collect::<Vec<_>>() {
        run.await.unwrap();
    }
}

/// How fast this side is without a network. Run it with
/// `cargo test --release -p farhand-core -- --ignored --nocapture speed`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures speed"]
async fn speed() {
    let dir = TempDir::new().unwrap();
    let piece = noise(1 << 20);
    for size in [100_usize << 20, 1 << 30] {
        // Not all in memory, which is measured too.
        let file = outgoing(dir.path(), "big", b"");
        let mut whole = File::create(&file.path).unwrap();
        for _ in 0..size >> 20 {
            whole.write_all(&piece).unwrap();
        }
        drop(whole);
        let folder = TempDir::new().unwrap();
        let start = std::time::Instant::now();
        run_over(&file, folder.path(), duplex(1 << 20))
            .await
            .sent
            .unwrap();
        let took = start.elapsed().as_secs_f64();
        println!("{} MiB: {:.0} MB/s", size >> 20, size as f64 / took / 1e6);
    }
    let small = outgoing(dir.path(), "small", b"small");
    let folder = TempDir::new().unwrap();
    let start = std::time::Instant::now();
    for n in 0..1000 {
        let file = Outgoing {
            relative: format!("f/{n}"),
            ..small.clone()
        };
        run(&file, folder.path()).await.sent.unwrap();
    }
    println!("1000 small files: {:?}", start.elapsed());
    #[cfg(target_os = "linux")]
    for line in fs::read_to_string("/proc/self/status").unwrap().lines() {
        if line.starts_with("VmHWM") {
            println!("{line}");
        }
    }
}
