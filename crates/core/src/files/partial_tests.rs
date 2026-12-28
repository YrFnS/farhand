use std::sync::{Arc, Barrier};

use tempfile::TempDir;

use super::*;

fn offer(size: u64, name: &str) -> FileOffer {
    FileOffer {
        transfer: [7; 16],
        path: name.to_owned(),
        size,
        hash: *blake3::hash(name.as_bytes()).as_bytes(),
    }
}

fn whole(root: &Path, name: &str) -> Partial {
    let (mut partial, _) = Partial::open(root, &offer(name.len() as u64, name)).unwrap();
    partial.append(name.as_bytes()).unwrap();
    partial
}

#[test]
fn a_file_is_one_transfers_own_and_the_next_carries_on() {
    let dir = TempDir::new().unwrap();
    let (mut first, len) = Partial::open(dir.path(), &offer(5, "a")).unwrap();
    assert_eq!(len, 0);
    first.append(b"abc").unwrap();
    // The same one again meanwhile: its own file, not the first one's.
    let (second, len) = Partial::open(dir.path(), &offer(5, "a")).unwrap();
    assert_eq!(len, 0);
    assert_ne!(first.base, second.base);
    drop((first, second));
    let (again, len) = Partial::open(dir.path(), &offer(5, "a")).unwrap();
    assert_eq!(len, 3);
    drop(again);
    // Another size or hash is another file.
    let (_other, len) = Partial::open(dir.path(), &offer(6, "a")).unwrap();
    assert_eq!(len, 0);
}

#[test]
fn a_partial_file_longer_than_the_offer_starts_over() {
    let dir = TempDir::new().unwrap();
    let (mut partial, _) = Partial::open(dir.path(), &offer(2, "a")).unwrap();
    partial.append(b"abc").unwrap();
    drop(partial);
    let (_partial, len) = Partial::open(dir.path(), &offer(2, "a")).unwrap();
    assert_eq!(len, 0);
}

#[test]
fn stale_ones_go_and_those_in_use_stay() {
    let dir = TempDir::new().unwrap();
    let private = dir.path().join(PRIVATE_FOLDER);
    let (used, _) = Partial::open(dir.path(), &offer(1, "used")).unwrap();
    for name in ["old.part", "old.done", "not ours"] {
        fs::write(private.join(name), "x").unwrap();
    }
    clean_up(&private, STALE);
    assert_eq!(fs::read_dir(&private).unwrap().count(), 4);
    clean_up(&private, Duration::ZERO);
    assert!(private.join("not ours").exists());
    assert!(used.base.with_extension(PART).exists());
    assert_eq!(fs::read_dir(&private).unwrap().count(), 2);
}

#[test]
fn a_week_old_one_is_stale() {
    let dir = TempDir::new().unwrap();
    let (partial, _) = Partial::open(dir.path(), &offer(1, "a")).unwrap();
    let path = partial.base.with_extension(PART);
    let old = std::time::SystemTime::now() - STALE - Duration::from_secs(60);
    partial.file.set_modified(old).unwrap();
    drop(partial);
    clean_up(&dir.path().join(PRIVATE_FOLDER), STALE);
    assert!(!path.exists());
}

#[test]
fn names_that_are_taken_get_a_number_and_nothing_is_replaced() {
    let dir = TempDir::new().unwrap();
    let path = SafePath::parse("a.txt").unwrap();
    fs::write(dir.path().join("a.txt"), "mine").unwrap();
    fs::create_dir(dir.path().join("a (1).txt")).unwrap();
    let kept = whole(dir.path(), "new").keep(dir.path(), &path).unwrap();
    assert_eq!(kept, dir.path().join("a (2).txt"));
    assert_eq!(fs::read(kept).unwrap(), b"new");
    assert_eq!(fs::read(dir.path().join("a.txt")).unwrap(), b"mine");
    assert!(!dir.path().join(PRIVATE_FOLDER).exists());
}

/// The way for disks without hard links, which is not taken on this one.
#[test]
fn without_hard_links_nothing_is_replaced_either() {
    let dir = TempDir::new().unwrap();
    let (new, target) = (dir.path().join("new"), dir.path().join("a.txt"));
    fs::write(&new, "new").unwrap();
    fs::write(&target, "mine").unwrap();
    let taken = place::claim_name(&new, &target).unwrap_err();
    assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&target).unwrap(), b"mine");
    fs::remove_file(&target).unwrap();
    place::claim_name(&new, &target).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert!(!new.exists());
    // It gives the name back when the move fails.
    fs::remove_file(&target).unwrap();
    assert!(place::claim_name(&new, &target).is_err());
    assert!(!target.exists());
}

