//! Asking the device the name it holds.

use crate::OperationError;
use crate::ports::DeviceTransport;
use crate::query::query;
use bsg_001_domain::DeviceLabel;
use bsg_001_domain::protocol::{Opcode, decode_text};
use core::convert::Infallible;

/// The name the device holds, or none when what it holds is not a valid name.
///
/// A reply that is not the reply to the query fails with [`OperationError::InvalidName`].
pub async fn query_name(transport: &mut impl DeviceTransport) -> Result<Option<DeviceLabel>, OperationError> {
    let label = |content: &[u8]| Ok::<_, Infallible>(decode_text(content).ok().and_then(|text| DeviceLabel::new(text).ok()));
    query(transport, Opcode::QueryName, label, OperationError::InvalidName).await
}
