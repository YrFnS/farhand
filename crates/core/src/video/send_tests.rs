use farhand_proto::{Codec, ScreenId};

use super::*;

#[test]
fn each_codec_is_tried_once() {
    let request = VideoRequest {
        screen: ScreenId(0),
        codecs: [Codec::H264, Codec::Hevc].repeat(30_000),
        fit: Some((0, 0)),
        max_fps: 0,
        max_kbps: 0,
    };
    let settings = Settings::default();
    let asked = within(&request, &settings);
    assert_eq!(asked.codecs, [Codec::H264, Codec::Hevc]);
    assert_eq!(asked.fit, Some((16, 16)));
    assert_eq!((asked.max_fps, asked.max_kbps), (1, settings.min_kbps));
}
