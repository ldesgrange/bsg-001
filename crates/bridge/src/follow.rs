//! Reading the device once in each of its minutes, and publishing what can be trusted.

use bsg_001_application::follow::{Followed, Noticed, Tracking};
use bsg_001_application::read::read;
use bsg_001_application::{Attempts, Clock, DeviceTransport, OperationError, TimeLimited, Timer};

use crate::published::Publication;
use crate::{Log, Publisher};

/// Why the bridge stopped following the device.
pub(crate) enum Interruption {
    /// A read failed or did not end in time, so the connection is taken as lost.
    Lost(OperationError),
    /// The device must be put back into measuring without recording.
    OutOfService,
}

/// Read the device once a minute of its own, and publish the values that can be trusted, until a read fails or the device must be put back into service.
pub(crate) async fn follow_device(
    device: &mut TimeLimited<'_, impl DeviceTransport, impl Timer>,
    tracking: &mut Tracking,
    attempts: &mut Attempts,
    publication: &Publication<'_, impl Publisher, impl Log>,
    clock: &impl Clock,
    timer: &impl Timer,
    log: &impl Log,
) -> Interruption {
    loop {
        let reading = match read(device).await {
            Ok(reading) => reading,
            Err(error) => return Interruption::Lost(error),
        };
        let followed = match tracking.follow(&reading, clock.now()) {
            Ok(followed) => followed,
            Err(error) => return Interruption::Lost(error),
        };
        // The device answers again, so the failures, if any, are over.
        attempts.succeeded();
        match &followed {
            Followed::Duplicate => {}
            Followed::Stopped => log.log("The device stopped measuring."),
            Followed::Fresh { average, one_minute, noticed } => {
                if let Some(noticed) = noticed {
                    log.log(&describe(*noticed));
                }
                publication.publish_minute(*average, *one_minute, reading.battery_level()).await;
            }
        }
        if followed.calls_for_service() {
            return Interruption::OutOfService;
        }
        timer.wait(tracking.wait_after(&reading, &followed)).await;
    }
}

fn describe(noticed: Noticed) -> String {
    match noticed {
        Noticed::Missed { minutes } => format!("Missed the readings of {minutes}."),
        Noticed::NewSession => "The device started a new session.".to_owned(),
    }
}
