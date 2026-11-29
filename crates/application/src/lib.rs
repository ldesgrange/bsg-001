//! Application use cases and infrastructure ports.
//!
//! The crate does without the standard library, so it cannot reach the clock, threads, files or the network: only computation and allocation.

#![no_std]

extern crate alloc;

mod discover;
mod error;
pub mod logging;
mod ports;
mod query;
pub mod read;
pub mod records;
pub mod run;
mod session;
pub mod set_name;

pub use discover::{DiscoveryError, DiscoveryEvent, discover_each_device};
pub use error::OperationError;
pub use ports::{Clock, DeviceConnector, DeviceScanner, DeviceTransport, PortError};
pub use session::on_device;
