//! Starting and stopping a run.

use crate::OperationError;
use crate::logging::{checked_logging_state, logging_state};
use crate::ports::{Clock, DeviceTransport};
use crate::read::read;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use bsg_001_domain::logging::{LoggingDuration, LoggingState};
use bsg_001_domain::protocol::{Opcode, command_frame};

const START: u8 = 1;
const STOP: u8 = 0;

/// Start a run of the given duration, and give the logging state the device then reports.
///
/// The device's clock is set first, because the device stamps the start of the run with it.
/// The time is read from `clock` just before it is sent, so that reaching the device does not make the stamp early.
/// `warn` is told, before the run starts, about the records that starting erases.
pub async fn start(transport: &mut impl DeviceTransport, duration: LoggingDuration, clock: &impl Clock, warn: &mut impl FnMut(String)) -> Result<LoggingState, OperationError> {
    if read(transport).await?.is_measuring() {
        return Err(OperationError::AlreadyMeasuring);
    }
    match logging_state(transport).await?.records {
        0 => {}
        1 => warn("starting a run erases the 1 record the device holds.".to_owned()),
        records => warn(format!("starting a run erases the {records} records the device holds.")),
    }
    let now = clock.now().ok_or(OperationError::ClockOutOfRange)?;
    transport.write(&command_frame(Opcode::SetClock, &now.bytes())).await?;
    transport.write(&command_frame(Opcode::StartStop, &[START, duration.days()])).await?;
    let measuring = read(transport).await?.is_measuring();
    let state = logging_state(transport).await?;
    if measuring && state.duration == duration {
        Ok(state)
    } else {
        Err(OperationError::DidNotStart)
    }
}

/// Stop the run in progress.
///
/// `warn` is told when the device holds a run longer than any known to work, which is stopped all the same.
pub async fn stop(transport: &mut impl DeviceTransport, warn: &mut impl FnMut(String)) -> Result<(), OperationError> {
    if !read(transport).await?.is_measuring() {
        return Err(OperationError::AlreadyStopped);
    }
    // The logging duration the device already has is sent back, so that stopping leaves it as it is, however long it is.
    let duration = checked_logging_state(transport, warn).await?.duration;
    transport.write(&command_frame(Opcode::StartStop, &[STOP, duration.days()])).await?;
    if read(transport).await?.is_measuring() {
        Err(OperationError::DidNotStop)
    } else {
        Ok(())
    }
}

/// What putting a device into measuring without recording took.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Prepared {
    /// The device already measured without recording, and was left as it was.
    Untouched,
    /// The device was started without recording, after its run was stopped if it was recording.
    Started,
}

/// Put the device into measuring without recording, whatever state it is in, and confirm it from the state it then reports.
///
/// A run that records is stopped first, and starting erases the records the device holds, which `warn` is told about.
pub async fn measure_without_recording(transport: &mut impl DeviceTransport, clock: &impl Clock, warn: &mut impl FnMut(String)) -> Result<Prepared, OperationError> {
    let measuring = read(transport).await?.is_measuring();
    if measuring && logging_state(transport).await?.duration == LoggingDuration::OFF {
        return Ok(Prepared::Untouched);
    }
    if measuring {
        stop(transport, warn).await?;
    }
    start(transport, LoggingDuration::OFF, clock, warn).await?;
    Ok(Prepared::Started)
}
