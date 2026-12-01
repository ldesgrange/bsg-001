//! The MQTT bridge: a client beside the command line, which publishes the readings of one BSG-001 to an MQTT broker.

mod log;
mod publisher;
mod startup;

pub use log::Log;
pub use publisher::{InvalidTopic, Publisher, Topic};

use bsg_001_application::{Clock, DeviceConnector, Timer};
use bsg_001_domain::DeviceAddress;

/// Run the bridge until it is stopped, with the device at `address`, the broker it publishes to, the computer's clock, and where it logs.
///
/// The bridge first puts the device into measuring without recording, which erases the records it holds.
/// It is still being built: for now it then keeps the connection to the device, and does nothing more.
pub async fn run(address: &DeviceAddress, connector: &impl DeviceConnector, _publisher: &impl Publisher, clock: &impl Clock, timer: &impl Timer, log: &impl Log) {
    let _device = startup::prepare_device(address, connector, clock, timer, log).await;
    std::future::pending::<()>().await;
}
