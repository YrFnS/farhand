//! One of Windows' settings, changed for as long as somebody needs it and
//! then put back. Several may need it at once.

#[derive(Debug)]
pub struct Loan<T> {
    users: u32,
    /// How the person had it, if that had to be changed.
    before: Option<T>,
}

impl<T> Loan<T> {
    pub const fn new() -> Self {
        Self {
            users: 0,
            before: None,
        }
    }

    /// `change` is called for the first user only. It gives what was set
    /// before, or `None` when all was well as it was. An error means that this
    /// user doesn't count.
    pub fn take<E>(&mut self, change: impl FnOnce() -> Result<Option<T>, E>) -> Result<(), E> {
        if self.users == 0 {
            self.before = change()?;
        }
        self.users += 1;
        Ok(())
    }

    /// What to put back, after the last one is done.
    pub fn give_back(&mut self) -> Option<T> {
        self.users = self.users.saturating_sub(1);
        self.before.take_if(|_| self.users == 0)
    }
}

#[cfg(test)]
#[path = "loan_tests.rs"]
mod tests;
