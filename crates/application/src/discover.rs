//! BSG-001 discovery use case.

use alloc::vec::Vec;
use core::error::Error;
use core::fmt::{self, Display, Formatter};
use core::ops::ControlFlow;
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

/// A newly found device or an update to a previously reported device.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DiscoveryEvent {
    Found(DeviceInfo),
    Changed { index: usize, device: DeviceInfo },
}

/// Report each matching device as soon as it is seen and whenever its known details change.
/// The scan ends early when `report` asks it to stop.
pub async fn discover_each_device(scanner: &impl DeviceScanner, scan_duration: Duration, report: &mut impl FnMut(DiscoveryEvent) -> ControlFlow<()>) -> Result<(), DiscoveryError> {
    if scan_duration.is_zero() {
        return Err(DiscoveryError::InvalidScanDuration);
    }
    let mut seen: Vec<DeviceInfo> = Vec::new();
    scanner
        .discover(scan_duration, &mut |device| {
            if let Some(index) = seen.iter().position(|known| known.address == device.address) {
                let updated = seen[index].updated_by(&device);
                if updated == seen[index] {
                    return ControlFlow::Continue(());
                }
                seen[index] = updated.clone();
                report(DiscoveryEvent::Changed { index, device: updated })
            } else if device.is_bsg_001() {
                seen.push(device.clone());
                report(DiscoveryEvent::Found(device))
            } else {
                ControlFlow::Continue(())
            }
        })
        .await
        .map_err(DiscoveryError::Scan)
}
