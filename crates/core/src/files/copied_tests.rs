use tempfile::TempDir;

use super::*;

const MOST: u64 = 1 << 20;

fn write(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Everything that goes over the wire for these files.
async fn sent(files: &[Outgoing]) -> Vec<u8> {
    let mut wire = Vec::new();
    send_copied(&mut wire, files).await.unwrap();
    wire
}

async fn received(mut wire: &[u8], to: &Path) -> Result<Vec<PathBuf>> {
    receive_copied(&mut wire, to, MOST).await
}

#[tokio::test]
async fn files_and_folders_arrive_as_they_were() {
    let (here, there) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let large = vec![7; CHUNK + 5];
    write(here.path(), "large.bin", &large);
    write(here.path(), "trip/صورة.jpg", b"picture");
    write(here.path(), "trip/day 1/empty.txt", b"");
    let paths = ["large.bin", "trip"].map(|name| here.path().join(name));
    let files = sendable(&paths, MOST).unwrap();
    let top = received(&sent(&files).await, there.path()).await.unwrap();
    let names: Vec<_> = top.iter().map(|path| path.file_name().unwrap()).collect();
    assert_eq!(names, ["large.bin", "trip"]);
    assert_eq!(fs::read(&top[0]).unwrap(), large);
    assert_eq!(fs::read(top[1].join("صورة.jpg")).unwrap(), b"picture");
    assert_eq!(fs::read(top[1].join("day 1/empty.txt")).unwrap(), b"");
    assert_eq!(fs::read_dir(top[1].parent().unwrap()).unwrap().count(), 2);
    assert!(came_here(there.path(), &top) && !came_here(there.path(), &paths));

    // Only the newest two are kept, and none for a new start.
    for _ in 0..3 {
        received(&sent(&files).await, there.path()).await.unwrap();
    }
    let kept = fs::read_dir(there.path().join(FOLDER)).unwrap();
    assert_eq!(kept.count(), 2);
    forget(there.path());
    assert!(!there.path().join(FOLDER).exists());
}

/// Whatever this side needs for itself while they come has to be elsewhere.
#[tokio::test]
async fn every_name_arrives_as_it_is() {
    let (here, there) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    for (path, names) in [("part", ["part", "z"]), ("files/part", ["files", "z"])] {
        write(here.path(), path, b"theirs");
        write(here.path(), "z", b"last");
        let paths = names.map(|name| here.path().join(name));
        let files = sendable(&paths, MOST).unwrap();
        let top = received(&sent(&files).await, there.path()).await.unwrap();
        let arrived: Vec<_> = top.iter().map(|path| path.file_name().unwrap()).collect();
        assert_eq!(arrived, names);
        let beside = top[0].parent().unwrap();
        assert_eq!(fs::read(beside.join(path)).unwrap(), b"theirs");
        assert_eq!(fs::read_dir(beside).unwrap().count(), 2);
    }
}

#[tokio::test]
async fn too_much_stays_here() {
    let here = TempDir::new().unwrap();
    write(here.path(), "a", &[1; 600]);
    write(here.path(), "b", &[1; 600]);
    let paths = ["a", "b"].map(|name| here.path().join(name));
    assert!(sendable(&paths, 1200).is_some());
    assert!(sendable(&paths, 1199).is_none());
    assert!(sendable(&[here.path().join("gone")], MOST).is_none());
}

/// The other device may be anybody who was paired once.
#[tokio::test]
async fn nothing_leaves_the_folder_or_passes_the_limit() {
    let there = TempDir::new().unwrap();
    let wire = |files: &[(&str, u64)]| {
        let files = files.iter().map(|(path, size)| CopiedFile {
            path: (*path).into(),
            size: *size,
        });
        let mut wire = Vec::new();
        farhand_proto::write_frame(&mut wire, &CopiedFiles(files.collect()), MAX_MESSAGE).unwrap();
        wire
    };
    let many: Vec<_> = (0..=MOST_FILES).map(|_| ("a", 0)).collect();
    for bad in [
        &[("../a", 0)][..],
        &[("/etc/a", 0)],
        &[("ok", 0), ("a/../../b", 0)],
        &[("a", MOST), ("b", 1)],
        &[("a", u64::MAX), ("b", 2)],
        &[],
        &many,
    ] {
        assert!(received(&wire(bad), there.path()).await.is_err());
        assert!(!there.path().join(FOLDER).exists(), "{:?}", bad.first());
    }
    // It promised more than it sends.
    let mut short = wire(&[("a", 10)]);
    short.extend(b"half");
    assert!(received(&short, there.path()).await.is_err());
}
