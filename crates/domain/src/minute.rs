//! The minutes of a device's measuring time, which both of its dose values follow.
//!
//! The device counts pulses minute by minute of its measuring time: the one-minute value holds the pulses of the last complete minute, and the average those of the last ten.
//! Both change only when one of those minutes ends, so a reading is labelled with the minute it was read in.

use core::fmt::{self, Display, Formatter};
use core::num::NonZeroU32;
use core::time::Duration;

use crate::reading::MeasuringTime;

/// A minute of a device's measuring time, counted from its start, days included.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceMinute(u32);

/// How a minute read follows the last one read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Succession {
    /// The same minute, read again.
    Same,
    /// The minute after it.
    Next,
    /// A later minute, after minutes that were not read.
    Later { skipped: DeviceMinutes },
    /// A minute of a new session: the device was started again since.
    NewSession,
}

/// A number of minutes of the device, at least one, such as those skipped between two readings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceMinutes(NonZeroU32);

impl DeviceMinutes {
    /// That many minutes, unless there are none.
    #[must_use]
    pub fn new(count: u32) -> Option<Self> {
        NonZeroU32::new(count).map(Self)
    }
}

impl Display for DeviceMinutes {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let count = self.0.get();
        write!(formatter, "{count} device {}", if count == 1 { "minute" } else { "minutes" })
    }
}

/// Each clock counts in whole minutes, so the device's and the computer's can differ by one minute with nothing wrong.
const MINUTES_LOST_BY_A_RESTART: u64 = 2;

impl DeviceMinute {
    /// The minute of this measuring time, unless it is no real time.
    #[must_use]
    pub fn of(time: MeasuringTime) -> Option<Self> {
        time.seconds().map(|seconds| Self(seconds / 60))
    }

    /// How this minute follows `last`, read when the computer's clock showed `elapsed` less, if it showed a time both times.
    ///
    /// Starting the device sets its measuring time back to the start of the day it is in, so a minute earlier than the last one is a new session.
    /// A session started long enough ago can show a later minute, but then the device counted fewer minutes since the last one than the computer did.
    #[must_use]
    pub fn after(self, last: Self, elapsed: Option<Duration>) -> Succession {
        let Some(minutes) = self.0.checked_sub(last.0) else {
            return Succession::NewSession;
        };
        if elapsed.is_some_and(|elapsed| elapsed.as_secs() / 60 >= u64::from(minutes) + MINUTES_LOST_BY_A_RESTART) {
            return Succession::NewSession;
        }
        match minutes {
            0 => Succession::Same,
            1 => Succession::Next,
            skipped => Succession::Later {
                skipped: DeviceMinutes::new(skipped - 1).expect("at least one minute between"),
            },
        }
    }

    /// The first of the `count` complete minutes before this one, if the device counted that many.
    fn back(self, count: u32) -> Option<u32> {
        self.0.checked_sub(count)
    }
}

/// A session of measuring, as far as it has been followed from the first minute read.
///
/// The device counts pulses while it is stopped, and the first minute of a session holds all of them.
/// That first minute may be the one first read, or any before it, so only values covering later minutes can be trusted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Session {
    first_read: DeviceMinute,
}

/// The minutes the one-minute value and the average read in a minute cover, all before it.
const ONE_MINUTE: u32 = 1;
const AVERAGE: u32 = 10;

impl Session {
    #[must_use]
    pub fn first_read_in(minute: DeviceMinute) -> Self {
        Self { first_read: minute }
    }

    /// Whether the one-minute value read in `minute` can be trusted.
    #[must_use]
    pub fn trusts_one_minute(self, minute: DeviceMinute) -> bool {
        self.trusts(minute, ONE_MINUTE)
    }

    /// Whether the ten-minute average read in `minute` can be trusted.
    #[must_use]
    pub fn trusts_average(self, minute: DeviceMinute) -> bool {
        self.trusts(minute, AVERAGE)
    }

    /// Whether every one of the `count` minutes before `minute` began after the first one read.
    fn trusts(self, minute: DeviceMinute, count: u32) -> bool {
        minute.back(count).is_some_and(|first_covered| first_covered > self.first_read.0)
    }
}

#[cfg(test)]
mod tests;
