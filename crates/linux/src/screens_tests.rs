use crate::testing::{Sway, need};

#[test]
fn screens_have_their_names_and_upright_sizes() {
    need!("sway", "swaymsg");
    let sway = Sway::start(
        "output HEADLESS-1 mode 1280x720\n\
         output HEADLESS-2 mode 800x600 transform 90 scale 2",
    );
    let desktop = sway.desktop();
    let one = desktop.screens().unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!((one[0].name.as_str(), one[0].primary), ("HEADLESS-1", true));
    assert_eq!((one[0].width, one[0].height), (1280, 720));

    sway.tell("create_output");
    let two = desktop.screens().unwrap();
    assert_eq!(two[0].id, one[0].id);
    let turned = two
        .iter()
        .find(|screen| screen.name == "HEADLESS-2")
        .unwrap();
    assert_eq!((turned.width, turned.height), (600, 800));
    assert_ne!(turned.id, one[0].id);
    assert_eq!(two.iter().filter(|screen| screen.primary).count(), 1);

    // A screen that left and came back is the same one.
    sway.tell("output HEADLESS-1 disable");
    assert_eq!(desktop.screens().unwrap().len(), 1);
    sway.tell("output HEADLESS-1 enable");
    let back = desktop.screens().unwrap();
    let back = back
        .iter()
        .find(|screen| screen.name == "HEADLESS-1")
        .unwrap();
    assert_eq!(back.id, one[0].id);
}
