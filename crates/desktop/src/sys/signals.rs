//! Logout, `systemctl stop` and Ctrl+C end farhand the same way as its own
//! button: sessions say goodbye and nothing stays pressed.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

pub fn listen(on_end: impl Fn() + Send + 'static) {
    // Without this the system ends the process at once, as it does by itself.
    let Ok(mut signals) = Signals::new([SIGHUP, SIGINT, SIGTERM]) else {
        return;
    };
    let _ = thread::Builder::new()
        .name("farhand-signals".into())
        .spawn(move || {
            for (n, _) in signals.forever().enumerate() {
                if n > 0 {
                    // It was asked before and didn't manage.
                    std::process::exit(1);
                }
                on_end();
            }
        });
}

/// Stays when all of farhand is told to end. For a program that has its own
/// way to know when it is done.
pub fn ignore() {
    let asked = Arc::new(AtomicBool::new(false));
    for signal in [SIGHUP, SIGINT, SIGTERM] {
        let _ = signal_hook::flag::register(signal, Arc::clone(&asked));
    }
}
