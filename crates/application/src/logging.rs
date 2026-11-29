//! Asking a device how it is set up to record.

use crate::OperationError;
use crate::ports::DeviceTransport;
use crate::query::query;
use bsg_001_domain::logging::LoggingState;
use bsg_001_domain::protocol::Opcode;

pub async fn logging_state(transport: &mut impl DeviceTransport) -> Result<LoggingState, OperationError> {
    query(transport, Opcode::QueryLoggingState, LoggingState::decode, OperationError::InvalidLoggingState).await
}
