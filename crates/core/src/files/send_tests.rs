//! The sender against a receiver written by hand.

use std::path::PathBuf;

use tempfile::TempDir;
use tokio::io::{AsyncReadExt, DuplexStream, duplex};
use tokio::task::JoinHandle;

use super::super::tests::{noise, outgoing};
use super::*;

async fn offered(file: &Outgoing) -> (DuplexStream, FileOffer, JoinHandle<Result<()>>) {
    let (mut line, other) = duplex(1000);
    let file = file.clone();
    let sender = tokio::spawn(async move {
        let (mut from, mut to) = tokio::io::split(other);
        send_file(&file, &mut to, &mut from, &mut |_| {}).await
    });
    let offer = read_message(&mut line, MAX_MESSAGE).await.unwrap();
    (line, offer, sender)
}

async fn reply(line: &mut DuplexStream, answer: FileAnswer) {
    write_message(line, &answer, MAX_MESSAGE).await.unwrap();
}

#[tokio::test]
async fn the_offer_is_the_same_each_time_until_the_file_changes() {
    let dir = TempDir::new().unwrap();
    let file = outgoing(dir.path(), "a", b"one");
    let (_, first, _) = offered(&file).await;
    let (_, second, _) = offered(&file).await;
    assert_eq!(first, second);
    assert_eq!((first.size, first.path.as_str()), (3, "a"));
    let changed = outgoing(dir.path(), "a", b"two");
    assert_ne!(offered(&changed).await.1.transfer, first.transfer);
}

#[tokio::test]
async fn what_the_other_side_says_is_passed_on() {
    let dir = TempDir::new().unwrap();
    let file = outgoing(dir.path(), "a", b"12345");
    for (answer, ok) in [
        (FileAnswer::Have, true),
        (FileAnswer::Refused, false),
        (FileAnswer::NoSpace, false),
        (FileAnswer::From(6), false),
    ] {
        let (mut line, _, sender) = offered(&file).await;
        reply(&mut line, answer).await;
        assert_eq!(sender.await.unwrap().is_ok(), ok);
    }
    for (outcome, ok) in [
        (FileOutcome::Saved, true),
        (FileOutcome::Damaged, false),
        (FileOutcome::Failed("no\nroom".into()), false),
    ] {
        let (mut line, _, sender) = offered(&file).await;
        reply(&mut line, FileAnswer::From(3)).await;
        let mut rest = [0; 2];
        line.read_exact(&mut rest).await.unwrap();
        assert_eq!(&rest, b"45");
        write_message(&mut line, &outcome, MAX_MESSAGE)
            .await
            .unwrap();
        let sent = sender.await.unwrap();
        assert_eq!(sent.is_ok(), ok);
        assert!(sent.err().is_none_or(|e| !e.to_string().contains('\n')));
    }
}

/// The receiver stops reading but keeps the stream open: the sender must not
/// wait for ever.
#[tokio::test]
async fn a_receiver_that_gives_up_half_way_is_heard() {
    let dir = TempDir::new().unwrap();
    let file = outgoing(dir.path(), "a", &noise(3_000_000));
    let (mut line, _, sender) = offered(&file).await;
    reply(&mut line, FileAnswer::From(0)).await;
    let outcome = FileOutcome::Failed("the disk broke".into());
    write_message(&mut line, &outcome, MAX_MESSAGE)
        .await
        .unwrap();
    let sent = sender.await.unwrap();
    assert!(sent.unwrap_err().to_string().contains("the disk broke"));
}

#[tokio::test]
async fn a_file_that_changes_on_the_way_is_noticed() {
    let dir = TempDir::new().unwrap();
    for (name, change) in [("grows", 4_000_000), ("shrinks", 10)] {
        let file = outgoing(dir.path(), name, &noise(3_000_000));
        let (mut line, _, sender) = offered(&file).await;
        reply(&mut line, FileAnswer::From(0)).await;
        let mut some = vec![0; 1000];
        line.read_exact(&mut some).await.unwrap();
        // The sender is held up by the small stream, so most is still unread.
        let whole = fs::OpenOptions::new().write(true).open(&file.path).unwrap();
        whole.set_len(change).unwrap();
        let mut rest = Vec::new();
        line.read_to_end(&mut rest).await.unwrap();
        assert!(some.len() + rest.len() < 3_000_000);
        let error = sender.await.unwrap().unwrap_err();
        assert!(error.to_string().contains("changed"), "{error}");
    }
}

#[tokio::test]
async fn a_file_that_is_gone_or_a_folder_is_an_error() {
    let dir = TempDir::new().unwrap();
    for path in [dir.path().join("gone"), dir.path().to_owned()] {
        let file = Outgoing {
            path: PathBuf::from(&path),
            relative: "a".into(),
            size: 1,
            fence: None,
        };
        let (mut to, mut from) = (tokio::io::sink(), tokio::io::empty());
        let sent = send_file(&file, &mut to, &mut from, &mut |_| {}).await;
        assert!(matches!(sent, Err(Error::Storage { .. })));
    }
}

/// While it waits in line, its name can get to lead somewhere else.
#[cfg(unix)]
#[tokio::test]
async fn a_file_that_was_exchanged_for_the_key_is_not_sent() {
    use super::super::Files;
    use std::sync::Arc;

    let dir = TempDir::new().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let write = |path: &str| {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(root.join(path), path).unwrap();
    };
    write("own/key");
    write("home/photos/key");
    let fence = Fence::new(vec![root.join("home")], &root.join("own")).unwrap();
    let files = Files::find_outside(&[root.join("home/photos")], &Arc::new(fence)).unwrap();
    let file = files.into_outgoing().remove(0);
    std::fs::rename(root.join("home/photos"), root.join("home/before")).unwrap();
    std::os::unix::fs::symlink(root.join("own"), root.join("home/photos")).unwrap();
    let (mut to, mut from) = (Vec::new(), tokio::io::empty());
    let sent = send_file(&file, &mut to, &mut from, &mut |_| {}).await;
    assert!(matches!(sent, Err(Error::Storage { .. })), "{sent:?}");
    assert!(to.is_empty());
}
