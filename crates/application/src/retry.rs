//! How long to wait before trying again after a failure, and what is worth telling about it.

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Display;
use core::time::Duration;

/// Waits that grow after each failure in a row, so that retries never spin, up to a cap, so that a recovery is not noticed too late.
#[derive(Debug)]
pub(crate) struct Backoff {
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
    pub(crate) fn after_failure(&mut self) -> Duration {
        let wait = self.next;
        self.next = (wait * 2).min(LONGEST);
        wait
    }
}

/// The attempts to reach the device and put it into service, from one success to the next.
///
/// They wait longer after each failure, and tell what is worth logging: a failure when it first happens or changes, and any other line once.
#[derive(Debug, Default)]
pub struct Attempts {
    backoff: Backoff,
    /// The last failure, as it reads.
    failure: Option<String>,
    /// The lines already told.
    told: Vec<String>,
}

/// What to do after a failed attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Retry {
    /// How long to wait before the next attempt.
    pub wait: Duration,
    /// Whether the failure is the first, or differs from the one before it.
    pub worth_logging: bool,
}

impl Attempts {
    /// Note a failed attempt.
    pub fn failed(&mut self, failure: &impl Display) -> Retry {
        let failure = failure.to_string();
        let worth_logging = self.failure.as_ref() != Some(&failure);
        self.failure = Some(failure);
        Retry {
            wait: self.backoff.after_failure(),
            worth_logging,
        }
    }

    /// Whether `line`, such as a warning, is told for the first time since the last success, which then notes it as told.
    pub fn first_time(&mut self, line: &str) -> bool {
        let first = !self.told.iter().any(|told| told == line);
        if first {
            self.told.push(line.to_owned());
        }
        first
    }

    /// Note a successful attempt: what follows starts over.
    pub fn succeeded(&mut self) {
        *self = Self::default();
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
    fn logs_the_first_failure_and_each_that_differs_from_the_one_before() {
        let mut attempts = Attempts::default();
        let failures = ["lost", "not found", "not found", "lost"].map(|failure| attempts.failed(&failure));
        assert_eq!(failures.map(|retry| retry.worth_logging), [true, true, false, true]);
        assert_eq!(failures.map(|retry| retry.wait.as_secs()), [5, 10, 20, 40]);
    }

    #[test]
    fn tells_a_line_once_until_the_attempts_succeed() {
        let mut attempts = Attempts::default();
        assert!(attempts.first_time("records erased"));
        attempts.failed(&"did not start");
        assert!(!attempts.first_time("records erased"));
        assert!(attempts.first_time("something else"));
        attempts.succeeded();
        assert!(attempts.first_time("records erased"));
    }

    #[test]
    fn starts_over_after_a_success() {
        let mut attempts = Attempts::default();
        attempts.failed(&"lost");
        attempts.failed(&"lost");
        attempts.succeeded();
        let retry = attempts.failed(&"lost");
        assert_eq!((retry.wait.as_secs(), retry.worth_logging), (5, true));
    }

    #[test]
    fn never_waits_longer_than_5_minutes() {
        let mut backoff = Backoff::default();
        let waits: [u64; 9] = core::array::from_fn(|_| backoff.after_failure().as_secs());
        assert_eq!(waits, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
    }
}
