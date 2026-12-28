//! What other farhands ask of this one, from the command line.

use std::path::PathBuf;
use std::sync::Weak;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use farhand_core::Files;

use super::{App, post};
use crate::control::{Answer, Handler, Request, find};
use crate::lang::in_english;
use crate::net::Net;
use crate::words;

/// Runs on the channel's threads. They outlive the windows, so they mustn't
/// keep the network: its end is what says goodbye and lets go of held keys.
pub fn handler(net: Option<Weak<Net>>) -> Handler {
    Box::new(move |request| {
        if request == Request::Stop
            && let Some(net) = &net
        {
            // Not through the windows, which may be busy.
            if let Some(net) = net.upgrade() {
                net.stop_all();
            }
            return Answer::yes("Nobody controls this PC now.");
        }
        if request == Request::Quit {
            // A moment later, so that the answer gets out first.
            thread::spawn(|| {
                thread::sleep(Duration::from_millis(100));
                super::quit();
            });
            return Answer::yes("farhand ends.");
        }
        // On this thread, where nobody else waits for it.
        let files = match &request {
            Request::Send { paths, .. } => match find_files(paths) {
                Ok(files) => Some(files),
                Err(why) => return Answer::no(why),
            },
            Request::Show
            | Request::Stop
            | Request::Status
            | Request::Ids
            | Request::Wake { .. }
            | Request::Connect { .. }
            | Request::Quit => None,
        };
        let (send, receive) = channel();
        post(move |app| {
            // Nobody waits any more when it took too long.
            let _ = send.send(app.request(request, files));
        });
        receive
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| Answer::no("The running farhand is busy. Try again."))
    })
}

fn find_files(paths: &[PathBuf]) -> Result<Files, String> {
    if let Some(missing) = paths.iter().find(|path| !path.exists()) {
        return Err(format!("There is no {}.", missing.display()));
    }
    Files::find(paths).map_err(|error| error.to_string())
}

impl App {
    fn request(&mut self, request: Request, files: Option<Files>) -> Answer {
        self.act(request, files)
            .map_or_else(Answer::no, Answer::yes)
    }

    fn act(&mut self, request: Request, files: Option<Files>) -> Result<String, String> {
        match request {
            Request::Show => {
                self.show_main();
                Ok(String::new())
            }
            Request::Stop => {
                self.net()?.stop_all();
                Ok("Nobody controls this PC now.".into())
            }
            Request::Quit => {
                super::quit();
                Ok("farhand ends.".into())
            }
            Request::Status => in_english(|| self.status()),
            Request::Ids => {
                let net = self.net()?;
                let mut lines = vec![format!("{}  this PC", net.id())];
                let devices = net.devices().into_iter();
                lines.extend(devices.map(|device| format!("{}  {}", device.id, device.name)));
                Ok(lines.join("\n"))
            }
            Request::Wake { device } => {
                let net = self.net()?;
                let devices = net.devices();
                let device = find(&devices, |device| &device.name, &device)?;
                net.wake(device.id).map_err(|error| error.to_string())?;
                Ok(in_english(|| words::waking(&device.name)))
            }
            Request::Connect { device } => {
                let devices = self.net()?.devices();
                let device = find(&devices, |device| &device.name, &device)?;
                self.connect(device.id);
                Ok(format!("Connecting to {}.", device.name))
            }
            Request::Send { device, .. } => {
                let devices = self.net()?.devices();
                let device = find(&devices, |device| &device.name, &device)?;
                if let Some(files) = files {
                    self.send(device.id, files)?;
                }
                Ok(format!(
                    "Sending to {}. The window shows how far it is.",
                    device.name
                ))
            }
        }
    }

    fn status(&self) -> Result<String, String> {
        let net = self.net()?;
        let now = words::now();
        let mut lines = Vec::new();
        for session in &self.sessions {
            lines.push(format!(
                "{}: {}",
                session.name,
                words::session(session, now)
            ));
        }
        if lines.is_empty() {
            lines.push("Nothing is connected.".into());
        }
        lines.push(String::new());
        let nearby = net.nearby();
        for device in net.devices() {
            let near = nearby.iter().any(|near| near.id == device.id);
            lines.push(format!(
                "{}: {}",
                device.name,
                words::device_status(&device, near, now)
            ));
        }
        Ok(lines.join("\n").trim_end().to_owned())
    }
}
