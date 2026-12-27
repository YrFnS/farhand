use std::fs;

use tempfile::TempDir;

use super::*;
use crate::files::names::SafePath;

fn names(found: &[Outgoing]) -> Vec<&str> {
    found.iter().map(|f| f.relative.as_str()).collect()
}

fn write(root: &Path, path: &str) -> PathBuf {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, path.as_os_str().as_encoded_bytes()).unwrap();
    path
}

#[test]
fn files_and_folders_with_all_in_them() {
    let dir = TempDir::new().unwrap();
    let single = write(dir.path(), "elsewhere/ملف.txt");
    write(dir.path(), "photos/b.jpg");
    write(dir.path(), "photos/2026/a.jpg");
    write(dir.path(), "photos/.farhand-partial/x.part");
    fs::create_dir(dir.path().join("photos/empty")).unwrap();

    let found = collect(&[single.clone(), dir.path().join("photos")]).unwrap();
    assert_eq!(
        names(&found),
        ["ملف.txt", "photos/b.jpg", "photos/2026/a.jpg"]
    );
    assert_eq!(found[0].path, single);
    assert_eq!(found[0].size, fs::metadata(&single).unwrap().len());
    assert!(fs::read(&found[2].path).is_ok());

    // A folder named by a path that ends in none.
    let found = collect(&[dir.path().join("photos/2026/..")]).unwrap();
    assert_eq!(names(&found), ["photos/b.jpg", "photos/2026/a.jpg"]);
}

#[test]
fn nothing_too_much_and_missing_are_errors() {
    let dir = TempDir::new().unwrap();
    assert!(collect(&[]).is_err());
    assert!(collect(&[dir.path().to_owned()]).is_err());
    assert!(matches!(
        collect(&[dir.path().join("gone")]),
        Err(Error::Storage { .. })
    ));
    for n in 0..4 {
        write(dir.path(), &format!("f/{n}"));
    }
    let folder = [dir.path().join("f")];
    assert_eq!(collect_up_to(&folder, 4, None).unwrap().len(), 4);
    assert!(collect_up_to(&folder, 3, None).is_err());
}

#[test]
fn folders_too_deep_for_the_receiver_are_an_error_here() {
    let dir = TempDir::new().unwrap();
    let fits = vec!["d"; MAX_PARTS - 1].join("/");
    write(dir.path(), &format!("{fits}/f"));
    let found = collect(&[dir.path().join("d")]).unwrap();
    assert!(SafePath::parse(&found[0].relative).is_ok());
    write(dir.path(), &format!("{fits}/d/f"));
    assert!(collect(&[dir.path().join("d")]).is_err());
}

#[cfg(unix)]
#[test]
fn links_out_loops_and_special_files_are_left_out() {
    use std::os::unix::fs::symlink;
    use std::os::unix::net::UnixListener;

    let dir = TempDir::new().unwrap();
    let secret = write(dir.path(), "secret/key");
    let real = write(dir.path(), "f/real");
    let f = dir.path().join("f");
    symlink(&secret, f.join("out")).unwrap();
    symlink(dir.path().join("secret"), f.join("out-folder")).unwrap();
    symlink(&f, f.join("loop")).unwrap();
    symlink("nowhere", f.join("broken")).unwrap();
    symlink("real", f.join("inside")).unwrap();
    let _socket = UnixListener::bind(f.join("socket")).unwrap();

    let found = collect(std::slice::from_ref(&f)).unwrap();
    assert_eq!(names(&found), ["f/inside", "f/real"]);
    // One the person picked is followed.
    let link = dir.path().join("picked");
    symlink(&real, &link).unwrap();
    assert_eq!(names(&collect(&[link]).unwrap()), ["picked"]);
}

#[cfg(unix)]
#[test]
fn names_that_other_systems_refuse_are_changed() {
    use std::os::unix::ffi::OsStrExt;

    let dir = TempDir::new().unwrap();
    write(dir.path(), "f/10:30?.png");
    write(dir.path(), "f/aux.c");
    fs::write(
        dir.path().join("f").join(OsStr::from_bytes(b"\xff\xfe.x")),
        "",
    )
    .unwrap();
    let found = collect(&[dir.path().join("f")]).unwrap();
    assert_eq!(names(&found), ["f/10_30_.png", "f/_aux.c", "f/__.x"]);
}

#[test]
fn a_closed_folder_stays_closed_however_it_is_reached() {
    let dir = TempDir::new().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    write(&root, "home/a.txt");
    let secret = write(&root, "home/farhand/key");
    let own = root.join("home/farhand");
    let fence = Fence::new(vec![root.clone()], &own).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&secret, root.join("home/link")).unwrap();
        std::os::unix::fs::symlink(&own, root.join("way")).unwrap();
        assert!(collect_outside(&[root.join("way")], &fence).is_err());
        assert!(collect_outside(&[root.join("home/link")], &fence).is_err());
    }
    let found = collect_outside(&[root.join("home")], &fence).unwrap();
    assert_eq!(names(&found), ["home/a.txt"]);
    assert!(collect_outside(&[secret], &fence).is_err());
    assert!(collect_outside(&[root.join("home/a.txt/../farhand")], &fence).is_err());
}
