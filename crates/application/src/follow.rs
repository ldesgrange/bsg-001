//! Following a device minute by minute: reading it in time, waiting for its next minute, and telling which values can be trusted.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;
use core::time::Duration;

use bsg_001_domain::logging::ClockTime;
use bsg_001_domain::minute::{DeviceMinute, DeviceMinutes, Session, Succession};
use bsg_001_domain::reading::{DoseRate, Reading};

use crate::OperationError;
use crate::ports::{DeviceTransport, Timer};
use crate::read::read;

/// How long a read may take before the connection is taken as lost: Bluetooth can drop a link without telling.
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// How long after the device's minute begins to read it: its values change by the first second of the minute, and a read takes a second or two.
const MARGIN: Duration = Duration::from_secs(3);

/// Read what the device is measuring, failing when the read does not end in time.
pub async fn read_in_time(transport: &mut impl DeviceTransport, timer: &impl Timer) -> Result<Reading, OperationError> {
    within(timer, READ_TIMEOUT, read(transport)).await
}

/// Run `work`, failing when it does not end within `limit`.
async fn within<T>(timer: &impl Timer, limit: Duration, work: impl Future<Output = Result<T, OperationError>>) -> Result<T, OperationError> {
    let mut work = pin!(work);
    let mut timeout = pin!(timer.wait(limit));
    poll_fn(|context| {
        if let Poll::Ready(result) = work.as_mut().poll(context) {
            Poll::Ready(result)
        } else if timeout.as_mut().poll(context).is_ready() {
            Poll::Ready(Err(OperationError::NoAnswer))
        } else {
            Poll::Pending
        }
    })
    .await
}

/// How long to wait after `reading` before reading the next minute of the device.
///
/// Each wait follows the device's own clock, so the computer's clock cannot drift away from it.
#[must_use]
pub fn wait_after(reading: &Reading) -> Duration {
    reading.measuring_time.until_next_minute() + MARGIN
}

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