#[test]
fn a_file_in_the_way_of_a_folder_is_passed_over() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("photos"), "a file").unwrap();
    for name in ["photos/a", "photos/b"] {
        let path = SafePath::parse(name).unwrap();
        whole(dir.path(), name).keep(dir.path(), &path).unwrap();
    }
    assert_eq!(
        fs::read(dir.path().join("photos (1)/a")).unwrap(),
        b"photos/a"
    );
    assert_eq!(
        fs::read(dir.path().join("photos (1)/b")).unwrap(),
        b"photos/b"
    );
}

/// Many at once under one name, in a folder that none has made yet.
#[test]
fn a_crowd_for_one_name_all_find_a_place() {
    const CROWD: usize = 16;
    for _ in 0..20 {
        let dir = TempDir::new().unwrap();
        let start = Arc::new(Barrier::new(CROWD));
        let threads: Vec<_> = (0..CROWD)
            .map(|n| {
                let (root, start) = (dir.path().to_owned(), start.clone());
                std::thread::spawn(move || {
                    let path = SafePath::parse("deep/er/same.txt").unwrap();
                    start.wait();
                    let kept = whole(&root, &format!("number {n}")).keep(&root, &path);
                    (n, kept.unwrap())
                })
            })
            .collect();
        for thread in threads {
            let (n, kept) = thread.join().unwrap();
            assert_eq!(fs::read_to_string(kept).unwrap(), format!("number {n}"));
        }
        let folder = dir.path().join("deep/er");
        assert_eq!(fs::read_dir(folder).unwrap().count(), CROWD);
        assert!(!dir.path().join(PRIVATE_FOLDER).exists());
    }
}

#[cfg(unix)]
#[test]
fn links_in_the_download_folder_are_not_followed() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    let root = dir.path().join("downloads");
    fs::create_dir(&root).unwrap();
    symlink(outside.path(), root.join("photos")).unwrap();
    symlink(outside.path().join("new"), root.join("dangling")).unwrap();
    for (name, place) in [("photos/a", "photos (1)/a"), ("dangling", "dangling (1)")] {
        let path = SafePath::parse(name).unwrap();
        let kept = whole(&root, name).keep(&root, &path).unwrap();
        assert_eq!(kept, root.join(place));
    }

    let partial = whole(&root, "x");
    let private = root.join(PRIVATE_FOLDER);
    let mode = fs::metadata(&private).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    let own = partial.base.with_extension(PART);
    partial.discard();
    // A link where the partial file belongs is replaced, not written through.
    fs::create_dir(&private).unwrap();
    let victim = outside.path().join("victim");
    fs::write(&victim, "v").unwrap();
    symlink(&victim, &own).unwrap();
    whole(&root, "x").discard();
    assert_eq!(fs::read(&victim).unwrap(), b"v");
    // And a link for the whole private folder is refused.
    fs::remove_dir_all(&private).unwrap_or_default();
    symlink(outside.path(), &private).unwrap();
    assert!(Partial::open(&root, &offer(1, "x")).is_err());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
}

/// Several files that each fit don't fill the disk together.
#[test]
fn some_room_is_always_left() {
    let dir = TempDir::new().unwrap();
    let (mut partial, _) = Partial::open(dir.path(), &offer(1 << 40, "a")).unwrap();
    partial.append(b"it fits").unwrap();
    // As if the others had taken all but a little.
    partial.spare = room(dir.path());
    let refused = partial.append(&[0; 64 * 1024]).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::StorageFull);
    partial.append(b"").unwrap();
}

/// The last file that ends removes the folder which the next one is about to
/// open, and on Windows a folder in use goes only a moment later.
#[test]
fn files_that_come_and_go_at_once_always_find_their_folder() {
    let root = tempfile::tempdir().unwrap();
    std::thread::scope(|scope| {
        for file in 0..8_u8 {
            let root = root.path();
            scope.spawn(move || {
                for turn in 0..100_u8 {
                    let offer = FileOffer {
                        transfer: [file; 16],
                        path: "a".into(),
                        size: 1,
                        hash: [turn; 32],
                    };
                    let (partial, _) = Partial::open(root, &offer).unwrap();
                    partial.discard();
                }
            });
        }
    });
}
