//! The few things only Hyprland itself knows, asked over its own socket.
//! Every answer is optional: Hyprland may be older, newer or another desktop.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use farhand_platform::{Error, Result};
use serde_json::Value;

const PATIENCE: Duration = Duration::from_millis(500);
const LARGEST: u64 = 4 << 20;
/// How soon to try again when Hyprland's news can't be had.
const AGAIN: Duration = Duration::from_secs(5);
/// How the keyboards of programs are called, ours among them.
const VIRTUAL: &str = "hl-virtual-keyboard";

/// The keyboard Hyprland counts as the main one.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MainKeyboard {
    pub rules: String,
    pub model: String,
    pub layout: String,
    pub variant: String,
    pub options: String,
    /// The language it types in now, as its layout names it.
    pub active: String,
}

fn answer(socket: &Path, words: &str) -> std::io::Result<Vec<u8>> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.write_all(words.as_bytes())?;
    let mut answer = Vec::new();
    stream.take(LARGEST).read_to_end(&mut answer)?;
    Ok(answer)
}

pub fn ask(socket: &Path, question: &str) -> Option<Value> {
    serde_json::from_slice(&answer(socket, question).ok()?).ok()
}

/// Whether Hyprland still runs, also when it has no time to answer.
pub fn is_there(socket: &Path) -> bool {
    UnixStream::connect(socket).is_ok()
}

/// An answer that is a list. `Lost` means that it says nothing, which is not
/// the same as an empty list.
pub fn list(socket: &Path, question: &str) -> Result<Vec<Value>> {
    match serde_json::from_str(&tell(socket, question)?) {
        Ok(Value::Array(list)) => Ok(list),
        _ => Err(Error::Lost(format!(
            "Hyprland's answer to {question} isn't a list."
        ))),
    }
}

/// Gives an order, and returns what Hyprland says to it. `Lost` means that it
/// says nothing.
pub fn tell(socket: &Path, order: &str) -> Result<String> {
    let answer =
        answer(socket, order).map_err(|e| Error::Lost(format!("Hyprland doesn't answer: {e}.")))?;
    Ok(String::from_utf8_lossy(&answer).trim().to_owned())
}

fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

/// Whether the lock screen is up. Older ones don't say.
pub fn is_locked(socket: &Path) -> Option<bool> {
    ask(socket, "j/locked")?["locked"].as_bool()
}

/// The name of the screen the person is working on.
pub fn focused_screen(socket: &Path) -> Option<String> {
    ask(socket, "j/monitors")?
        .as_array()?
        .iter()
        .find(|monitor| monitor["focused"] == true)?["name"]
        .as_str()
        .map(str::to_owned)
}

/// Where the pointer is, in units among all screens.
pub fn pointer_at(socket: &Path) -> Option<(i32, i32)> {
    let place = ask(socket, "j/cursorpos")?;
    let side = |name: &str| i32::try_from(place[name].as_i64()?).ok();
    Some((side("x")?, side("y")?))
}

pub fn main_keyboard(socket: &Path) -> Option<MainKeyboard> {
    let devices = ask(socket, "j/devices")?;
    // A program's keyboard only says what the program told it.
    let real: Vec<&Value> = devices["keyboards"]
        .as_array()?
        .iter()
        .filter(|keyboard| !text(keyboard, "name").starts_with(VIRTUAL))
        .collect();
    // An input method's keyboard may be the main one, and buttons count as
    // keyboards too.
    let keyboard = real
        .iter()
        .find(|keyboard| keyboard["main"] == true)
        .or_else(|| {
            let named = |keyboard: &&&Value| text(keyboard, "name").contains("keyboard");
            real.iter().find(named)
        })
        .or(real.first())?;
    Some(MainKeyboard {
        rules: text(keyboard, "rules"),
        model: text(keyboard, "model"),
        layout: text(keyboard, "layout"),
        variant: text(keyboard, "variant"),
        options: text(keyboard, "options"),
        active: text(keyboard, "active_keymap"),
    })
}

/// Tells which language the person has just switched their keyboard to.
pub struct Languages {
    questions: PathBuf,
    news: Option<UnixStream>,
    /// The start of a line whose rest is still to come.
    line: Vec<u8>,
    tried: Instant,
}

impl Languages {
    /// `questions` is the socket for questions. The one for news is beside it.
    pub fn follow(questions: &Path) -> Self {
        Self {
            questions: questions.to_owned(),
            news: news(questions),
            line: Vec::new(),
            tried: Instant::now(),
        }
    }

    /// The newest switch since the last call. Call it often: Hyprland hangs up
    /// on those who don't listen.
    pub fn switched(&mut self) -> Option<String> {
        let Some(stream) = &mut self.news else {
            if self.tried.elapsed() < AGAIN {
                return None;
            }
            self.tried = Instant::now();
            self.line.clear();
            self.news = news(&self.questions);
            self.news.as_ref()?;
            // It may have changed in between.
            return main_keyboard(&self.questions).map(|keyboard| keyboard.active);
        };
        let mut bytes = [0; 4096];
        let mut newest = None;
        loop {
            match stream.read(&mut bytes) {
                Ok(0) => break self.news = None,
                Ok(count) => {
                    for byte in &bytes[..count] {
                        if *byte == b'\n' {
                            newest = language(&self.line).or(newest);
                            self.line.clear();
                        } else if self.line.len() < bytes.len() {
                            self.line.push(*byte);
                        }
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => break self.news = None,
            }
        }
        newest
    }
}

fn news(questions: &Path) -> Option<UnixStream> {
    let stream = UnixStream::connect(questions.with_file_name(".socket2.sock")).ok()?;
    stream.set_nonblocking(true).ok()?;
    Some(stream)
}

/// The language in `activelayout>>keyboard,language`, when a person's keyboard
/// says it. A language may have commas in its name.
fn language(line: &[u8]) -> Option<String> {
    let line = std::str::from_utf8(line).ok()?;
    let (keyboard, language) = line.strip_prefix("activelayout>>")?.split_once(',')?;
    (!keyboard.starts_with(VIRTUAL)).then(|| language.to_owned())
}

/// From 0.57 on, Hyprland turns the picture of a rotated screen upright
/// itself. Before, as every other desktop, it hands out what the monitor
/// gets.
pub fn turns_pictures(socket: &Path) -> bool {
    let Some(version) = ask(socket, "j/version") else {
        return true;
    };
    let said = [text(&version, "version"), text(&version, "tag")];
    said.iter()
        .find_map(|said| {
            let mut numbers = said
                .trim_start_matches('v')
                .split(['.', '-'])
                .map_while(|number| number.parse::<u32>().ok());
            Some((numbers.next()?, numbers.next()?))
        })
        .is_none_or(|version| version >= (0, 57))
}

#[cfg(test)]
#[path = "hyprland_tests.rs"]
mod tests;
