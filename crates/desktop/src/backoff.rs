//! When a broken session is tried again.

use std::time::Duration;

/// Quick at first, for a network that blinked, then slower, then not at all.
#[derive(Debug, Default)]
pub struct Backoff {
    tries: usize,
}

const WAITS: [u64; 14] = [1, 1, 2, 2, 3, 3, 5, 5, 10, 10, 30, 30, 60, 60];

impl Backoff {
    pub fn next(&mut self) -> Option<Duration> {
        let wait = WAITS.get(self.tries).copied().map(Duration::from_secs);
        self.tries += 1;
        wait
    }

    /// The other side answered.
    pub fn worked(&mut self) {
        self.tries = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_slows_down_and_gives_up() {
        let mut backoff = Backoff::default();
        let waits: Vec<_> = std::iter::from_fn(|| backoff.next()).collect();
        assert_eq!(waits.len(), WAITS.len());
        assert!(waits.is_sorted());
        assert_eq!(backoff.next(), None);
        backoff.worked();
        assert_eq!(backoff.next(), Some(Duration::from_secs(1)));
    }
}
