//! Reading what a device is measuring right now.

use crate::OperationError;
use crate::ports::DeviceTransport;
use crate::query::query;
use bsg_001_domain::protocol::Opcode;
use bsg_001_domain::reading::Reading;

pub async fn read(transport: &mut impl DeviceTransport) -> Result<Reading, OperationError> {
    query(transport, Opcode::QueryReading, Reading::decode, OperationError::InvalidReading).await
}
