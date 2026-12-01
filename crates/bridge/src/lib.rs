//! The MQTT bridge: a client beside the command line, which publishes the readings of one BSG-001 to an MQTT broker.

mod follow;
mod log;
mod published;
mod publisher;
mod startup;

pub use log::Log;
pub use publisher::{InvalidTopic, Publisher, Topic};

use bsg_001_application::follow::Tracking;
use bsg_001_application::run::Prepared;
use bsg_001_application::{Attempts, Clock, DeviceConnector, DeviceTransport, Timer};
use bsg_001_domain::DeviceAddress;

/// Run the bridge until it is stopped, with the device at `address`, the broker it publishes to, the computer's clock, and where it logs.
///
/// The bridge puts the device into measuring without recording, which erases the records it holds, then reads it once a minute and publishes its dose rates.
/// It keeps the connection to the device between reads; when a read fails, it reconnects, waiting longer after each failure, and puts the device back into measuring without recording.
pub async fn run(address: &DeviceAddress, connector: &impl DeviceConnector, publisher: &impl Publisher, clock: &impl Clock, timer: &impl Timer, log: &impl Log) {
    let mut attempts = Attempts::default();
    let mut tracking = Tracking::default();
    loop {
        let (mut device, prepared) = startup::prepare_device(address, connector, clock, timer, log, &mut attempts).await;
        if prepared == Prepared::Started {
            // Starting the device begins a session that holds what it counted while stopped.
            tracking = Tracking::default();
        }
        let error = follow::follow_device(&mut device, &mut tracking, publisher, clock, timer, log).await;
        // The connection is taken as lost, and a new one is made, so a failure to end this one changes nothing.
        let _ = device.disconnect().await;
        startup::retry_after(&error, &mut attempts, timer, log).await;
    }
}
