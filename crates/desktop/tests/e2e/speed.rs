//! Numbers, not checks. Run them alone and optimised:
//! `cargo test --release -p farhand-desktop --test e2e -- --ignored --nocapture speed`

use std::fs;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use farhand_linux::testing::{Seen, Window};
use farhand_proto::Key;

use crate::alone;
use crate::eyes::{Eyes, apart, keep, look, pixel};
use crate::input::Hands;
use crate::pc::{Pc, settings};
use crate::picture::{Session, paired, prefs};

const SIZES: [(&str, u32, u32); 2] = [("1080p", 1920, 1080), ("1440p", 2560, 1440)];

fn mode((_, width, height): (&str, u32, u32)) -> String {
    format!("output HEADLESS-1 mode {width}x{height}@60Hz")
}

/// Seconds of processor time so far, and megabytes that are its own.
fn used(pc: &Pc) -> (f64, f64) {
    let stat = fs::read_to_string(format!("/proc/{}/stat", pc.pid())).unwrap();
    let fields: Vec<&str> = stat
        .rsplit(')')
        .next()
        .unwrap()
        .split_whitespace()
        .collect();
    let ticks: f64 = fields[11].parse::<f64>().unwrap() + fields[12].parse::<f64>().unwrap();
    let memory = fs::read_to_string(format!("/proc/{}/smaps_rollup", pc.pid())).unwrap();
    let field = |name: &str| {
        let line = memory.lines().find(|line| line.starts_with(name)).unwrap();
        let number = line.split_whitespace().nth(1).unwrap();
        number.parse::<f64>().unwrap() / 1024.0
    };
    (ticks / 100.0, field("Rss:"))
}

struct Used {
    cpu: f64,
    memory: f64,
}

fn during(pc: &Pc, before: (f64, f64), since: Instant) -> Used {
    let now = used(pc);
    Used {
        cpu: (now.0 - before.0) / since.elapsed().as_secs_f64() * 100.0,
        memory: now.1,
    }
}

/// What looks like pages of text, twice as tall as the screen.
fn pages(width: u32, height: u32) -> Vec<u8> {
    let mut seed = 7_u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 16
    };
    let (columns, lines) = (width / 9, height * 2 / 20);
    let letters: Vec<u32> = (0..columns * lines).map(|_| random()).collect();
    let mut bytes = Vec::with_capacity(width as usize * height as usize * 8);
    for y in 0..height * 2 {
        for x in 0..width {
            let (column, line) = (x / 9, y / 20);
            let letter = letters.get((line * columns + column) as usize).copied();
            let shape = letter.unwrap_or(0);
            let (dx, dy) = (x % 9 / 2, y % 20 / 3);
            let ink = shape % 6 > 0 && dy < 5 && dx < 4 && (shape >> (dx * 3 + dy) & 1) == 1;
            let colour: u32 = if ink { 0xFF_DD_E0_E4 } else { 0xFF_1E_22_26 };
            bytes.extend(colour.to_le_bytes());
        }
    }
    bytes
}

