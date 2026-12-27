use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;

/// The files of a folder and of those in it.
fn files(folder: &Path, end: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_string_lossy().into_owned();
        if path.is_dir() {
            found.extend(files(&path, end));
        } else if name.ends_with(end) && !name.ends_with("_tests.rs") {
            found.push(path);
        }
    }
    found
}

/// The next text in quotes, as it is written, and what comes after it.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start().strip_prefix('"')?;
    let mut escaped = false;
    let end = text.find(|letter| {
        let ends = letter == '"' && !escaped;
        escaped = letter == '\\' && !escaped;
        ends
    })?;
    Some((&text[..end], &text[end + 1..]))
}

/// Everything that is marked to be said in another language, with the words
/// for more than one behind it.
fn marked() -> BTreeSet<(String, String)> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = BTreeSet::new();
    let mut look = |folder: &str, end: &str, mark: &str| {
        for file in files(&here.join(folder), end) {
            let text = fs::read_to_string(file).unwrap();
            for (start, _) in text.match_indices(mark) {
                // Not `include_str!`.
                let whole = !text[..start].ends_with('s');
                let place = &text[start + mark.len()..];
                let Some((one, rest)) = quoted(place).filter(|_| whole) else {
                    continue;
                };
                let more = rest.trim_start().strip_prefix('|').and_then(quoted);
                let more = more.map_or("", |(more, _)| more);
                found.insert((plain(one), plain(more)));
            }
        }
    };
    look("ui", ".slint", "@tr(");
    look("src", ".rs", "tr!(");
    found
}

/// The `{…}` in it, and not `{n}`, which "one minute" can do without.
fn places(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name)
        .filter(|name| *name != "n")
        .collect()
}

#[test]
fn everything_has_its_arabic_and_nothing_is_left_over() {
    let texts = read(ARABIC);
    let marked = marked();
    assert!(marked.len() > 250, "{}", marked.len());
    for (one, more) in &marked {
        let said = texts.get(one).unwrap_or_else(|| panic!("no Arabic: {one}"));
        assert_eq!(said.len(), if more.is_empty() { 1 } else { 6 }, "{one}");
        for text in said {
            assert!(!text.is_empty(), "{one}");
            // "Nothing failed" needs no reason.
            let none = said.len() == 6 && text == &said[0];
            assert!(none || places(text) == places(one), "{one}: {text}");
        }
    }
    let known: BTreeSet<_> = marked.iter().map(|(one, _)| one.as_str()).collect();
    for text in texts.keys().filter(|text| !text.is_empty()) {
        // Only this file's own explanation of `tr!` isn't a text.
        assert!(known.contains(text.as_str()), "nobody says: {text}");
    }
}

/// Text that nobody can translate is easily forgotten.
#[test]
fn no_window_has_words_that_are_not_marked() {
    let words = |text: &str| {
        let mut parts = text.split(' ').filter(|part| !part.is_empty());
        let capital = text.starts_with(|letter: char| letter.is_ascii_uppercase());
        let names = ["HEVC", "H.264", "MB", "Mbit/s", "Ctrl+Alt+Del", "English"];
        let several = parts.nth(1).is_some() && text != "farhand ";
        (several || capital) && !names.contains(&text)
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    for file in files(&here.join("ui"), ".slint") {
        for line in fs::read_to_string(&file).unwrap().lines() {
            let mut rest = line.trim_start();
            if rest.starts_with("//") || rest.starts_with("import") {
                continue;
            }
            while let Some(start) = rest.find('"') {
                let (before, from) = rest.split_at(start);
                let (text, after) = quoted(from).unwrap();
                let marked = before.ends_with("@tr(") || before.ends_with("| ");
                assert!(marked || !words(text), "{}: {text}", file.display());
                rest = after;
            }
        }
    }
}

#[test]
fn arabic_counts_in_six_ways() {
    let said = |n| in_arabic("{n} minute ago", form(n)).unwrap();
    assert_eq!(said(1), "قبل دقيقة");
    assert_eq!(said(2), "قبل دقيقتين");
    assert_eq!(said(3), "قبل {n} دقائق");
    assert_eq!((said(10), said(103)), (said(3), said(3)));
    assert_eq!((said(11), said(99)), ("قبل {n} دقيقة", "قبل {n} دقيقة"));
    assert_eq!((form(11), form(100), form(102)), (4, 5, 5));
}

#[test]
fn a_name_with_braces_stays_as_it_is() {
    let values: Values<'_> = &[("name", &"{why}"), ("why", &"no")];
    assert_eq!(fill("{name}: {why}, {odd} {", values), "{why}: no, {odd} {");
}

#[test]
fn the_systems_language_is_known_by_its_name() {
    for name in ["ar", "ar_IQ.UTF-8", "ar-EG", "ar_SA"] {
        assert!(is_arabic(name), "{name}");
    }
    for name in ["", "C", "en_US.UTF-8", "arn_CL", "arc"] {
        assert!(!is_arabic(name), "{name}");
    }
}
