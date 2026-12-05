//! Putting the device into measuring without recording, when the bridge starts and after each reconnection, until it is done.

use bsg_001_application::name::query_name;
use bsg_001_application::run::{Prepared, measure_without_recording};
use bsg_001_application::{Attempts, Clock, DeviceConnector, DeviceTransport, OperationError, TimeLimited, Timer, connect_in_time};
use bsg_001_domain::{DeviceAddress, DeviceLabel};

use crate::Log;

/// Connect to the device, read the name it holds and put it into measuring without recording, trying again after each failure, and give the connection and the name once it is done.
///
/// The name is none when the device holds no valid name.
/// Every exchange over the connection has a time limit, so a link that falls silent fails instead of hanging.
/// `attempts` may already hold failures, such as the read that lost the connection.
/// The attempts succeed only once the device has been read, so a failure is logged when it first happens or changes, and every other line once until then.
pub(crate) async fn prepare_device<'timer, C: DeviceConnector, W: Timer>(
    address: &DeviceAddress,
    connector: &C,
    clock: &impl Clock,
    timer: &'timer W,
    log: &impl Log,
    attempts: &mut Attempts,
) -> (TimeLimited<'timer, C::Transport, W>, Prepared, Option<DeviceLabel>) {
    loop {
        match connect_and_prepare(address, connector, clock, timer, log, attempts).await {
            Ok((device, prepared, label)) => {
                if prepared == Prepared::Untouched {
                    tell_once("The device already measures without recording.", attempts, log);
                }
                return (device, prepared, label);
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

/// Connect to the device, read its name and put it into measuring without recording, disconnecting when that fails.
async fn connect_and_prepare<'timer, C: DeviceConnector, W: Timer>(
    address: &DeviceAddress,
    connector: &C,
    clock: &impl Clock,
    timer: &'timer W,
    log: &impl Log,
    attempts: &mut Attempts,
) -> Result<(TimeLimited<'timer, C::Transport, W>, Prepared, Option<DeviceLabel>), OperationError> {
    let mut device = connect_in_time(connector, address, timer).await?;
    let prepared = async {
        let label = query_name(&mut device).await?;
        Ok((put_back_into_service(&mut device, clock, log, attempts).await?, label))
    };
    match prepared.await {
        Ok((prepared, label)) => Ok((device, prepared, label)),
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
    let mut warn = |warning: String| tell_once(&format!("Warning: {warning}"), attempts, log);
    let prepared = measure_without_recording(device, clock, &mut warn).await?;
    if prepared == Prepared::Started {
        tell_once("Started measuring without recording.", attempts, log);
    }
    Ok(prepared)
}

/// Log `line` unless it was already logged since the attempts last succeeded.
fn tell_once(line: &str, attempts: &mut Attempts, log: &impl Log) {
    if attempts.first_time(line) {
        log.log(line);
    }
}