fn session(size: (&'static str, u32, u32), in_flight: u8) -> (Session, Window) {
    let config = mode(size);
    let mut session = paired(&config, &config, &|settings| {
        settings.frames_in_flight = in_flight;
        settings.max_kbps = 30_000;
    });
    prefs(
        &session.viewer,
        r#"{ "viewer_stats": true, "viewer_sound": false }"#,
    );
    let window = Window::open(&session.host.sway.place, "HEADLESS-1");
    session.start();
    session.connect();
    (session, window)
}

#[test]
#[ignore = "it measures"]
fn speed_of_moving_pictures() {
    let _alone = alone();
    for size in SIZES {
        let pages = pages(size.1, size.2);
        for in_flight in [1, 2, 3] {
            let (session, mut window) = session(size, in_flight);
            let (row, whole) = (size.1 as usize * 4, (size.1 * size.2) as usize * 4);
            let mut turn = 0;
            let mut run = |seconds: u64, each: &mut dyn FnMut()| {
                let start = Instant::now();
                let mut next = start;
                while start.elapsed() < Duration::from_secs(seconds) {
                    let top = (turn * 6) % size.2 as usize;
                    window.draw(|pixels| pixels.copy_from_slice(&pages[top * row..][..whole]));
                    turn += 1;
                    next += Duration::from_micros(16_667);
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                    each();
                }
                turn
            };
            run(4, &mut || {});
            let (host, viewer) = (used(&session.host), used(&session.viewer));
            let start = Instant::now();
            let drawn = run(8, &mut || {});
            let host = during(&session.host, host, start);
            let viewer = during(&session.viewer, viewer, start);
            keep(
                &format!("speed-{}-{in_flight}", size.0),
                &look(&session.viewer, 0),
            );
            println!(
                "{} {in_flight} in flight: host {:.0} % {:.0} MB, viewer {:.0} % {:.0} MB ({drawn} drawn)",
                size.0, host.cpu, host.memory, viewer.cpu, viewer.memory
            );
        }
    }
}

/// How long the window takes to answer a key, seen by `eyes`.
fn answers(hands: &mut Hands, mut eyes: Eyes, window: &mut Window, count: usize) -> [Vec<f64>; 2] {
    let (send, came) = channel();
    let mut times = [Vec::new(), Vec::new()];
    std::thread::scope(|scope| {
        scope.spawn(move || {
            for turn in 0..count {
                window.see_within(Duration::from_secs(20), |seen| {
                    seen.iter().any(|s| matches!(s, Seen::Key(_, false, _)))
                });
                send.send(Instant::now()).unwrap();
                window.fill(if turn % 2 == 0 {
                    0xF0_F0_F0
                } else {
                    0x10_10_10
                });
            }
        });
        for turn in 0..count {
            // Not in step with the screen's refresh.
            std::thread::sleep(Duration::from_micros(
                230_000 + (turn as u64 * 7919) % 16_667,
            ));
            while eyes.next(Duration::ZERO).is_some() {}
            let start = Instant::now();
            hands.tap(Key::A);
            let wanted = if turn % 2 == 0 {
                0xF0_F0_F0
            } else {
                0x10_10_10
            };
            let shown = eyes.until("the answer", |frame| {
                apart(pixel(frame, 200, 300), wanted) < 24
            });
            let arrived = came.recv().unwrap();
            times[0].push((arrived - start).as_secs_f64() * 1000.0);
            times[1].push(shown.saturating_duration_since(start).as_secs_f64() * 1000.0);
        }
    });
    times
}

fn say(what: &str, times: [Vec<f64>; 2]) {
    let [arrived, shown] = times.map(|mut times| {
        times.sort_by(f64::total_cmp);
        let at = |part: usize| times[(times.len() - 1) * part / 100];
        format!("{:.1} / {:.1} / {:.1}", at(50), at(90), at(100))
    });
    println!(
        "{what}: key at the window {arrived} ms, answer on the screen {shown} ms (median / 90 % / worst)"
    );
}

#[test]
#[ignore = "it measures"]
fn speed_from_a_key_to_the_answer() {
    let _alone = alone();
    for size in SIZES {
        for in_flight in [1, 2, 3] {
            let (session, mut window) = session(size, in_flight);
            session.wait_for_picture();
            // It stays, so that the window keeps the keyboard it was given.
            let mut own = Hands::at(&session.host);
            window.wait_for_input();
            if in_flight == 1 {
                // What the desktop and this test take by themselves.
                let eyes = Eyes::on(&session.host.desktop, 0);
                say(
                    &format!("{} without farhand", size.0),
                    answers(&mut own, eyes, &mut window, 40),
                );
            }
            let mut hands = Hands::at(&session.viewer);
            std::thread::sleep(Duration::from_secs(1));
            window.seen();
            let eyes = Eyes::on(&session.viewer.desktop, 0);
            let times = answers(&mut hands, eyes, &mut window, 60);
            say(&format!("{} {in_flight} in flight", size.0), times);
        }
    }
}

#[test]
#[ignore = "it measures"]
fn speed_costs_nothing_when_idle() {
    let _alone = alone();
    let mut session = paired("", "", &|_| {});
    // As it is after a start at login, findable by others.
    settings(&session.host, &|settings| settings.discoverable = true);
    session.start();
    let rest = |session: &Session, what: &str| {
        std::thread::sleep(Duration::from_secs(5));
        let before = [used(&session.host), used(&session.viewer)];
        let start = Instant::now();
        std::thread::sleep(Duration::from_secs(20));
        for (pc, before) in [&session.host, &session.viewer].into_iter().zip(before) {
            let used = during(pc, before, start);
            println!(
                "{what}, {}: {:.2} % {:.0} MB",
                pc.name, used.cpu, used.memory
            );
        }
    };
    rest(&session, "hidden");
    session.connect();
    session.wait_for_picture();
    rest(&session, "a session at rest");
    session.viewer.sway.tell("[app_id=farhand-viewer] kill");
    rest(&session, "hidden after it");
}
