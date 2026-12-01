//! The MQTT bridge: a client beside the command line, which publishes the readings of one BSG-001 to an MQTT broker.

mod publisher;

pub use publisher::{InvalidTopic, Publisher, Topic};

use bsg_001_application::{Clock, DeviceConnector, Timer};

/// Run the bridge until it is stopped, with the device it connects to, the broker it publishes to, and the computer's clock.
///
/// The bridge is still being built: for now it does nothing but run.
pub async fn run(_connector: &impl DeviceConnector, _publisher: &impl Publisher, _clock: &impl Clock, _timer: &impl Timer) {
    std::future::pending::<()>().await;
}
