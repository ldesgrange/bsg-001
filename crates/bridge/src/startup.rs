//! Putting the device into measuring without recording, when the bridge starts and after each reconnection, until it is done.

use bsg_001_application::run::{Prepared, measure_without_recording};
use bsg_001_application::{Attempts, Clock, DeviceConnector, DeviceTransport, OperationError, TimeLimited, Timer};
use bsg_001_domain::DeviceAddress;

use crate::Log;

/// Connect to the device and put it into measuring without recording, trying again after each failure, and give the connection once it is done.
///
/// Every exchange over the connection has a time limit, so a link that falls silent fails instead of hanging.
/// `attempts` may already hold failures, such as the read that lost the connection.
/// A failure is logged when it first happens or changes, a warning once, and what was done to the device in the end.
pub(crate) async fn prepare_device<'timer, C: DeviceConnector, W: Timer>(
    address: &DeviceAddress,
    connector: &C,
    clock: &impl Clock,
    timer: &'timer W,
    log: &impl Log,
    attempts: &mut Attempts,
) -> (TimeLimited<'timer, C::Transport, W>, Prepared) {
    loop {
        match connect_and_prepare(address, connector, clock, timer, log, attempts).await {
            Ok((device, prepared)) => {
                attempts.succeeded();
                if prepared == Prepared::Untouched {
                    log.log("The device already measures without recording.");
                }
                return (device, prepared);
            }
            Err(error) => retry_after(&error, attempts, timer, log).await,
        }
    }
}

/// Log a failure when it is worth it, then wait before the next attempt.
pub(crate) async fn retry_after(error: &OperationError, attempts: &mut Attempts, timer: &impl Timer, log: &impl Log) {
    let retry = attempts.failed(error);
    if retry.worth_logging {
        log.log(&format!("Error: {error} Retrying."));
    }
    timer.wait(retry.wait).await;
}

/// Connect to the device and put it into measuring without recording, disconnecting when that fails.
async fn connect_and_prepare<'timer, C: DeviceConnector, W: Timer>(
    address: &DeviceAddress,
    connector: &C,
    clock: &impl Clock,
    timer: &'timer W,
    log: &impl Log,
    attempts: &mut Attempts,
) -> Result<(TimeLimited<'timer, C::Transport, W>, Prepared), OperationError> {
    let mut device = TimeLimited::new(connector.connect(address).await?, timer);
    match put_back_into_service(&mut device, clock, log, attempts).await {
        Ok(prepared) => Ok((device, prepared)),
        Err(error) => {
            // The next attempt makes a new connection, so a failure to end this one changes nothing.
            let _ = device.disconnect().await;
            Err(error)
        }
    }
}

/// Put the device into measuring without recording over a connection already made, and log it when it had to be started.
pub(crate) async fn put_back_into_service(
    device: &mut TimeLimited<'_, impl DeviceTransport, impl Timer>,
    clock: &impl Clock,
    log: &impl Log,
    attempts: &mut Attempts,
) -> Result<Prepared, OperationError> {
    let mut warn = |warning: String| {
        if attempts.warned(&warning) {
            log.log(&format!("Warning: {warning}"));
        }
    };
    let prepared = measure_without_recording(device, clock, &mut warn).await?;
    if prepared == Prepared::Started {
        log.log("Started measuring without recording.");
    }
    Ok(prepared)
}
