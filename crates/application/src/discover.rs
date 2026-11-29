//! BSG-001 discovery use case.

use alloc::vec::Vec;
use core::error::Error;
use core::fmt::{self, Display, Formatter};
use core::time::Duration;

use crate::ports::{DeviceScanner, PortError};
use bsg_001_domain::DeviceInfo;

#[derive(Debug)]
pub enum DiscoveryError {
    InvalidScanDuration,
    Scan(PortError),
}

impl Display for DiscoveryError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScanDuration => formatter.write_str("Scan timeout must be greater than zero."),
            Self::Scan(error) => error.fmt(formatter),
        }
    }
}

impl Error for DiscoveryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidScanDuration => None,
            Self::Scan(error) => Some(error.as_ref()),
        }
    }
}

pub async fn discover_devices(scanner: &impl DeviceScanner, scan_duration: Duration) -> Result<Vec<DeviceInfo>, DiscoveryError> {
    let mut devices = Vec::new();
    discover_each(scanner, scan_duration, &mut |device| devices.push(device)).await?;
    Ok(devices)
}

/// Report each matching device as soon as it is seen.
pub async fn discover_each(scanner: &impl DeviceScanner, scan_duration: Duration, report: &mut impl FnMut(DeviceInfo)) -> Result<(), DiscoveryError> {
    if scan_duration.is_zero() {
        return Err(DiscoveryError::InvalidScanDuration);
    }
    let mut seen = Vec::new();
    scanner
        .discover(scan_duration, &mut |device| {
            if device.is_bsg_001() && !seen.contains(&device.address) {
                seen.push(device.address.clone());
                report(device);
            }
        })
        .await
        .map_err(DiscoveryError::Scan)
}
