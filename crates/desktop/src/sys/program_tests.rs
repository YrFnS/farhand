use super::*;

#[test]
fn an_appimage_is_named_and_not_the_folder_it_opens() {
    let exe = |path: &str| PathBuf::from(path);
    let var = |text: &str| Some(OsString::from(text));
    let inside = "/tmp/.mount_farhan1/usr/bin/farhand";
    let image = "/home/me/farhand";
    let folder = "/tmp/.mount_farhan1";
    assert_eq!(lasting(exe(inside), var(image), var(folder)), exe(image));
    assert_eq!(lasting(exe(inside), None, None), exe(inside));
    // Started from a terminal that is an AppImage itself.
    let own = "/usr/bin/farhand";
    assert_eq!(lasting(exe(own), var(image), var(folder)), exe(own));
}
