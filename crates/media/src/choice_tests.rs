use std::sync::Arc;

use farhand_platform::{DmaBuf, Pixels};
use farhand_proto::Codec;

use crate::choice::{choices, every_choice};
use crate::codec::unknown_options;
use crate::testing::flat;

const BOTH: [Codec; 2] = [Codec::Hevc, Codec::H264];

/// A wrong name would only make an encoder slower to answer, on hardware
/// that no test has. This build of FFmpeg knows the names without it.
#[test]
fn ffmpeg_knows_every_option() {
    let mut checked = 0;
    for choice in every_choice() {
        let Some(mut unknown) = unknown_options(&choice) else {
            continue;
        };
        // hevc_qsv has no look-ahead to switch off.
        if choice.name == "hevc_qsv" {
            unknown.retain(|name| *name != "look_ahead");
        }
        assert!(unknown.is_empty(), "{}: {unknown:?}", choice.name);
        checked += 1;
    }
    assert!(checked >= 2);
}

#[test]
fn a_graphics_card_comes_before_the_processor() {
    let pixels = flat(8, 8, [0; 3]).frame().pixels;
    let all = choices(&BOTH, &pixels, None);
    let names: Vec<_> = all.iter().map(|c| c.name).collect();
    let software = names.iter().position(|n| n.starts_with("lib")).unwrap();
    assert_eq!(names[software..], ["libx264", "libx265"]);
    assert!(names[0].starts_with("hevc_"));
    assert!(all[..software].iter().all(|c| BOTH.contains(&c.codec)));
    let only = choices(&BOTH, &pixels, Some("libx265"));
    assert_eq!(only.len(), 1);
}

#[test]
fn a_picture_on_the_card_is_never_read_by_the_processor() {
    let pixels = Pixels::DmaBuf(DmaBuf {
        fourcc: 0,
        modifier: 0,
        planes: Vec::new(),
        owner: Arc::new(()),
    });
    let all = choices(&BOTH, &pixels, None);
    assert!(!all.is_empty() && all.iter().all(|c| c.name.ends_with("_vaapi")));
}
