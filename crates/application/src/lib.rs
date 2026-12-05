//! Application use cases and infrastructure ports.
//!
//! The crate does without the standard library, so it cannot reach the clock, threads, files or the network: only computation and allocation.

#![no_std]

extern crate alloc;

mod discover;
mod error;
pub mod follow;
pub mod logging;
pub mod name;
mod ports;
mod query;
pub mod read;
pub mod records;
mod retry;
pub mod run;
mod session;
pub mod set_name;
mod time_limited;

pub use discover::{DiscoveryError, discover_each_device};
pub use error::OperationError;
pub use ports::{Clock, DeviceConnector, DeviceScanner, DeviceTransport, PortError, Timer};
pub use retry::{Attempts, Retry};
pub use session::on_device;
pub use time_limited::{TimeLimited, connect_in_time};
