//! What a host says about itself, before the app gets it. Both devices are
//! paired, and one of them may still be broken or in the wrong hands: its
//! words are shown to people, and its numbers set up decoders.

use farhand_proto::{AudioParams, Screen, VideoParams};

use crate::util::{clean_line, clean_name};

/// More than any desk has room for.
const MOST_SCREENS: usize = 32;
/// In letters. Enough for what went wrong and what to do.
const MOST_WORDS: usize = 300;
/// No codec here goes further.
const LONGEST_SIDE: u32 = 16_384;

/// Words of another device, as one line of plain text.
pub(crate) fn words(text: &str) -> String {
    clean_line(text, MOST_WORDS)
}

pub(crate) fn screens(mut screens: Vec<Screen>) -> Vec<Screen> {
    screens.truncate(MOST_SCREENS);
    for screen in &mut screens {
        screen.name = clean_name(&screen.name);
        screen.width = screen.width.clamp(1, LONGEST_SIDE);
        screen.height = screen.height.clamp(1, LONGEST_SIDE);
    }
    screens
}

pub(crate) fn is_video(params: &VideoParams) -> bool {
    let side = 1..=LONGEST_SIDE;
    side.contains(&params.width) && side.contains(&params.height) && params.fps > 0
}

/// The rates and lengths that Opus has, in mono or stereo.
pub(crate) fn is_audio(params: &AudioParams) -> bool {
    matches!(params.sample_rate, 8000 | 12_000 | 16_000 | 24_000 | 48_000)
        && matches!(params.channels, 1 | 2)
        && (2500..=120_000).contains(&params.packet_us)
}

#[cfg(test)]
#[path = "heard_tests.rs"]
mod tests;
