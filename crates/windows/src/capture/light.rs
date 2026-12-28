//! How bright an HDR screen shows what isn't HDR. Windows hands such a screen
//! out as amounts of light, where 1 is 80 candela per square metre, but shows
//! plain white far brighter: as bright as "SDR content brightness" in its
//! settings says. What is that bright has to become white for the viewer.

use std::time::{Duration, Instant};

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_SDR_WHITE_LEVEL,
    DisplayConfigGetDeviceInfo,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{IDXGIOutput, IDXGIOutput6};
use windows::core::Interface;

use crate::monitor_names::{Monitor, header, monitor};

/// For a Windows that won't say: 200 candela, which most screens are near.
const USUAL: f32 = 2.5;
/// The person at that PC may move the slider while someone looks.
const ASK_AGAIN: Duration = Duration::from_millis(250);

pub struct Light {
    monitor: Option<Monitor>,
    white: f32,
    asked: Option<Instant>,
}

impl Light {
    /// `name` is like `\\.\DISPLAY1`.
    pub fn of(name: &str) -> Self {
        Self {
            monitor: monitor(name),
            white: USUAL,
            asked: None,
        }
    }

    /// The light of plain white, now.
    pub fn white(&mut self) -> f32 {
        if self.asked.is_none_or(|asked| asked.elapsed() > ASK_AGAIN) {
            self.asked = Some(Instant::now());
            // Without an answer the last one stays.
            if let Some(white) = self.monitor.as_ref().and_then(ask) {
                self.white = white;
            }
        }
        self.white
    }
}

/// Whether HDR is on. The output must be from a new factory: an older one
/// keeps saying what was true when it was made.
pub fn is_hdr(output: &IDXGIOutput) -> bool {
    let about = output.cast::<IDXGIOutput6>().and_then(|output| {
        // SAFETY: takes nothing and gives a record by value.
        unsafe { output.GetDesc1() }
    });
    about.is_ok_and(|about| about.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
}

fn ask(monitor: &Monitor) -> Option<f32> {
    let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: header::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            monitor.adapter,
            monitor.id,
        ),
        ..DISPLAYCONFIG_SDR_WHITE_LEVEL::default()
    };
    // SAFETY: the pointer is to a whole request, which starts with a header
    // that says its kind and its size, and the call fills the rest of it.
    let answer = unsafe { DisplayConfigGetDeviceInfo((&raw mut level).cast()) };
    (answer == 0).then(|| light(level.SDRWhiteLevel)).flatten()
}

/// Windows counts it in thousandths of 80 candela.
fn light(level: u32) -> Option<f32> {
    (level > 0).then_some(level as f32 / 1000.0)
}

#[cfg(test)]
#[path = "light_tests.rs"]
mod tests;
