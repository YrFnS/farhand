//! What the windows say, made from what the core says.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::lang::tr;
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

fn platform_name(platform: Platform) -> String {
    match platform {
        Platform::Windows => tr!("Windows PC"),
        Platform::Linux => tr!("Linux PC"),
        Platform::Android => tr!("Android"),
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
    match seconds {
        0..60 => tr!("just now"),
        60..3600 => tr!("{n} minute ago" | "{n} minutes ago", seconds / 60),
        3600..86_400 => tr!("{n} hour ago" | "{n} hours ago", seconds / 3600),
        _ => tr!("{n} day ago" | "{n} days ago", seconds / 86_400),
    }
}

/// As coarse, and nothing for less than a minute.
fn lasting(seconds: u64) -> Option<String> {
    Some(match seconds {
        0..60 => return None,
        60..3600 => tr!("{n} minute" | "{n} minutes", seconds / 60),
        3600..86_400 => tr!("{n} hour" | "{n} hours", seconds / 3600),
        _ => tr!("{n} day" | "{n} days", seconds / 86_400),
    })
}

pub fn device_status(device: &PairedDevice, nearby: bool, now: u64) -> String {
    let kind = platform_name(device.platform);
    match (nearby, device.last_seen) {
        (true, _) => tr!("{kind}, nearby", kind = kind),
        (false, Some(then)) => {
            tr!(
                "{kind}, last connected {when}",
                kind = kind,
                when = ago(now, then)
            )
        }
        (false, None) => tr!("{kind}, not seen yet", kind = kind),
    }
}

/// Nobody answers a wake-up packet, so this promises nothing.
pub fn waking(name: &str) -> String {
    tr!(
        "{name} was asked to wake up. Give it up to a minute, then connect.",
        name = name
    )
}

pub fn sending(name: &str) -> String {
    tr!("Sending to {name}", name = name)
}

pub fn session(status: &SessionStatus, now: u64) -> String {
    let what = match status.role {
        Role::Host => tr!("Controls this PC"),
        Role::Viewer => tr!("Shown in a window here"),
    };
    match lasting(now.saturating_sub(status.since)) {
        Some(time) => tr!("{what}, for {time}", what = what, time = time),
        None => what,
    }
}

pub fn controlled_by(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => tr!("{name} controls this PC", name = one),
        [one, rest @ ..] => tr!(
            "{name} and {n} more controls this PC" | "{name} and {n} more control this PC",
            rest.len() as u64,
            name = one
        ),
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
    let (done, size) = (bytes(status.done), bytes(status.size));
    match (&status.state, status.direction) {
        (TransferState::Running, Direction::Sending) => tr!(
            "{done} of {size} to {name}",
            done = done,
            size = size,
            name = device
        ),
        (TransferState::Running, Direction::Receiving) => tr!(
            "{done} of {size} from {name}",
            done = done,
            size = size,
            name = device
        ),
        (TransferState::Done(_), Direction::Sending) => {
            tr!("Sent to {name}, {size}", name = device, size = size)
        }
        (TransferState::Done(_), Direction::Receiving) => {
            tr!("Received from {name}, {size}", name = device, size = size)
        }
        (TransferState::Failed(why), _) => why.clone(),
    }
}

/// What came of some files of one device, for a notification that has its
/// name above.
pub fn files_ended(files: &[TransferStatus]) -> String {
    let (mut arrived, mut failed) = (Vec::new(), Vec::new());
    for file in files {
        match &file.state {
            TransferState::Failed(why) => failed.push((file, why)),
            TransferState::Done(_) | TransferState::Running => arrived.push(file),
        }
    }
    let mut lines = Vec::new();
    if !arrived.is_empty() {
        lines.push(match arrived.as_slice() {
            [one] => tr!("{name} arrived", name = one.name),
            files => tr!("{n} file arrived" | "{n} files arrived", files.len() as u64),
        });
    }
    if let Some((_, why)) = failed.first() {
        lines.push(match failed.as_slice() {
            [(one, _)] => tr!(
                "{name} didn't get through: {why}",
                name = one.name,
                why = why
            ),
            files => tr!(
                "{n} file didn't get through: {why}" | "{n} files didn't get through: {why}",
                files.len() as u64,
                why = why
            ),
        });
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
    tr!(
        "Works for {time} more",
        time = format!("{}:{:02}", seconds / 60, seconds % 60)
    )
}

/// The headline, what to do about it, and whether trying again by itself
/// makes sense.
pub fn ended(reason: EndReason, name: &str) -> (String, String, bool) {
    match reason {
        EndReason::Closed => (
            tr!("{name} ended the session", name = name),
            String::new(),
            false,
        ),
        EndReason::Stopped => (
            tr!("Someone at {name} stopped the session", name = name),
            tr!("Ask them before you connect again."),
            false,
        ),
        EndReason::NotAllowed => (
            tr!("{name} didn't let this PC in", name = name),
            tr!(
                "Someone there has to say yes. You can turn on \"Connect without asking\" for this PC there."
            ),
            false,
        ),
        EndReason::Unpaired => (
            tr!("{name} has forgotten this PC", name = name),
            tr!("Pair the two again."),
            false,
        ),
        EndReason::Version => (
            tr!("{name} runs another version of farhand", name = name),
            tr!("Update farhand on both devices."),
            false,
        ),
        EndReason::Failed => (
            tr!("The connection to {name} broke", name = name),
            tr!("Check that it is on and on the network."),
            true,
        ),
    }
}

pub fn stats(stats: &Stats, decode_us: u32, size: (u32, u32)) -> String {
    let whole = |us: u32| format!("{:.0} ms", f64::from(us) / 1000.0);
    let ms = |us: u32| format!("{:.1} ms", f64::from(us) / 1000.0);
    let rate = format!("{:.1} Mbit/s", f64::from(stats.kbps) / 1000.0);
    [
        tr!(
            "{size}, {fps} a second",
            size = format!("{} x {}", size.0, size.1),
            fps = format!("{:.0}", stats.fps)
        ),
        if stats.relayed {
            tr!("{rate}, through a relay", rate = rate)
        } else {
            rate
        },
        tr!(
            "Delay {time}, at worst {worst}",
            time = whole(stats.glass_us),
            worst = whole(stats.glass_worst_us)
        ),
        tr!("Round trip {time}", time = ms(stats.round_trip_us)),
        tr!(
            "Encode {there}, decode {here}",
            there = ms(stats.encode_us),
            here = ms(decode_us)
        ),
    ]
    .join("\n")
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
    tr!("Other devices can't control this PC. {why}", why = error)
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
