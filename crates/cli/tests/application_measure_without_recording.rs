//! Putting a device into measuring without recording, whatever state it is in, as the bridge does.

#[path = "support/fakes.rs"]
mod fakes;

use bsg_001_application::OperationError;
use bsg_001_application::run::{Prepared, measure_without_recording};
use bsg_001_domain::logging::LoggingDuration;
use fakes::{FakeDevice, FixedClock};

const ADDRESS: &str = "AA:BB:CC:DD:EE:FF";

fn clock() -> FixedClock {
    FixedClock::showing("2026-01-02 03:04:05")
}

/// A device in the state of a logging state, given as the tool shows it, with a reading whose status says whether it measures.
fn device(measuring: bool, logging_state: [&str; 4]) -> FakeDevice {
    let status = if measuring { "measuring" } else { "stopped" };
    let reading = [status, "0 d 00:12:18", "0.05", "0.50 (1 pulse)", "198"].map(str::to_owned);
    FakeDevice::storing(ADDRESS)
        .reporting_reading(&reading)
        .reporting_logging_state(&logging_state.map(str::to_owned))
}

async fn logging_duration(device: &mut FakeDevice) -> LoggingDuration {
    bsg_001_application::logging::logging_state(device).await.unwrap().duration
}

#[tokio::test]
async fn leaves_a_device_already_measuring_without_recording_untouched() {
    let mut device = device(true, ["off", "unknown", "10 minutes", "0"]);
    let prepared = measure_without_recording(&mut device, &clock(), &mut |warning| panic!("{warning}")).await.unwrap();
    assert_eq!(prepared, Prepared::Untouched);
    assert!(device.writes().iter().all(|frame| frame.len() == 1), "only queries were sent");
}

#[tokio::test]
async fn starts_a_stopped_device_without_recording_and_warns_of_the_records_it_erases() {
    let mut device = device(false, ["10 days", "2026-01-01 00:00:00", "10 minutes", "12"]);
    let mut warnings = Vec::new();
    let prepared = measure_without_recording(&mut device, &clock(), &mut |warning| warnings.push(warning)).await.unwrap();
    assert_eq!(prepared, Prepared::Started);
    assert_eq!(logging_duration(&mut device).await, LoggingDuration::OFF);
    assert_eq!(warnings, ["starting a run erases the 12 records the device holds."]);
}

#[tokio::test]
async fn stops_a_recording_run_then_starts_the_device_without_recording() {
    let mut device = device(true, ["10 days", "2026-01-01 00:00:00", "10 minutes", "12"]);
    let prepared = measure_without_recording(&mut device, &clock(), &mut drop).await.unwrap();
    assert_eq!(prepared, Prepared::Started);
    assert_eq!(logging_duration(&mut device).await, LoggingDuration::OFF);
    let commands: Vec<_> = device.writes().into_iter().filter(|frame| frame.first() == Some(&0x10)).collect();
    assert_eq!(commands, [vec![0x10, 2, 0, 10], vec![0x10, 2, 1, 0]], "a stop, then a start without recording");
}

#[tokio::test]
async fn fails_when_the_device_does_not_stop() {
    let mut device = device(true, ["10 days", "2026-01-01 00:00:00", "10 minutes", "12"]).ignoring_start_and_stop();
    let error = measure_without_recording(&mut device, &clock(), &mut drop).await.unwrap_err();
    assert!(matches!(error, OperationError::DidNotStop), "{error:?}");
}

#[tokio::test]
async fn fails_when_the_device_does_not_start() {
    let mut device = device(false, ["off", "unknown", "10 minutes", "0"]).ignoring_start_and_stop();
    let error = measure_without_recording(&mut device, &clock(), &mut drop).await.unwrap_err();
    assert!(matches!(error, OperationError::DidNotStart), "{error:?}");
}
