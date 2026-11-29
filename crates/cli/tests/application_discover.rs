#[path = "support/fakes.rs"]
mod fakes;

use std::time::Duration;

use bsg_001_application::{DiscoveryEvent, discover_each_device};
use bsg_001_domain::{DeviceAddress, DeviceInfo, DeviceName, Rssi};
use fakes::FakeScanner;
use tokio::runtime::Runtime;

fn device(name: Option<&str>) -> DeviceInfo {
    DeviceInfo::new(
        DeviceAddress::new("randomized-address").unwrap(),
        name.map(|value| DeviceName::new(value).unwrap()),
        Some(Rssi::new(-55).unwrap()),
    )
}

#[test]
fn returns_only_devices_identified_as_bsg_001() {
    let mut other = device(Some("Other device"));
    other.address = DeviceAddress::new("other-address").unwrap();
    let mut unnamed = device(None);
    unnamed.address = DeviceAddress::new("unnamed-address").unwrap();
    let scanner = FakeScanner::seeing(vec![device(Some("BLE_Gamma:1234")), other, unnamed]);

    let mut result = Vec::new();
    Runtime::new()
        .unwrap()
        .block_on(discover_each_device(&scanner, Duration::from_millis(100), &mut |device| result.push(device)))
        .unwrap();

    assert_eq!(result, vec![DiscoveryEvent::Found(device(Some("BLE_Gamma:1234")))]);
    assert_eq!(scanner.scan_duration.get(), Some(Duration::from_millis(100)));
}

#[test]
fn reports_a_device_when_a_later_advertisement_gives_its_name() {
    let scanner = FakeScanner::seeing(vec![device(None), device(Some("BLE_Gamma:1234")), device(Some("BLE_Gamma:1234"))]);
    let mut result = Vec::new();
    Runtime::new()
        .unwrap()
        .block_on(discover_each_device(&scanner, Duration::from_millis(100), &mut |device| result.push(device)))
        .unwrap();
    assert_eq!(result, vec![DiscoveryEvent::Found(device(Some("BLE_Gamma:1234")))]);
}

#[test]
fn reports_only_changes_to_merged_information_in_original_discovery_order() {
    let first = device(Some("BLE_Gamma:1234"));
    let mut other = first.clone();
    other.address = DeviceAddress::new("other-address").unwrap();
    let mut updated = first.clone();
    updated.rssi = Some(Rssi::new(-70).unwrap());
    let mut missing = updated.clone();
    missing.name = None;
    missing.rssi = None;
    let scanner = FakeScanner::seeing(vec![first.clone(), other.clone(), updated.clone(), updated.clone(), missing]);
    let mut events = Vec::new();
    Runtime::new()
        .unwrap()
        .block_on(discover_each_device(&scanner, Duration::from_secs(1), &mut |event| events.push(event)))
        .unwrap();
    assert_eq!(
        events,
        vec![
            DiscoveryEvent::Found(first),
            DiscoveryEvent::Found(other),
            DiscoveryEvent::Changed { index: 0, device: updated }
        ]
    );
}

#[test]
fn rejects_a_zero_scan_duration() {
    let scanner = FakeScanner::seeing(vec![]);

    assert_eq!(
        Runtime::new()
            .unwrap()
            .block_on(discover_each_device(&scanner, Duration::ZERO, &mut |_| {}))
            .unwrap_err()
            .to_string(),
        "Scan timeout must be greater than zero."
    );
    assert_eq!(scanner.calls.get(), 0);
}
