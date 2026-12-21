//! Lets one phone in at a time, sends it the screen and clicks when it taps.

use std::io::{BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::flv::{Reader, Unit};
use crate::protocol::{self, CODE_LEN, CONFIG, FRAME, PING, PONG, TAP, WELCOME};
use crate::tap::Taps;
use crate::{Options, Result, encoder, os};

const WRONG_CODES_ALLOWED: u32 = 5;
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Server {
    options: Options,
    taps: Arc<Taps>,
    listener: TcpListener,
    code: String,
}

fn new_code() -> Result<String> {
    let number = getrandom::u64().map_err(|e| e.to_string())? % 1_000_000;
    Ok(format!("{number:06}"))
}

/// This PC's address on the home network. Nothing is sent: a UDP `connect`
/// only makes the system choose the way out.
fn own_address() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.168.1.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

impl Server {
    pub fn open(options: Options, taps: Arc<Taps>) -> Result<Self> {
        let host = if options.self_test {
            "127.0.0.1"
        } else {
            "0.0.0.0"
        };
        let listener = TcpListener::bind((host, options.port))
            .map_err(|e| format!("port {} can't be opened: {e}", options.port))?;
        Ok(Self {
            options,
            taps,
            listener,
            code: new_code()?,
        })
    }

    pub fn code(&self) -> String {
        self.code.clone()
    }

    pub fn serve(self) -> Result<()> {
        if !self.options.self_test {
            let address = own_address().unwrap_or_else(|| "this PC's address".into());
            println!(
                "On the phone: {address}:{}  code {}",
                self.options.port, self.code
            );
        }
        let mut wrong = 0;
        for stream in self.listener.incoming() {
            let stream = stream?;
            match self.admit(&stream) {
                Ok(true) => {
                    wrong = 0;
                    if let Err(error) = self.session(&stream) {
                        eprintln!("session ended: {error}");
                    }
                    _ = stream.shutdown(Shutdown::Both);
                }
                Ok(false) => {
                    wrong += 1;
                    eprintln!("a device sent a wrong code");
                    if wrong == WRONG_CODES_ALLOWED {
                        return Err("too many wrong codes; start again for a new one".into());
                    }
                }
                Err(error) => eprintln!("a device left before it sent the code: {error}"),
            }
        }
        Ok(())
    }

    fn admit(&self, mut stream: &TcpStream) -> Result<bool> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(HELLO_TIMEOUT))?;
        let mut code = [0; CODE_LEN];
        stream.read_exact(&mut code)?;
        stream.set_read_timeout(None)?;
        Ok(code == self.code.as_bytes())
    }

    fn session(&self, stream: &TcpStream) -> Result<()> {
        let size = os::screen_size(&self.options)?;
        let mut encoder = encoder::start(&self.options, size)?;
        println!("sending {}x{} with {}", size.0, size.1, encoder.name);
        let mut writer = stream;
        writer.write_all(WELCOME)?;
        writer.write_all(&size.0.to_be_bytes())?;
        writer.write_all(&size.1.to_be_bytes())?;

        let stdin = encoder.child.stdin.take().ok_or("ffmpeg has no input")?;
        let mut stdout = encoder.child.stdout.take().ok_or("ffmpeg has no output")?;
        let options = self.options.clone();
        let feeding = thread::spawn(move || os::feed(&options, size, stdin));

        // Two threads write: the video here, and the answers to pings.
        let out = Arc::new(Mutex::new(stream.try_clone()?));
        let requests = {
            let (out, input) = (out.clone(), stream.try_clone()?);
            let (taps, options) = (self.taps.clone(), self.options.clone());
            thread::spawn(move || {
                let ended = answer(input, &out, &taps, &options);
                // Unblocks the video loop when the phone has gone.
                _ = out.lock().unwrap().shutdown(Shutdown::Both);
                ended
            })
        };

        let sent = self.video(&mut stdout, &out);
        _ = stream.shutdown(Shutdown::Both);
        // Before `stdout` closes, or ffmpeg complains about it.
        drop(encoder);
        let fed = feeding.join().map_err(|_| "the capture thread crashed")?;
        let answered = requests.join().map_err(|_| "the input thread crashed")?;
        println!("the phone has left");
        // The capture's own error says more than the broken pipe it causes.
        fed.and(answered).and(sent)
    }

    fn video(&self, stdout: impl Read, out: &Mutex<TcpStream>) -> Result<()> {
        let mut frames = Reader::open(BufReader::with_capacity(1 << 20, stdout))?;
        while let Some(unit) = frames.next()? {
            let written = match unit {
                Unit::Config(data) => {
                    protocol::send(&mut *out.lock().unwrap(), CONFIG, [&data, &[]])
                }
                Unit::Frame { data, .. } => {
                    let shown = self.taps.frame(data.len(), Instant::now());
                    let head = protocol::frame_head(shown);
                    protocol::send(&mut *out.lock().unwrap(), FRAME, [&head, &data])
                }
            };
            match written {
                Err(e) if gone(e.kind()) => return Ok(()),
                other => other?,
            }
        }
        Ok(())
    }
}

fn gone(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::BrokenPipe
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::UnexpectedEof
            | ErrorKind::NotConnected
    )
}

fn answer(
    mut input: TcpStream,
    out: &Mutex<TcpStream>,
    taps: &Taps,
    options: &Options,
) -> Result<()> {
    let mut mouse = if options.look {
        None
    } else {
        Some(os::Mouse::open(options)?)
    };
    loop {
        let (kind, number) = match protocol::request(&mut input) {
            Err(e) if gone(e.kind()) => return Ok(()),
            other => other?,
        };
        match (kind, &mut mouse) {
            (TAP, Some(mouse)) => {
                taps.arrived(number, Instant::now());
                mouse.click()?;
            }
            (TAP, None) => {}
            (PING, _) => {
                protocol::send(
                    &mut *out.lock().unwrap(),
                    PONG,
                    [&number.to_be_bytes(), &[]],
                )?;
            }
            _ => return Err(format!("the phone sent an unknown message {kind}").into()),
        }
    }
}
