use super::*;

/// Whether this program has the library in its memory.
fn is_loaded() -> bool {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    maps.contains("libavfilter")
}

/// Alone in its program, so that no other test has loaded it before.
#[test]
fn the_library_comes_only_when_it_is_asked_for() {
    const INSIDE: &str = "FARHAND_TEST_FILTERS";
    if std::env::var_os(INSIDE).is_none() {
        let name = "filters::tests::the_library_comes_only_when_it_is_asked_for";
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact"])
            .env(INSIDE, "1")
            .status();
        assert!(status.unwrap().success());
        return;
    }
    assert!(!is_loaded(), "it came with the program");
    let filters = filters().unwrap();
    assert!(is_loaded());
    // SAFETY: the names are strings.
    let known = |name: &std::ffi::CStr| unsafe { (filters.avfilter_get_by_name)(name.as_ptr()) };
    for name in [c"buffer", c"hwmap", c"scale_vaapi", c"buffersink"] {
        assert!(!known(name).is_null(), "{name:?}");
    }
    assert!(known(c"no such thing").is_null());
}
