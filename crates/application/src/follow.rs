//! Following a device minute by minute: waiting for its next minute, and telling which values can be trusted.

use core::time::Duration;

use bsg_001_domain::logging::ClockTime;
use bsg_001_domain::minute::{DeviceMinute, DeviceMinutes, Session, Succession};
use bsg_001_domain::reading::{DoseRate, Reading};

use crate::OperationError;
use crate::run::Prepared;

/// How long after the device's minute begins to read it: its values change by the first second of the minute, and a read takes a second or two.
const MARGIN: Duration = Duration::from_secs(3);

/// How long to wait before reading the device again after a duplicate: the duplicate may be a reply left over from an earlier read, with the reply awaited right behind it.
const READ_AGAIN: Duration = Duration::from_secs(5);

/// The minute last used, and the session it belongs to.
#[derive(Debug)]
struct Last {
    minute: DeviceMinute,
    /// What the computer's clock showed when it was read.
    read_at: Option<ClockTime>,
    session: Session,
}

/// Follows the minutes of the device from one reading to the next.
///
/// A new tracking follows a session it knows nothing of, as after the device was started.
#[derive(Debug, Default)]
pub struct Tracking {
    last: Option<Last>,
    /// Whether the last wait was to read again after a duplicate.
    reading_again: bool,
}

/// What one reading brings, once compared with those before it.
#[derive(Debug, Eq, PartialEq)]
pub enum Followed {
    /// A minute already used, which is discarded.
    Duplicate,
    /// The device is stopped, so it has nothing to tell.
    Stopped,
    /// A minute not used before, with the values that can be trusted, and what was noticed on the way.
    Fresh {
        average: Option<DoseRate>,
        one_minute: Option<DoseRate>,
        noticed: Option<Noticed>,
    },
}

/// Something about the minutes before a reading, worth telling.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Noticed {
    /// Minutes were not read, and their values are lost.
    Missed { minutes: DeviceMinutes },
    /// The device started a new session since the last reading.
    NewSession,
}

impl Followed {
    /// Whether the device must be put back into measuring without recording: it is stopped, or it started a new session, which may record.
    ///
    /// The values of the first minute read of a new session are not trusted, so checking it loses nothing.
    #[must_use]
    pub fn calls_for_service(&self) -> bool {
        matches!(
            self,
            Self::Stopped
                | Self::Fresh {
                    noticed: Some(Noticed::NewSession),
                    ..
                }
        )
    }
}

impl Tracking {
    /// Follow on from putting the device into measuring without recording: starting it begins a session that holds what it counted while stopped, so it is followed from scratch.
    pub fn after(&mut self, prepared: Prepared) {
        if prepared == Prepared::Started {
            *self = Self::default();
        }
    }

    /// How long to wait after `reading`, which `followed` tells about, before reading the device again.
    ///
    /// After a duplicate, the device is read again 5 seconds later, once.
    /// Otherwise, and after a second duplicate in a row, the wait lasts until 3 seconds into the device's next minute.
    /// Each such wait follows the device's own clock, so the computer's clock cannot drift away from it.
    pub fn wait_after(&mut self, reading: &Reading, followed: &Followed) -> Duration {
        self.reading_again = *followed == Followed::Duplicate && !self.reading_again;
        if self.reading_again {
            READ_AGAIN
        } else {
            reading.measuring_time.until_next_minute() + MARGIN
        }
    }

    /// Follow the device to `reading`, read when the computer's clock showed `now`.
    pub fn follow(&mut self, reading: &Reading, now: Option<ClockTime>) -> Result<Followed, OperationError> {
        if !reading.is_measuring() {
            return Ok(Followed::Stopped);
        }
        let minute = DeviceMinute::of(reading.measuring_time).ok_or(OperationError::InvalidReading)?;
        let (session, noticed) = match &self.last {
            None => (Session::first_read_in(minute), None),
            Some(last) => match minute.after(last.minute, now.zip(last.read_at).map(|(now, then)| now.since(then))) {
                Succession::Same => return Ok(Followed::Duplicate),
                Succession::Next => (last.session, None),
                Succession::Later { skipped } => (last.session, Some(Noticed::Missed { minutes: skipped })),
                Succession::NewSession => (Session::first_read_in(minute), Some(Noticed::NewSession)),
            },
        };
        self.last = Some(Last { minute, read_at: now, session });
        Ok(Followed::Fresh {
            average: session.trusts_average(minute).then_some(reading.average),
            one_minute: session.trusts_one_minute(minute).then(|| reading.one_minute()),
            noticed,
        })
    }
}

#[cfg(test)]
mod tests;
