//! With the pointer held to a window, X11 tells of each raw movement twice:
//! once for the window that holds it and once for the root. winit passes both
//! on without their times.

/// So many movements without a twin, and the server doesn't do it.
const ALONE: u32 = 3;

#[derive(Default)]
pub struct Twins {
    last: Option<(f64, f64)>,
    alone: u32,
}

impl Twins {
    /// Whether this movement is told of for the second time.
    pub fn again(&mut self, delta: (f64, f64)) -> bool {
        if self.alone >= ALONE {
            return false;
        }
        if self.last == Some(delta) {
            self.last = None;
            return true;
        }
        // The one before it had none.
        self.alone += u32::from(self.last.is_some());
        self.last = Some(delta);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::Twins;

    fn kept(deltas: &[(f64, f64)]) -> usize {
        let mut twins = Twins::default();
        deltas.iter().filter(|delta| !twins.again(**delta)).count()
    }

    #[test]
    fn the_second_of_each_pair_goes() {
        let a = (1.0, 0.0);
        let b = (2.0, -1.0);
        assert_eq!(kept(&[a, a, b, b, b, b, a, a]), 4);
        // One from before the pointer was held.
        assert_eq!(kept(&[b, a, a, b, b]), 3);
    }

    #[test]
    fn a_server_that_tells_once_loses_nothing_for_long() {
        let steps: Vec<_> = (0..5).map(|n| (f64::from(n), 0.0)).collect();
        assert_eq!(kept(&steps), 5);
        let mut same = steps;
        same.extend([(1.0, 0.0); 100]);
        assert_eq!(kept(&same), 105);
    }
}
