//! Putting the device into measuring without recording when the bridge starts, until it is done.

use bsg_001_application::run::{Prepared, measure_without_recording};
use bsg_001_application::{Backoff, Clock, DeviceConnector, DeviceTransport, OperationError, Timer};
use bsg_001_domain::DeviceAddress;

use crate::Log;

/// Connect to the device and put it into measuring without recording, trying again after each failure, and give the connection once it is done.
///
/// The first failure is logged, not those that follow it, and so is what was done to the device in the end.
pub(crate) async fn prepare_device<C: DeviceConnector>(address: &DeviceAddress, connector: &C, clock: &impl Clock, timer: &impl Timer, log: &impl Log) -> C::Transport {
    let mut backoff = Backoff::default();
    let mut failed = false;
    loop {
        match connect_and_prepare(address, connector, clock, log).await {
            Ok((device, prepared)) => {
                log.log(match prepared {
                    Prepared::Untouched => "The device already measures without recording.",
                    Prepared::Started => "Started measuring without recording.",
                });
                return device;
            }
            Err(error) => {
                if !failed {
                    log.log(&format!("Error: {error} Retrying."));
                    failed = true;
                }
                timer.wait(backoff.after_failure()).await;
            }
        }
    }
}

/// Connect to the device and put it into measuring without recording, disconnecting when that fails.
async fn connect_and_prepare<C: DeviceConnector>(address: &DeviceAddress, connector: &C, clock: &impl Clock, log: &impl Log) -> Result<(C::Transport, Prepared), OperationError> {
    let mut device = connector.connect(address).await?;
    let mut warn = |warning: String| log.log(&format!("Warning: {warning}"));
    match measure_without_recording(&mut device, clock, &mut warn).await {
        Ok(prepared) => Ok((device, prepared)),
        Err(error) => {
            // The next attempt makes a new connection, so a failure to end this one changes nothing.
            let _ = device.disconnect().await;
            Err(error)
        }
    }
}
