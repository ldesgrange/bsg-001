//! Asking a device how it is set up to record.

use crate::OperationError;
use crate::ports::DeviceTransport;
use crate::query::query;
use alloc::format;
use alloc::string::String;
use bsg_001_domain::logging::{LoggingDuration, LoggingState};
use bsg_001_domain::protocol::Opcode;

pub async fn logging_state(transport: &mut impl DeviceTransport) -> Result<LoggingState, OperationError> {
    query(transport, Opcode::QueryLoggingState, LoggingState::decode, OperationError::InvalidLoggingState).await
}

/// Ask the device how it is set up to record, and tell `warn` when it holds a run longer than any known to work.
pub async fn checked_logging_state(transport: &mut impl DeviceTransport, warn: &mut impl FnMut(String)) -> Result<LoggingState, OperationError> {
    let state = logging_state(transport).await?;
    if state.duration.is_beyond_known_runs() {
        warn(format!(
            "the device holds a logging duration of {}, beyond the {} a run is known to support, which may be an invalid configuration.",
            state.duration,
            LoggingDuration::LONGEST_KNOWN_RUN
        ));
    }
    Ok(state)
}
