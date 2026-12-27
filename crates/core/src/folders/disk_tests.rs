use tempfile::TempDir;

use super::*;

/// A place with some files in it, farhand's own folder among them, and
/// something next to it.
fn disk() -> (TempDir, PathBuf, Disk) {
    let dir = TempDir::new().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    for (path, bytes) in [
        ("home/b.txt", 3),
        ("home/A.txt", 5),
        ("home/صور/x.jpg", 7),
        ("home/farhand/key", 9),
        ("outside/c.txt", 1),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0; bytes]).unwrap();
    }
    let place = |name: &str, path| Place {
        name: String::from(name),
        path: root.join(path),
    };
    let places = vec![place("Home", "home"), place("No disk in it", "nothing")];
    let disk = Disk::new(places, &root.join("home/farhand")).unwrap();
    (dir, root, disk)
}

fn names(listing: &Listing) -> Vec<&str> {
    listing.entries.iter().map(|it| it.name.as_str()).collect()
}

#[test]
fn a_walk_from_the_start_and_back() {
    let (_dir, _root, disk) = disk();
    let start = disk.list("").unwrap();
    assert_eq!(
        (start.parent.as_deref(), names(&start)),
        (None, vec!["Home"])
    );
    let home = disk.list(&start.entries[0].path).unwrap();
    assert_eq!(names(&home), ["صور", "A.txt", "b.txt"]);
    assert_eq!(home.parent.as_deref(), Some(""));
    assert_eq!((home.entries[1].folder, home.entries[1].size), (false, 5));
    let photos = disk.list(&home.entries[0].path).unwrap();
    assert_eq!(names(&photos), ["x.jpg"]);
    assert_eq!(photos.parent.as_deref(), Some(home.path.as_str()));
}

#[test]
fn nothing_leads_outside_or_to_farhand_s_own_files() {
    let (_dir, root, disk) = disk();
    let ways = [
        "home/farhand",
        "home/farhand/key",
        "home/صور/../farhand",
        "outside",
        "home/../outside/c.txt",
        "",
    ];
    for way in ways {
        let path = root.join(way).to_str().unwrap().to_owned();
        let listed = disk.list(&path);
        assert!(matches!(listed, Err(Error::Refused(_))), "{path}");
        let found = disk.find(std::slice::from_ref(&path));
        assert!(matches!(found, Err(Error::Refused(_))), "{path}");
    }
    assert!(disk.list("home").is_err(), "not a whole path");
    assert!(disk.find(&[String::new()]).is_err());

    let home = root.join("home").to_str().unwrap().to_owned();
    let all = disk.find(&[home]).unwrap();
    let all: Vec<&str> = all.list().map(|(name, _)| name).collect();
    assert_eq!(all, ["home/A.txt", "home/b.txt", "home/صور/x.jpg"]);
}

#[cfg(unix)]
#[test]
fn links_lead_no_further_than_paths() {
    let (_dir, root, disk) = disk();
    let link = |to: &str, name: &str| {
        let link = root.join("home").join(name);
        std::os::unix::fs::symlink(root.join(to), &link).unwrap();
        link.to_str().unwrap().to_owned()
    };
    for link in [link("outside", "out"), link("home/farhand", "own")] {
        assert!(matches!(disk.list(&link), Err(Error::Refused(_))));
    }
    let key = link("home/farhand/key", "key");
    assert!(matches!(disk.find(&[key]), Err(Error::Refused(_))));
    link("home/gone", "gone");
    let home = disk.list(root.join("home").to_str().unwrap()).unwrap();
    let shown = names(&home);
    assert!(!shown.contains(&"gone") && !shown.contains(&"key") && !shown.contains(&"own"));
    let all = disk.find(&[home.path]).unwrap();
    assert!(all.list().all(|(name, _)| !name.contains("key")));
}

#[cfg(target_os = "linux")]
#[test]
fn the_memory_of_programs_is_no_file() {
    let (_dir, root, _) = disk();
    let everything = vec![Place {
        name: String::from("Everything"),
        path: PathBuf::from("/"),
    }];
    let disk = Disk::new(everything, &root).unwrap();
    for path in ["/proc", "/proc/self/mem", "/proc/self/environ"] {
        assert!(disk.list(path).is_err());
        assert!(disk.find(&[String::from(path)]).is_err());
    }
    let start = disk.list("/").unwrap();
    assert!(!names(&start).contains(&"proc"));
}

#[test]
fn windows_paths_are_shown_as_people_know_them() {
    let known = |path| shown(Path::new(path)).unwrap();
    assert_eq!(known(r"\\?\C:\a b"), r"C:\a b");
    assert_eq!(known(r"\\?\UNC\nas\x"), r"\\?\UNC\nas\x");
    assert_eq!(known("/home"), "/home");
}

#[test]
fn what_is_outside_is_neither_there_nor_missing() {
    let (_dir, root, disk) = disk();
    for name in [
        "outside/c.txt",
        "outside/nothing",
        "home/../outside/nothing",
    ] {
        let path = root.join(name).to_str().unwrap().to_owned();
        assert!(matches!(disk.list(&path), Err(Error::Refused(_))), "{path}");
    }
}

// Windows takes no path that long.
#[cfg(unix)]
#[test]
fn a_folder_of_long_names_is_cut() {
    let (_dir, root, disk) = disk();
    let mut deep = root.join("home");
    for _ in 0..12 {
        deep.push("d".repeat(240));
    }
    fs::create_dir_all(&deep).unwrap();
    for number in 0..2000 {
        fs::write(deep.join(format!("{number}")), "").unwrap();
    }
    let listed = disk.list(deep.to_str().unwrap()).unwrap();
    assert!(listed.cut && (1000..2000).contains(&listed.entries.len()));
}
