//! Putting the device into measuring without recording, when the bridge starts and after each reconnection.

use bsg_001_application::name::query_name;
use bsg_001_application::run::{Prepared, measure_without_recording};
use bsg_001_application::{Attempts, Clock, DeviceTransport, OperationError, TimeLimited, Timer};
use bsg_001_domain::DeviceLabel;

use crate::Log;

/// Read the name the device holds and put it into measuring without recording, over a connection already made, and give the name once it is done.
///
/// The name is none when the device holds no valid name.
/// `attempts` may already hold failures, such as the read that lost the connection.
/// The attempts succeed only once the device has been read, so a failure is logged when it first happens or changes, and every other line once until then.
pub(crate) async fn prepare_device(
    device: &mut TimeLimited<'_, impl DeviceTransport, impl Timer>,
    clock: &impl Clock,
    log: &impl Log,
    attempts: &mut Attempts,
) -> Result<(Prepared, Option<DeviceLabel>), OperationError> {
    let label = query_name(device).await?;
    let prepared = put_back_into_service(device, clock, log, attempts).await?;
    if prepared == Prepared::Untouched {
        tell_once("The device already measures without recording.", attempts, log);
    }
    Ok((prepared, label))
}

/// Log a failure when it is worth it, then wait before the next attempt.
pub(crate) async fn retry_after(error: &OperationError, attempts: &mut Attempts, timer: &impl Timer, log: &impl Log) {
    let retry = attempts.failed(error);
    if retry.worth_logging {
        log.log(&format!("Error: {error} Retrying."));
    }
    timer.wait(retry.wait).await;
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
