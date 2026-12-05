//! The MQTT bridge: a client beside the command line, which publishes the readings of one BSG-001 to an MQTT broker.

pub mod adapters;
mod follow;
mod log;
mod published;
mod publisher;
mod startup;

pub use log::Log;
pub use publisher::{InvalidTopic, Publisher, Retention, Topic};

use bsg_001_application::follow::Tracking;
use bsg_001_application::{Attempts, Clock, DeviceConnector, DeviceTransport, Timer};
use bsg_001_domain::DeviceAddress;
use follow::Interruption;

/// Run the bridge until it is stopped, with the device at `address`, the broker it publishes to, the computer's clock, and where it logs.
///
/// The bridge names the device in Gladys after the name it holds, read each time it connects.
/// It puts the device into measuring without recording, which erases the records it holds, then reads it once a minute and publishes its dose rates and its battery level for Gladys.
/// When the device is stopped or starts a new session, the bridge puts it back into measuring without recording.
/// It keeps the connection to the device between reads; when a read fails, it reconnects, waiting longer after each failure, and puts the device back into measuring without recording.
pub async fn run(address: &DeviceAddress, connector: &impl DeviceConnector, publisher: &impl Publisher, clock: &impl Clock, timer: &impl Timer, log: &impl Log) {
    let mut attempts = Attempts::default();
    let mut tracking = Tracking::default();
    let mut publication = published::Publication::new(address, publisher, log);
    loop {
        let (mut device, prepared, label) = startup::prepare_device(address, connector, clock, timer, log, &mut attempts).await;
        publication.name_after(label.as_ref());
        tracking.after(prepared);
        let error = loop {
            match follow::follow_device(&mut device, &mut tracking, &mut attempts, &publication, clock, timer, log).await {
                Interruption::Lost(error) => break error,
                // The bridge does not defer to changes made to the device: it puts it back into service over the same connection.
                Interruption::OutOfService => match startup::put_back_into_service(&mut device, clock, log, &mut attempts).await {
                    Ok(prepared) => tracking.after(prepared),
                    Err(error) => break error,
                },
            }
        };
        // The connection is taken as lost, and a new one is made, so a failure to end this one changes nothing.
        let _ = device.disconnect().await;
        startup::retry_after(&error, &mut attempts, timer, log).await;
    }
}
