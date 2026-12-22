//! Which fingers are on the screen. Windows wants all of them each time one
//! moves, and takes them off the screen when it hears nothing for a while.

use farhand_proto::TouchPhase;

/// As many as Windows takes, and as many as a person has.
pub const MOST: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contact {
    /// Touches the screen from this report on.
    Down,
    /// Is still there, moved or not.
    Held,
    /// Left with this report, or was called off.
    Up,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finger {
    /// What the viewer calls it.
    id: u8,
    /// What Windows calls it: the lowest number that is free.
    pub slot: u32,
    pub at: (i32, i32),
    pub contact: Contact,
}

#[derive(Debug, Default)]
pub struct Fingers {
    down: Vec<Finger>,
}

impl Fingers {
    /// Every finger as it is after this event, for one report to Windows.
    /// Empty when there is nothing to report.
    pub fn report(&mut self, id: u8, phase: TouchPhase, at: (i32, i32)) -> Vec<Finger> {
        let known = self.down.iter().position(|finger| finger.id == id);
        let index = match (known, phase) {
            (Some(index), _) => index,
            (None, TouchPhase::Down) if self.down.len() < MOST => {
                let free = |slot: &u32| self.down.iter().all(|finger| finger.slot != *slot);
                let Some(slot) = (0..MOST as u32).find(free) else {
                    return Vec::new();
                };
                self.down.push(Finger {
                    id,
                    slot,
                    at,
                    contact: Contact::Down,
                });
                return self.settle();
            }
            // Too many, or one that was let go of already.
            (None, TouchPhase::Down | TouchPhase::Move | TouchPhase::Up | TouchPhase::Cancel) => {
                return Vec::new();
            }
        };
        let finger = &mut self.down[index];
        match phase {
            TouchPhase::Down | TouchPhase::Move => finger.at = at,
            // Windows wants it to leave where it last was.
            TouchPhase::Up => finger.contact = Contact::Up,
            TouchPhase::Cancel => finger.contact = Contact::Cancelled,
        }
        self.settle()
    }

    /// Nothing changed, but Windows must hear that the fingers are there.
    pub fn still_there(&self) -> Vec<Finger> {
        self.down.clone()
    }

    pub fn cancel_all(&mut self) -> Vec<Finger> {
        for finger in &mut self.down {
            finger.contact = Contact::Cancelled;
        }
        self.settle()
    }

    /// The report, after which fingers that came are there and ones that
    /// left are gone.
    fn settle(&mut self) -> Vec<Finger> {
        let report = self.down.clone();
        self.down
            .retain(|finger| matches!(finger.contact, Contact::Down | Contact::Held));
        for finger in &mut self.down {
            finger.contact = Contact::Held;
        }
        report
    }
}

#[cfg(test)]
#[path = "fingers_tests.rs"]
mod tests;
