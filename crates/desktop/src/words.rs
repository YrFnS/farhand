//! What the windows say, made from what the core says.

use std::time::{SystemTime, UNIX_EPOCH};

use farhand_core::{
    Direction, PairedDevice, Role, SessionStatus, Stats, TransferState, TransferStatus,
};
use farhand_proto::{DeviceId, EndReason, Platform};

pub fn platform(platform: Platform) -> &'static str {
    match platform {
        Platform::Windows => "windows",
        Platform::Linux => "linux",
        Platform::Android => "android",
    }
}

fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Windows => "Windows PC",
        Platform::Linux => "Linux PC",
        Platform::Android => "Android",
    }
}

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// Coarse on purpose: "3 hours ago" says enough.
pub fn ago(now: u64, then: u64) -> String {
    let seconds = now.saturating_sub(then);
    let some = |n: u64, what: &str| {
        if n == 1 {
            format!("{n} {what} ago")
        } else {
            format!("{n} {what}s ago")
        }
    };
    match seconds {
        0..60 => String::from("just now"),
        60..3600 => some(seconds / 60, "minute"),
        3600..86_400 => some(seconds / 3600, "hour"),
        _ => some(seconds / 86_400, "day"),
    }
}

pub fn device_status(device: &PairedDevice, nearby: bool, now: u64) -> String {
    let kind = platform_name(device.platform);
    match (nearby, device.last_seen) {
        (true, _) => format!("{kind}, nearby"),
        (false, Some(then)) => format!("{kind}, last connected {}", ago(now, then)),
        (false, None) => format!("{kind}, not seen yet"),
    }
}

/// Nobody answers a wake-up packet, so this promises nothing.
pub fn waking(name: &str) -> String {
    format!("{name} was asked to wake up. Give it up to a minute, then connect.")
}

pub fn sending(name: &str) -> String {
    format!("Sending to {name}")
}

pub fn session(status: &SessionStatus, now: u64) -> String {
    let what = match status.role {
        Role::Host => "Controls this PC",
        Role::Viewer => "Shown in a window here",
    };
    let since = ago(now, status.since).replace(" ago", "");
    if since == "just now" {
        String::from(what)
    } else {
        format!("{what}, for {since}")
    }
}

pub fn controlled_by(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => format!("{one} controls this PC"),
        [one, rest @ ..] => format!("{one} and {} more control this PC", rest.len()),
    }
}

pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if n < 1000 {
        return format!("{n} B");
    }
    let mut size = n as f64;
    let mut unit = "B";
    for next in UNITS {
        if size < 999.95 {
            break;
        }
        size /= 1000.0;
        unit = next;
    }
    format!("{size:.1} {unit}")
}

pub fn transfer(status: &TransferStatus, device: &str) -> String {
    let (going, went) = match status.direction {
        Direction::Sending => ("to", "Sent to"),
        Direction::Receiving => ("from", "Received from"),
    };
    match &status.state {
        TransferState::Running => format!(
            "{} of {} {going} {device}",
            bytes(status.done),
            bytes(status.size)
        ),
        TransferState::Done(_) => format!("{went} {device}, {}", bytes(status.size)),
        TransferState::Failed(why) => why.clone(),
    }
}

/// What came of some files of one device, for a notification that has its
/// name above.
pub fn files_ended(files: &[TransferStatus]) -> String {
    let count = |files: &[&TransferStatus]| match files {
        [one] => one.name.clone(),
        files => format!("{} files", files.len()),
    };
    let (mut arrived, mut failed) = (Vec::new(), Vec::new());
    for file in files {
        match &file.state {
            TransferState::Failed(why) => failed.push((file, why)),
            TransferState::Done(_) | TransferState::Running => arrived.push(file),
        }
    }
    let mut lines = Vec::new();
    if !arrived.is_empty() {
        lines.push(format!("{} arrived", count(&arrived)));
    }
    if let Some((_, why)) = failed.first() {
        let files: Vec<_> = failed.iter().map(|(file, _)| *file).collect();
        lines.push(format!("{} didn't get through: {why}", count(&files)));
    }
    lines.join("\n")
}

/// Two groups of four are easier to read out loud.
pub fn code(code: &str) -> String {
    let half = code.len() / 2;
    match code.split_at_checked(half) {
        Some((left, right)) if code.len() >= 6 => format!("{left} {right}"),
        _ => code.to_owned(),
    }
}

/// A typed code, without the spaces and dashes people put in.
pub fn plain_code(typed: &str) -> String {
    typed.chars().filter(char::is_ascii_alphanumeric).collect()
}

pub fn left(seconds: u64) -> String {
    format!("Works for {}:{:02} more", seconds / 60, seconds % 60)
}

/// The headline, what to do about it, and whether trying again by itself
/// makes sense.
pub fn ended(reason: EndReason, name: &str) -> (String, &'static str, bool) {
    match reason {
        EndReason::Closed => (format!("{name} ended the session"), "", false),
        EndReason::Stopped => (
            format!("Someone at {name} stopped the session"),
            "Ask them before you connect again.",
            false,
        ),
        EndReason::NotAllowed => (
            format!("{name} didn't let this PC in"),
            "Someone there has to say yes. You can turn on \"Connect without asking\" for this PC there.",
            false,
        ),
        EndReason::Unpaired => (
            format!("{name} has forgotten this PC"),
            "Pair the two again.",
            false,
        ),
        EndReason::Version => (
            format!("{name} runs another version of farhand"),
            "Update farhand on both devices.",
            false,
        ),
        EndReason::Failed => (
            format!("The connection to {name} broke"),
            "Check that it is on and on the network.",
            true,
        ),
    }
}

pub fn stats(stats: &Stats, decode_us: u32, size: (u32, u32)) -> String {
    let ms = |us: u32| f64::from(us) / 1000.0;
    format!(
        "{} x {}, {:.0} a second\n{:.1} Mbit/s{}\nDelay {:.0} ms, at worst {:.0} ms\nRound trip {:.1} ms\nEncode {:.1} ms, decode {:.1} ms",
        size.0,
        size.1,
        stats.fps,
        f64::from(stats.kbps) / 1000.0,
        if stats.relayed {
            ", through a relay"
        } else {
            ""
        },
        ms(stats.glass_us),
        ms(stats.glass_worst_us),
        ms(stats.round_trip_us),
        ms(stats.encode_us),
        ms(decode_us),
    )
}

/// Enough of an id to tell two devices apart by eye.
pub fn id(id: DeviceId) -> String {
    let text = id.to_string();
    let groups: Vec<&str> = (0..4)
        .filter_map(|group| text.get(group * 4..group * 4 + 4))
        .collect();
    groups.join(" ")
}

/// Why nobody can look at this PC, for the person who sits at it.
pub fn uncontrollable(error: &farhand_platform::Error) -> String {
    let error = sentence(&error.to_string());
    format!("Other devices can't control this PC. {error}")
}

/// What a system says about itself often starts small, because it can follow
/// other words. Here it stands alone.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
