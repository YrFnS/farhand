use super::*;

const SHAPE: ScreenShape = ScreenShape {
    width: 1080,
    height: 2400,
    scale: 225,
    fps: 60,
};

/// Hyprland's own manual and its source say so for the new language, and the
/// source of 0.52 for the old one.
#[test]
fn orders_are_in_the_words_of_each_version() {
    let both = |order: Order| (in_lua(&order), in_words(&order));
    let (lua, words) = both(Order::Shape("farhand", SHAPE));
    assert_eq!(
        lua,
        r#"/eval hl.monitor({ output = "farhand", mode = "1080x2400@60", position = "auto", scale = 2.25 })"#
    );
    assert_eq!(words, "/keyword monitor farhand,1080x2400@60,auto,2.25");
    let whole = ScreenShape {
        scale: 200,
        ..SHAPE
    };
    assert!(both(Order::Shape("farhand", whole)).1.ends_with(",auto,2"));

    let (lua, words) = both(Order::Create("farhand"));
    assert_eq!(lua, "/output create headless farhand");
    assert_eq!(lua, words);
    let (lua, words) = both(Order::Remove("farhand"));
    assert_eq!(lua, "/output remove farhand");
    assert_eq!(lua, words);

    let (lua, words) = both(Order::GoToScreen("eDP-1"));
    assert_eq!(lua, r#"/dispatch hl.dsp.focus({ monitor = "eDP-1" })"#);
    assert_eq!(words, "/dispatch focusmonitor eDP-1");
    let (lua, words) = both(Order::GoToWorkspace("3"));
    assert_eq!(lua, r#"/dispatch hl.dsp.focus({ workspace = "3" })"#);
    assert_eq!(words, "/dispatch workspace 3");
    let (lua, words) = both(Order::MoveWorkspace {
        workspace: "name:mail",
        screen: "DP-2",
    });
    assert_eq!(
        lua,
        r#"/dispatch hl.dsp.workspace.move({ workspace = "name:mail", monitor = "DP-2" })"#
    );
    assert_eq!(words, "/dispatch moveworkspacetomonitor name:mail DP-2");
    let (lua, words) = both(Order::MoveWindow {
        window: "0x55aa",
        workspace: "3",
    });
    assert_eq!(
        lua,
        r#"/dispatch hl.dsp.window.move({ window = "address:0x55aa", workspace = "3", follow = false })"#
    );
    assert_eq!(words, "/dispatch movetoworkspacesilent 3,address:0x55aa");
}

#[test]
fn a_name_stays_a_name() {
    assert_eq!(quoted("بريد"), "\"بريد\"");
    assert_eq!(quoted("a\" }) x(\\\n"), r#""a\" }) x(\\ ""#);
}
