use super::*;
use crate::folders::MOST_ENTRIES;
use crate::wire::frame;

#[test]
fn a_long_list_is_cut_into_messages_that_fit() {
    let entry = |number: usize| FolderEntry {
        name: "ن".repeat(127),
        path: format!("/{number}{}", "/a".repeat(2000)),
        folder: false,
        size: u64::MAX,
    };
    let entries: Vec<FolderEntry> = (0..MOST_ENTRIES / 10).map(entry).collect();
    let parts: Vec<_> = parts(entries.clone()).collect();
    assert!(parts.len() > 1);
    for part in &parts {
        frame(&FolderAnswer::Entries(part.clone())).unwrap();
    }
    assert_eq!(parts.concat(), entries);
    assert_eq!(super::parts(Vec::new()).count(), 0);
}
