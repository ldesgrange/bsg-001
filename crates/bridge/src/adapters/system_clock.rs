//! The clock of the computer, read in UTC.
//!
//! The command line has the same adapter: the two clients never depend on each other, so each keeps its own.

use std::time::{SystemTime, UNIX_EPOCH};

use bsg_001_application::Clock;
use bsg_001_domain::logging::ClockTime;

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Option<ClockTime> {
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        ClockTime::from_unix_seconds(since_1970.as_secs())
    }
}
