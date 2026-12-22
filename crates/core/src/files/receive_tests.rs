//! The receiver against a sender written by hand, which may lie.

use tempfile::TempDir;
use tokio::io::{AsyncWriteExt, DuplexStream, duplex};
use tokio::task::JoinHandle;

use super::super::partial::PRIVATE_FOLDER;
use super::super::tests::noise;
use super::*;

struct Peer {
    line: DuplexStream,
    receiver: JoinHandle<(Result<PathBuf>, bool)>,
}

impl Peer {
    async fn offer(folder: &Path, offer: &FileOffer) -> (Self, FileAnswer) {
        let (mut line, other) = duplex(1 << 20);
        let folder = folder.to_owned();
        let receiver = tokio::spawn(async move {
            let (mut from, mut to) = tokio::io::split(other);
            let mut offered = false;
            let kept = receive_file(
                &folder,
                &mut to,
                &mut from,
                &mut |_| offered = true,
                &mut |_| {},
            )
            .await;
            (kept, offered)
        });
        write_message(&mut line, offer, MAX_MESSAGE).await.unwrap();
        let answer = read_message(&mut line, MAX_MESSAGE).await.unwrap();
        (Self { line, receiver }, answer)
    }

    async fn outcome(mut self) -> (FileOutcome, Result<PathBuf>) {
        let outcome = read_message(&mut self.line, MAX_MESSAGE).await.unwrap();
        (outcome, self.receiver.await.unwrap().0)
    }
}

fn offer(path: &str, bytes: &[u8]) -> FileOffer {
    FileOffer {
        transfer: [1; 16],
        path: path.to_owned(),
        size: bytes.len() as u64,
        hash: *blake3::hash(bytes).as_bytes(),
    }
}

fn is_empty(folder: &Path) -> bool {
    fs::read_dir(folder).unwrap().count() == 0
}

#[tokio::test]
async fn a_hostile_name_is_refused_before_anyone_hears_of_it() {
    let dir = TempDir::new().unwrap();
    let folder = dir.path().join("downloads");
    fs::create_dir(&folder).unwrap();
    for name in [
        "../out",
        "/tmp/out",
        "C:\\out",
        "a/../../out",
        "NUL.txt",
        "x:y",
        "",
        "a\0",
    ] {
        let (peer, answer) = Peer::offer(&folder, &offer(name, b"x")).await;
        assert_eq!(answer, FileAnswer::Refused, "{name:?}");
        let (kept, offered) = peer.receiver.await.unwrap();
        assert!(kept.is_err() && !offered);
    }
    assert!(is_empty(&folder));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn damaged_bytes_are_thrown_away_and_the_next_try_starts_over() {
    let dir = TempDir::new().unwrap();
    let bytes = noise(300_000);
    let offer = offer("a", &bytes);
    let (mut peer, answer) = Peer::offer(dir.path(), &offer).await;
    assert_eq!(answer, FileAnswer::From(0));
    let mut bad = bytes.clone();
    bad[299_999] ^= 1;
    peer.line.write_all(&bad).await.unwrap();
    let (outcome, kept) = peer.outcome().await;
    assert_eq!(outcome, FileOutcome::Damaged);
    assert!(kept.is_err());
    assert!(is_empty(dir.path()));
    let (_, answer) = Peer::offer(dir.path(), &offer).await;
    assert_eq!(answer, FileAnswer::From(0));
}

#[tokio::test]
async fn a_partial_file_that_went_bad_on_the_disk_is_noticed() {
    let dir = TempDir::new().unwrap();
    let bytes = noise(300_000);
    let offer = offer("a", &bytes);
    let (mut peer, _) = Peer::offer(dir.path(), &offer).await;
    peer.line.write_all(&bytes[..200_000]).await.unwrap();
    drop(peer.line);
    assert!(peer.receiver.await.unwrap().0.is_err());

    let private = dir.path().join(PRIVATE_FOLDER);
    let part = fs::read_dir(&private)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut there = fs::read(&part).unwrap();
    assert!(there == bytes[..200_000]);
    there[5] ^= 1;
    fs::write(&part, there).unwrap();
    let (mut peer, answer) = Peer::offer(dir.path(), &offer).await;
    assert_eq!(answer, FileAnswer::From(200_000));
    peer.line.write_all(&bytes[200_000..]).await.unwrap();
    assert_eq!(peer.outcome().await.0, FileOutcome::Damaged);
    assert!(is_empty(dir.path()));
}

#[tokio::test]
async fn bytes_past_the_promised_size_are_never_kept() {
    let dir = TempDir::new().unwrap();
    let (mut peer, _) = Peer::offer(dir.path(), &offer("a", b"12345")).await;
    peer.line.write_all(b"12345 and much more").await.unwrap();
    let (outcome, kept) = peer.outcome().await;
    assert_eq!(outcome, FileOutcome::Saved);
    assert_eq!(fs::read(kept.unwrap()).unwrap(), b"12345");
}

#[tokio::test]
async fn fewer_bytes_than_promised_are_not_a_file() {
    let dir = TempDir::new().unwrap();
    let (mut peer, _) = Peer::offer(dir.path(), &offer("a", b"12345")).await;
    peer.line.write_all(b"1234").await.unwrap();
    drop(peer.line);
    assert!(peer.receiver.await.unwrap().0.is_err());
    assert!(!dir.path().join("a").exists());
}

#[tokio::test]
async fn a_file_larger_than_the_disk_gets_no_space() {
    let dir = TempDir::new().unwrap();
    for size in [u64::MAX, 1 << 60] {
        let offer = FileOffer {
            size,
            ..offer("a", b"")
        };
        let (peer, answer) = Peer::offer(dir.path(), &offer).await;
        assert_eq!(answer, FileAnswer::NoSpace);
        assert!(peer.receiver.await.unwrap().0.is_err());
        assert!(is_empty(dir.path()));
    }
}

#[tokio::test]
async fn a_download_folder_that_is_a_file_is_refused() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    let (peer, answer) = Peer::offer(&file, &offer("a", b"x")).await;
    assert_eq!(answer, FileAnswer::Refused);
    let kept = peer.receiver.await.unwrap().0;
    assert!(matches!(kept, Err(Error::Storage { .. })));
}

#[tokio::test]
async fn a_message_over_the_limit_is_not_read() {
    let (mut line, mut other) = duplex(100);
    line.write_all(&u32::MAX.to_le_bytes()).await.unwrap();
    let read = read_message::<FileOffer, _>(&mut other, MAX_MESSAGE).await;
    assert!(matches!(read, Err(Error::Network(_))));
}

/// The error when the disk itself is full, on a disk that always is.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_has_the_kind_we_look_for() {
    let full = fs::write("/dev/full", "x").unwrap_err();
    assert_eq!(full.kind(), io::ErrorKind::StorageFull);
}
