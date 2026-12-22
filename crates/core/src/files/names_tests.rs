use super::*;

#[test]
fn ordinary_paths_pass() {
    let long = "ب".repeat(127);
    for path in [
        "photo.jpg",
        "photos/2026/بغداد ليلاً.jpg",
        "a/b/c/d",
        ".profile",
        "..name",
        "name..txt",
        "console.txt",
        "common",
        "COM",
        "COM10",
        "nullable/lpt.txt",
        "日本/🎉.png",
        "تقرير\u{200F} (1).pdf",
        " leading space",
        long.as_str(),
    ] {
        let safe = SafePath::parse(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut parts = safe.folders.clone();
        parts.push(safe.name);
        assert_eq!(parts.join("/"), path);
    }
}

#[test]
fn paths_that_leave_the_folder_or_break_a_system_are_refused() {
    let long = "a".repeat(256);
    let long_arabic = "ب".repeat(128);
    let deep = vec!["d"; MAX_PARTS + 1].join("/");
    let long_path = vec!["abcdefghi"; 250].join("/");
    for path in [
        "",
        "/",
        "/etc/passwd",
        "a//b",
        "a/",
        ".",
        "..",
        "./a",
        "../a",
        "a/../../b",
        "a/..",
        "C:",
        "C:/Windows/a",
        "C:a",
        "c:\\a",
        "\\\\server\\share\\a",
        "//server/share/a",
        "\\\\?\\C:\\a",
        "//./pipe/a",
        "a\\b",
        "..\\a",
        "a\0b",
        "a\nb",
        "a\u{7f}",
        "a\u{85}b",
        "a.txt:hidden",
        "photo\u{202E}gpj.exe",
        "photo\u{2067}gpj.exe",
        "a::$DATA",
        "what?.txt",
        "a*b",
        "a|b",
        "a<b",
        "a>b",
        "a\"b",
        "a.",
        "a ",
        "a. .",
        "a /b",
        "... ",
        "CON",
        "con",
        "nul.txt",
        "NUL.tar.gz",
        "Nul .txt",
        "a/aux/b",
        "PRN.",
        "COM1",
        "com0.log",
        "LPT9.txt",
        "com¹",
        "LPT³.x",
        "CONIN$",
        "conout$.txt",
        "clock$",
        ".farhand-partial",
        ".farhand-partial/x.part",
        ".FARHAND-Partial/x.part",
        ".farhand\u{200b}-partial/x.part",
        long.as_str(),
        long_arabic.as_str(),
        deep.as_str(),
        long_path.as_str(),
    ] {
        assert!(SafePath::parse(path).is_err(), "{path:?} passed");
    }
}

#[test]
fn a_cleaned_name_always_passes_and_a_good_one_stays() {
    let long = format!("{}.jpg", "ب".repeat(200));
    let long_dots = format!("{}{}", "a".repeat(250), ". . . . . . . . .x".repeat(3));
    for name in [
        "",
        ".",
        "..",
        "...",
        " ",
        "con",
        "Aux.c",
        "COM1",
        "10:30?.png",
        "a\\b",
        "a\nb",
        "x. ",
        ".farhand-partial",
        "a\u{FFFD}b",
        "photo\u{202E}gpj.exe",
        &long,
        &long_dots,
    ] {
        let cleaned = clean(OsStr::new(name));
        assert!(SafePath::parse(&cleaned).is_ok(), "{name:?} -> {cleaned:?}");
    }
    for name in ["صورة 1.jpg", ".profile", "a.tar.gz"] {
        assert_eq!(clean(OsStr::new(name)), name);
    }
    assert_eq!(clean(OsStr::new("10:30?.png")), "10_30_.png");
    assert_eq!(clean(OsStr::new("aux.c")), "_aux.c");
    assert!(clean(OsStr::new(&long)).ends_with("ب.jpg"));
}

#[test]
fn a_number_goes_before_the_ending_and_fits() {
    assert_eq!(numbered("a.txt", 0), "a.txt");
    assert_eq!(numbered("a.txt", 1), "a (1).txt");
    assert_eq!(numbered("a.tar.gz", 2), "a.tar (2).gz");
    assert_eq!(numbered(".profile", 1), ".profile (1)");
    assert_eq!(numbered("صورة", 3), "صورة (3)");
    let long = format!("{}.jpg", "ب".repeat(125));
    let next = numbered(&long, 9999);
    assert!(next.len() <= MAX_NAME && next.ends_with("ب (9999).jpg"));
    assert!(SafePath::parse(&next).is_ok());
}
