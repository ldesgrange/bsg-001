//! The MQTT bridge: a client beside the command line, which publishes the readings of one BSG-001 to an MQTT broker.

pub mod adapters;
mod follow;
mod log;
mod published;
mod publisher;
mod startup;
mod stop;

pub use log::Log;
pub use publisher::{InvalidTopic, Publisher, Retention, Topic};

use bsg_001_application::follow::Tracking;
use std::pin::{Pin, pin};

use bsg_001_application::{Attempts, Clock, DeviceConnector, DeviceTransport, OperationError, TimeLimited, Timer, connect_in_time};
use bsg_001_domain::DeviceAddress;
use follow::Interruption;
use stop::unless_stopped;

/// Run the bridge until `stop` ends, with the device at `address`, the broker it publishes to, the computer's clock, and where it logs.
///
/// The bridge names the device in Gladys after the name it holds, read each time it connects.
/// It puts the device into measuring without recording, which erases the records it holds, then reads it once a minute and publishes its dose rates and its battery level for Gladys.
/// When the device is stopped or starts a new session, the bridge puts it back into measuring without recording.
/// It keeps the connection to the device between reads; when a read fails, it reconnects, waiting longer after each failure, and puts the device back into measuring without recording.
/// Once asked to stop, it logs it and disconnects from the device, so the device advertises again, and the broker is left for the caller to disconnect from.
pub async fn run<C: DeviceConnector, W: Timer>(
    address: &DeviceAddress,
    connector: &C,
    publisher: &impl Publisher,
    clock: &impl Clock,
    timer: &W,
    log: &impl Log,
    stop: impl Future<Output = ()>,
) {
    let connected = follow_until_stopped(address, connector, publisher, clock, timer, log, pin!(stop)).await;
    log.log("Stopping.");
    if let Some(mut device) = connected {
        // The bridge ends next, so a failure to disconnect changes nothing; the time limit keeps a silent device from holding it back.
        let _ = device.disconnect().await;
    }
}

/// Follow the device until `stop` ends, and give the connection to it then, if there is one.
///
/// A connection being made when the bridge is asked to stop is dropped as it stands; once made, it is given whatever the bridge was doing over it.
async fn follow_until_stopped<'timer, C: DeviceConnector, W: Timer>(
    address: &DeviceAddress,
    connector: &C,
    publisher: &impl Publisher,
    clock: &impl Clock,
    timer: &'timer W,
    log: &impl Log,
    mut stop: Pin<&mut impl Future<Output = ()>>,
) -> Option<TimeLimited<'timer, C::Transport, W>> {
    let mut attempts = Attempts::default();
    let mut tracking = Tracking::default();
    let mut publication = published::Publication::new(address, publisher, log);
    loop {
        let error = match unless_stopped(stop.as_mut(), connect_in_time(connector, address, timer)).await? {
            Err(error) => OperationError::from(error),
            Ok(mut device) => {
                let error = 'connected: {
                    let prepared = unless_stopped(stop.as_mut(), startup::prepare_device(&mut device, clock, log, &mut attempts)).await;
                    let (prepared, label) = match prepared {
                        None => return Some(device),
                        Some(Ok(prepared)) => prepared,
                        Some(Err(error)) => break 'connected error,
                    };
                    publication.name_after(label.as_ref());
                    tracking.after(prepared);
                    loop {
                        let followed = unless_stopped(
                            stop.as_mut(),
                            follow::follow_device(&mut device, &mut tracking, &mut attempts, &publication, clock, timer, log),
                        )
                        .await;
                        let Some(interruption) = followed else { return Some(device) };
                        match interruption {
                            Interruption::Lost(error) => break 'connected error,
                            // The bridge does not defer to changes made to the device: it puts it back into service over the same connection.
                            Interruption::OutOfService => {
                                let put_back = unless_stopped(stop.as_mut(), startup::put_back_into_service(&mut device, clock, log, &mut attempts)).await;
                                match put_back {
                                    None => return Some(device),
                                    Some(Ok(prepared)) => tracking.after(prepared),
                                    Some(Err(error)) => break 'connected error,
                                }
                            }
                        }
                    }
                };
                // The connection is taken as lost, and a new one is made, so a failure to end this one changes nothing.
                let _ = device.disconnect().await;
                error
            }
        };
        unless_stopped(stop.as_mut(), startup::retry_after(&error, &mut attempts, timer, log)).await?;
    }
}
