//! Reading the device once in each of its minutes, and publishing what can be trusted.

use bsg_001_application::follow::{Followed, Noticed, Tracking, read_in_time, wait_after};
use bsg_001_application::{Clock, DeviceTransport, OperationError, Timer};

use crate::published::publish_minute;
use crate::{Log, Publisher};

/// Read the device once a minute of its own, and publish the values that can be trusted, until a read fails or does not end in time.
pub(crate) async fn follow_device(
    device: &mut impl DeviceTransport,
    tracking: &mut Tracking,
    publisher: &impl Publisher,
    clock: &impl Clock,
    timer: &impl Timer,
    log: &impl Log,
) -> OperationError {
    loop {
        let reading = match read_in_time(device, timer).await {
            Ok(reading) => reading,
            Err(error) => return error,
        };
        match tracking.follow(&reading, clock.now()) {
            Err(error) => return error,
            Ok(Followed::Duplicate) => {}
            Ok(Followed::Fresh { average, one_minute, noticed }) => {
                if let Some(noticed) = noticed {
                    log.log(&describe(noticed));
                }
                publish_minute(publisher, average, one_minute).await;
            }
        }
        timer.wait(wait_after(&reading)).await;
    }
}

fn describe(noticed: Noticed) -> String {
    match noticed {
        Noticed::Missed { minutes: 1 } => "Missed the readings of 1 device minute.".to_owned(),
        Noticed::Missed { minutes } => format!("Missed the readings of {minutes} device minutes."),
        Noticed::NewSession => "The device started a new session.".to_owned(),
    }
}
