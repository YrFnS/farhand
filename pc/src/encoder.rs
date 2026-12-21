//! Picks an H.264 encoder that works on this machine and runs ffmpeg with it.

use std::process::{Child, Command, Stdio};

use crate::{Options, Result, os};

/// An encoder with the options that make it answer at once.
struct Choice {
    name: &'static str,
    /// Options that go before the input.
    before: &'static [&'static str],
    /// Filter from the captured picture to what the encoder reads.
    filter: &'static str,
    options: &'static [&'static str],
}

const NVENC: &[&str] = &[
    "-preset",
    "p1",
    "-tune",
    "ull",
    "-zerolatency",
    "1",
    "-delay",
    "0",
    "-rc",
    "cbr",
];
const X264: &[&str] = &["-preset", "ultrafast", "-tune", "zerolatency"];

#[cfg(target_os = "linux")]
const CHOICES: &[Choice] = &[
    Choice {
        name: "h264_nvenc",
        before: &[],
        filter: "null",
        options: NVENC,
    },
    Choice {
        name: "h264_vaapi",
        before: VAAPI,
        filter: "hwupload,scale_vaapi=format=nv12",
        options: &["-async_depth", "1", "-rc_mode", "CBR"],
    },
    Choice {
        name: "h264_vaapi",
        before: VAAPI,
        filter: "format=nv12,hwupload",
        options: &["-async_depth", "1"],
    },
    Choice {
        name: "libx264",
        before: &[],
        filter: "format=yuv420p",
        options: X264,
    },
];
#[cfg(target_os = "linux")]
const VAAPI: &[&str] = &["-vaapi_device", "/dev/dri/renderD128"];

// On Windows ffmpeg captures by itself (Desktop Duplication), and NVENC and
// AMF read that picture without it ever leaving the graphics card.
#[cfg(windows)]
const CHOICES: &[Choice] = &[
    Choice {
        name: "h264_nvenc",
        before: &[],
        filter: "null",
        options: NVENC,
    },
    Choice {
        name: "h264_amf",
        before: &[],
        filter: "null",
        options: &["-usage", "ultralowlatency", "-rc", "cbr"],
    },
    Choice {
        name: "h264_qsv",
        before: &[],
        filter: "hwdownload,format=bgra,format=nv12",
        options: &[
            "-preset",
            "veryfast",
            "-async_depth",
            "1",
            "-low_power",
            "1",
        ],
    },
    Choice {
        name: "libx264",
        before: &[],
        filter: "hwdownload,format=bgra,format=yuv420p",
        options: X264,
    },
];

pub struct Encoder {
    pub child: Child,
    pub name: &'static str,
}

impl Drop for Encoder {
    fn drop(&mut self) {
        _ = self.child.kill();
        _ = self.child.wait();
    }
}

fn arguments(choice: &Choice, options: &Options, input: &[String]) -> Vec<String> {
    let rate = format!("{}M", options.mbps);
    // One frame's worth of buffer: no frame may borrow time from the next.
    let buffer = format!("{}k", options.mbps * 1000 / options.fps.max(1));
    let mut out: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostats"]
        .iter()
        .chain(choice.before)
        .map(ToString::to_string)
        .collect();
    out.extend_from_slice(input);
    out.extend(
        [
            "-an",
            "-vf",
            choice.filter,
            "-fps_mode",
            "passthrough",
            "-c:v",
            choice.name,
        ]
        .iter()
        .chain(choice.options)
        .chain(&["-bf", "0", "-g", "100000", "-b:v", &rate, "-maxrate", &rate])
        .chain(&["-bufsize", &buffer])
        .map(ToString::to_string),
    );
    out
}

fn works(choice: &Choice, options: &Options, size: (u32, u32)) -> bool {
    Command::new("ffmpeg")
        .args(arguments(choice, options, &os::probe_input(options, size)))
        .args(["-frames:v", "5", "-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn start(options: &Options, size: (u32, u32)) -> Result<Encoder> {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .status()
        .map_err(|_| "ffmpeg isn't installed, or isn't on the PATH")?;
    let wanted = |c: &&Choice| options.encoder.as_deref().is_none_or(|name| name == c.name);
    let choice = CHOICES
        .iter()
        .filter(wanted)
        .find(|c| works(c, options, size))
        .ok_or("no H.264 encoder worked; run ffmpeg by hand to see why")?;
    let child = Command::new("ffmpeg")
        .args(arguments(choice, options, &os::live_input(options, size)))
        .args(["-flush_packets", "1", "-f", "flv", "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    Ok(Encoder {
        child,
        name: choice.name,
    })
}
