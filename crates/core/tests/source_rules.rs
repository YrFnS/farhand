//! Enforces the code rules in `AGENTS.md` that the compiler cannot.

use std::fs;
use std::path::{Path, PathBuf};

const LINE_LIMIT: usize = 400;

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the core crate sits two folders below the workspace root")
        .to_path_buf()
}

fn source_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("a readable source folder") {
        let path = entry.expect("a readable folder entry").path();
        if path.is_dir() {
            let built = path.ends_with("target") || path.ends_with("build");
            if !built {
                source_files(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs" || e == "kt") {
            found.push(path);
        }
    }
}

/// Every Rust and Kotlin file, with its text.
fn sources() -> Vec<(PathBuf, String)> {
    let mut paths = Vec::new();
    for folder in ["crates", "android"] {
        source_files(&workspace().join(folder), &mut paths);
    }
    assert!(!paths.is_empty(), "no source files found");
    paths
        .into_iter()
        .map(|path| {
            let text = fs::read_to_string(&path).expect("a readable source file");
            (path, text)
        })
        .collect()
}

fn holds_tests(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || path.components().any(|part| part.as_os_str() == "tests")
}

#[test]
fn every_source_file_fits_the_line_cap() {
    let long: Vec<String> = sources()
        .iter()
        .filter(|(_, text)| text.lines().count() > LINE_LIMIT)
        .map(|(path, text)| format!("{}: {} lines", path.display(), text.lines().count()))
        .collect();
    assert!(long.is_empty(), "over {LINE_LIMIT} lines: {long:#?}");
}

#[test]
fn tests_live_in_files_of_their_own() {
    let inline: Vec<String> = sources()
        .iter()
        .filter(|(path, _)| !holds_tests(path))
        .filter(|(_, text)| {
            text.lines()
                .map(str::trim_start)
                .any(|line| line.starts_with("#[test]") || line.starts_with("#[tokio::test"))
        })
        .map(|(path, _)| path.display().to_string())
        .collect();
    assert!(
        inline.is_empty(),
        "move these tests to a sibling `<name>_tests.rs`: {inline:#?}"
    );
}
