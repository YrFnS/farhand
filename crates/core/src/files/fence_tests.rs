use tempfile::TempDir;

use super::*;

fn fence() -> (TempDir, PathBuf, Fence) {
    let dir = TempDir::new().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    fs::create_dir_all(root.join("home/farhand")).unwrap();
    fs::write(root.join("home/farhand/key"), "secret").unwrap();
    fs::write(root.join("home/a.txt"), "text").unwrap();
    fs::write(root.join("b.txt"), "text").unwrap();
    let fence = Fence::new(vec![root.join("home")], &root.join("home/farhand")).unwrap();
    (dir, root, fence)
}

#[test]
fn it_lets_through_what_is_open_and_not_farhand_s() {
    let (_dir, root, fence) = fence();
    let lets = |path: &str| fence.lets(&root.join(path)).unwrap();
    assert!(lets("home") && lets("home/a.txt"));
    assert!(!lets("home/farhand") && !lets("home/farhand/key") && !lets("b.txt"));
    assert!(fence.open(&root.join("home/a.txt")).is_ok());
    assert!(fence.open(&root.join("b.txt")).is_err());
}

/// As a second mount of the folder has another path, this asks without one.
#[test]
fn farhand_s_own_is_known_by_what_it_is() {
    let (_dir, root, fence) = fence();
    let own = fence.own().unwrap();
    assert!(own.has(&root.join("home/farhand")) && own.has(&root.join("home/farhand/key")));
    assert!(!own.has(&root.join("home")) && !own.has(&root.join("home/a.txt")));
}

#[test]
fn a_second_name_for_the_key_opens_nothing() {
    let (_dir, root, fence) = fence();
    let name = root.join("home/other");
    fs::hard_link(root.join("home/farhand/key"), &name).unwrap();
    assert!(!fence.lets(&name).unwrap());
    let error = fence.open(&name).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}

/// `unshare --user --map-root-user --mount cargo test -- --ignored mounted`
#[cfg(target_os = "linux")]
#[test]
#[ignore = "mounts, which takes a namespace of its own"]
fn mounted_a_second_time_it_stays_closed() {
    let (_dir, root, fence) = fence();
    let second = root.join("home/second");
    fs::create_dir(&second).unwrap();
    let mount = std::process::Command::new("mount")
        .arg("--bind")
        .args([&root.join("home/farhand"), &second])
        .status();
    assert!(mount.unwrap().success());
    assert!(second.join("key").exists());
    assert!(!fence.lets(&second).unwrap() && !fence.lets(&second.join("key")).unwrap());
    let found = super::super::collect::collect_outside(&[root.join("home")], &fence).unwrap();
    assert_eq!(found.len(), 1);
}
