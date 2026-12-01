//! How long to wait before trying again after a failure.

use core::time::Duration;

/// Waits that grow after each failure in a row, so that retries never spin, up to a cap, so that a recovery is not noticed too late.
#[derive(Debug)]
pub struct Backoff {
    next: Duration,
}

const FIRST: Duration = Duration::from_secs(5);
const LONGEST: Duration = Duration::from_mins(5);

impl Default for Backoff {
    /// Ready for a first failure.
    fn default() -> Self {
        Self { next: FIRST }
    }
}

impl Backoff {
    /// How long to wait after one more failure in a row.
    pub fn after_failure(&mut self) -> Duration {
        let wait = self.next;
        self.next = (wait * 2).min(LONGEST);
        wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_5_seconds_after_the_first_failure_and_twice_as_long_after_each_that_follows() {
        let mut backoff = Backoff::default();
        let waits: [u64; 5] = core::array::from_fn(|_| backoff.after_failure().as_secs());
        assert_eq!(waits, [5, 10, 20, 40, 80]);
    }

    #[test]
    fn never_waits_longer_than_5_minutes() {
        let mut backoff = Backoff::default();
        let waits: [u64; 9] = core::array::from_fn(|_| backoff.after_failure().as_secs());
        assert_eq!(waits, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
    }
}
