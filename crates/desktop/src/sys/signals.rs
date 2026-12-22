//! Logout, `systemctl stop` and Ctrl+C end farhand the same way as its own
//! button: sessions say goodbye and nothing stays pressed.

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
