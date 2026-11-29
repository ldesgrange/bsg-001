use std::ops::ControlFlow;
use std::time::Duration;

use bsg_001::adapters::bluetooth::BtleplugDeviceScanner;
use bsg_001_application::{DiscoveryEvent, discover_each_device};
use tokio::runtime::Runtime;

#[test]
#[ignore = "requires explicit hardware opt-in"]
fn discovers_a_bsg_001_with_real_bluetooth() {
    let mut devices = Vec::new();
    Runtime::new()
        .expect("the test runtime starts")
        .block_on(discover_each_device(&BtleplugDeviceScanner, Duration::from_secs(20), &mut |event| {
            if let DiscoveryEvent::Found(device) = event {
                devices.push(device);
            }
            ControlFlow::Continue(())
        }))
        .expect("the Bluetooth scan succeeds");
    assert!(!devices.is_empty(), "No BSG-001 was discovered.");
}
