use std::fs::create_dir_all;

use super::*;

#[test]
fn the_card_is_found_by_any_of_its_numbers() {
    let folder = std::env::temp_dir().join(format!("fh-cards-{}", std::process::id()));
    let card = folder.join("226:1/device/drm");
    for name in ["card1", "renderD129"] {
        create_dir_all(card.join(name)).unwrap();
    }
    let found = render_node(&folder, rustix::fs::makedev(226, 1));
    assert_eq!(found.unwrap(), Path::new("/dev/dri/renderD129"));
    assert!(render_node(&folder, rustix::fs::makedev(226, 2)).is_none());
    std::fs::remove_dir_all(folder).unwrap();
}
