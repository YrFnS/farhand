//! Hyprland has no "always on top" that a window can ask for, so farhand
//! asks for its strip through Hyprland's own socket.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use crate::shell::Role;

fn socket() -> Option<PathBuf> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    Some(runtime.join("hypr").join(instance).join(".socket.sock"))
}

/// Floating, on every workspace, at the top. Nothing happens on another
/// desktop. The tray icon shows the same when this doesn't work.
pub fn pin_strip() {
    let Some(socket) = socket() else {
        return;
    };
    let window = format!("class:^({})$", Role::Strip.app_id());
    let commands = format!(
        "[[BATCH]]dispatch setfloating {window};dispatch pin {window};dispatch movewindowpixel exact 40% 6,{window}"
    );
    let asked = UnixStream::connect(socket).and_then(|mut stream| {
        stream.set_read_timeout(Some(Duration::from_millis(300)))?;
        stream.set_write_timeout(Some(Duration::from_millis(300)))?;
        stream.write_all(commands.as_bytes())?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    });
    match asked {
        Ok(answer) if answer.replace("ok", "").trim().is_empty() => {}
        Ok(answer) => eprintln!("farhand: Hyprland didn't pin the strip: {}", answer.trim()),
        Err(error) => eprintln!("farhand: Hyprland didn't pin the strip: {error}"),
    }
}
