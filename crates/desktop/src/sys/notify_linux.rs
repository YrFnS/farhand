//! Messages from farhand while its window is closed, over the desktop's own
//! notifications.

use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::Value;

/// Shows it, and returns before it is there. Without a program for
/// notifications nothing happens.
pub fn show(title: String, text: String) {
    // The bus can take its time.
    let work = move || _ = tell(&title, &text);
    _ = std::thread::Builder::new()
        .name("notify".into())
        .spawn(work);
}

fn tell(title: &str, text: &str) -> zbus::Result<()> {
    let hints = HashMap::from([("desktop-entry", Value::from("farhand"))]);
    let actions: [&str; 0] = [];
    // The desktop chooses how long it stays.
    let time = -1;
    let words = (
        "farhand",
        0_u32,
        "farhand",
        title,
        plain(text),
        &actions[..],
        hints,
        time,
    );
    Connection::session()?.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &words,
    )?;
    Ok(())
}

/// Many desktops read a text as markup. File names come from other devices.
fn plain(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
#[path = "notify_linux_tests.rs"]
mod tests;
