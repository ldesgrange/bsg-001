#[path = "support/fakes.rs"]
mod fakes;

use std::ops::ControlFlow;
use std::time::Duration;

use bsg_001::adapters::cli::{Cli, Command, DiscoveryDisplay, NoProgress, TerminalListing, format_device, format_progress, refusal, run, run_with_display, write_result};
use bsg_001_application::{DeviceScanner, PortError};
use bsg_001_domain::{DeviceAddress, DeviceInfo, DeviceName, Rssi};
use clap::Parser;
use fakes::{FakeConnector, FakeDevice, FakeScanner, FixedClock};
use tokio::runtime::Runtime;

fn device(name: Option<&str>, rssi: Option<i16>) -> DeviceInfo {
    DeviceInfo::new(
        DeviceAddress::new("randomized-address").unwrap(),
        name.map(|value| DeviceName::new(value).unwrap()),
        rssi.map(|value| Rssi::new(value).unwrap()),
    )
}

#[test]
fn formats_missing_advertisement_data_with_fallbacks() {
    assert_eq!(format_device(&device(None, None)), "randomized-address\t<unnamed>\tRSSI unavailable");
}

#[test]
fn renders_discovered_devices_as_tab_separated_lines() {
    let scanner = FakeScanner::seeing(vec![device(Some("BLE_Gamma:1234"), Some(-55))]);

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = Runtime::new().unwrap().block_on(run_with_display(
        Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
        &scanner,
        &FakeConnector { device: None, connected_at: None },
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stdout,
        DiscoveryDisplay::Redirected,
        &mut stderr,
        &mut NoProgress,
    ));
    assert!(outcome.success);
    assert_eq!(stdout, b"randomized-address\tBLE_Gamma:1234\t-55 dBm\n");
    assert_eq!(stderr, b"");
}

#[test]
fn reports_when_no_bsg_001_devices_are_found() {
    let scanner = FakeScanner::seeing(vec![device(Some("Other device"), Some(-55))]);

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = Runtime::new().unwrap().block_on(run_with_display(
        Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
        &scanner,
        &FakeConnector { device: None, connected_at: None },
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stdout,
        DiscoveryDisplay::Redirected,
        &mut stderr,
        &mut NoProgress,
    ));
    assert!(outcome.success);
    assert_eq!(stdout, b"");
    assert_eq!(stderr, b"No BSG-001 devices found.\n");
}

#[test]
fn terminal_updates_the_earlier_device_without_overwriting_the_later_one() {
    let first = device(Some("BLE_Gamma:1234"), Some(-70));
    let mut second = device(Some("BLE_Gamma:5678"), Some(-60));
    second.address = DeviceAddress::new("second-address").unwrap();
    let mut updated = first.clone();
    updated.rssi = Some(Rssi::new(-55).unwrap());
    let scanner = FakeScanner::seeing(vec![first, second, updated]);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = Runtime::new().unwrap().block_on(run_with_display(
        Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
        &scanner,
        &FakeConnector { device: None, connected_at: None },
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stdout,
        DiscoveryDisplay::Terminal,
        &mut stderr,
        &mut NoProgress,
    ));
    assert!(outcome.success);
    assert_eq!(
        stdout,
        b"randomized-address\tBLE_Gamma:1234\t-70 dBm\nsecond-address\tBLE_Gamma:5678\t-60 dBm\n\x1b[2A\r\x1b[2Krandomized-address\tBLE_Gamma:1234\t-55 dBm\x1b[2B\r"
    );
}

struct FailingScanner;

impl DeviceScanner for FailingScanner {
    #[allow(clippy::unused_async_trait_impl, reason = "the fake fails immediately")]
    async fn discover(&self, _: Duration, report: &mut impl FnMut(DeviceInfo) -> ControlFlow<()>) -> Result<(), PortError> {
        let _ = report(device(Some("BLE_Gamma:1234"), Some(-55)));
        Err(std::io::Error::other("scan failed").into())
    }
}

#[test]
fn reports_scan_failure_after_a_device_was_printed() {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = Runtime::new().unwrap().block_on(run_with_display(
        Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
        &FailingScanner,
        &FakeConnector { device: None, connected_at: None },
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stdout,
        DiscoveryDisplay::Redirected,
        &mut stderr,
        &mut NoProgress,
    ));
    assert!(!outcome.success);
    assert_eq!(stdout, b"randomized-address\tBLE_Gamma:1234\t-55 dBm\n");
    assert_eq!(stderr, b"Error: scan failed\n");
}

#[test]
fn defaults_the_discover_timeout_to_twenty_seconds() {
    let cli = Cli::try_parse_from(["bsg-001", "discover"]).unwrap();

    assert!(matches!(
        cli.command,
        Command::Discover {
            scan_duration
        } if scan_duration == Duration::from_secs(20)
    ));
}

#[test]
fn rejects_discover_timeouts_below_one_tenth_of_a_second() {
    let result = Cli::try_parse_from(["bsg-001", "discover", "--timeout", "0.09"]);

    assert!(result.is_err());
    let error = result.err().unwrap();
    assert!(error.to_string().contains("at least 0.1 seconds"));
}

#[test]
fn rejects_non_finite_and_oversized_discover_timeouts_without_panicking() {
    for timeout in ["nan", "inf", "1e20"] {
        assert!(Cli::try_parse_from(["bsg-001", "discover", "--timeout", timeout]).is_err(), "{timeout} must be rejected");
    }
}

#[test]
fn escapes_control_characters_in_the_listed_name() {
    assert_eq!(
        format_device(&device(Some("BLE_Gamma:\\\n\r\t\u{0}\u{7f}\u{85}é"), Some(-55))),
        "randomized-address\tBLE_Gamma:\\\\\\n\\r\\t\\x00\\x7f\\x85é\t-55 dBm"
    );
}

#[test]
fn parses_set_name_address_and_name() {
    let cli = Cli::try_parse_from(["bsg-001", "set-name", "--address", "AA:BB:CC:DD:EE:FF", "ABCD"]).unwrap();
    assert!(matches!(cli.command, Command::SetName { device, name } if device.address.as_deref() == Some("AA:BB:CC:DD:EE:FF") && name == "ABCD"));
}

#[test]
fn rejects_invalid_name_before_reaching_the_device() {
    let cli = Cli::try_parse_from(["bsg-001", "set-name", "--address", "AA:BB:CC:DD:EE:FF", "bad!"]).unwrap();
    let device = FakeDevice::storing("AA:BB:CC:DD:EE:FF");
    let connector = FakeConnector {
        device: Some(device.clone()),
        connected_at: None,
    };
    let mut stderr = Vec::new();
    let outcome = Runtime::new().unwrap().block_on(run(
        cli,
        &FakeScanner::seeing(Vec::new()),
        &connector,
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stderr,
        &mut NoProgress,
    ));

    assert!(device.writes().is_empty(), "an invalid name must not reach the device");

    assert!(!outcome.success);
    assert_eq!(outcome.stdout, "");
    assert_eq!(String::from_utf8(stderr).unwrap(), "Error: The name must contain exactly four ASCII letters or digits.\n");
}

/// Stands in for standard output when writing to it fails.
struct Failing(std::io::ErrorKind);

impl std::io::Write for Failing {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(self.0.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn drops_a_result_the_reader_no_longer_wants_but_reports_other_write_failures() {
    assert!(write_result(&mut Failing(std::io::ErrorKind::BrokenPipe), "a result\n").is_ok());
    assert!(write_result(&mut Failing(std::io::ErrorKind::StorageFull), "a result\n").is_err());

    let mut written = Vec::new();
    write_result(&mut written, "a result\n").unwrap();
    assert_eq!(written, b"a result\n");
}

#[test]
fn says_on_macos_only_that_devices_cannot_be_told_apart() {
    let zeros = DeviceAddress::new("00:00:00:00:00:00").unwrap_err();

    assert_eq!(refusal(&zeros, false), "00:00:00:00:00:00 is not the address of a device.");
    assert_eq!(
        refusal(&zeros, true),
        "00:00:00:00:00:00 is not the address of a device. On macOS the tool cannot tell devices apart yet."
    );
    assert_eq!(refusal(&DeviceAddress::new(" ").unwrap_err(), true), "A Bluetooth device address cannot be empty.");
}

#[test]
fn draws_a_progress_bar_that_fills_with_the_records_downloaded() {
    assert_eq!(format_progress(0, 1440), format!("[{}] 0 of 1440 records", " ".repeat(30)));
    assert_eq!(format_progress(720, 1440), format!("[{}{}] 720 of 1440 records", "#".repeat(15), " ".repeat(15)));
    assert_eq!(format_progress(1440, 1440), format!("[{}] 1440 of 1440 records", "#".repeat(30)));
}

#[test]
fn rewrites_a_listed_device_in_place_while_the_cursor_can_reach_it() {
    let mut listing = TerminalListing::default();
    assert_eq!(listing.found("first"), "first\n");
    assert_eq!(listing.found("second"), "second\n");
    assert_eq!(listing.changed(0, "first again"), "\x1b[2A\r\x1b[2Kfirst again\x1b[2B\r");
}

#[test]
fn prints_a_device_again_below_once_a_line_may_wrap() {
    let mut listing = TerminalListing::default();
    let wide = "x".repeat(81);
    listing.found("first");
    assert_eq!(listing.changed(0, &wide), format!("{wide}\n"));
    // The wide line may take two rows, so the cursor can no longer count its way back up.
    assert_eq!(listing.changed(0, "first"), "first\n");
}

#[test]
fn counts_tabs_and_wide_characters_when_deciding_whether_a_line_fits() {
    let mut listing = TerminalListing::default();
    listing.found("first");
    listing.found("second");
    let tabs = format!("{}x", "\t".repeat(10));
    assert_eq!(listing.changed(0, &tabs), format!("{tabs}\n"));
    let mut listing = TerminalListing::default();
    listing.found("first");
    listing.found("second");
    let wide = "é".repeat(41);
    assert_eq!(listing.changed(0, &wide), format!("{wide}\n"));
}

#[test]
fn prints_a_device_again_below_once_it_is_out_of_the_smallest_screen() {
    let mut listing = TerminalListing::default();
    for device in 0..24 {
        listing.found(&format!("device {device}"));
    }
    assert_eq!(listing.changed(1, "device 1 again"), "\x1b[23A\r\x1b[2Kdevice 1 again\x1b[23B\r");
    assert_eq!(listing.changed(0, "device 0 again"), "device 0 again\n");
    // The device is now on the last line, which the cursor can reach.
    assert_eq!(listing.changed(0, "device 0 once more"), "\x1b[1A\r\x1b[2Kdevice 0 once more\x1b[1B\r");
}

struct FullDisk;

impl std::io::Write for FullDisk {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("disk full"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn stops_the_scan_when_the_output_cannot_be_written() {
    let mut other = device(Some("BLE_Gamma:5678"), Some(-60));
    other.address = DeviceAddress::new("other-address").unwrap();
    let scanner = FakeScanner::seeing(vec![device(Some("BLE_Gamma:1234"), Some(-55)), other]);
    let mut stdout = FullDisk;
    let mut stderr = Vec::new();
    let outcome = Runtime::new().unwrap().block_on(run_with_display(
        Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
        &scanner,
        &FakeConnector { device: None, connected_at: None },
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stdout,
        DiscoveryDisplay::Redirected,
        &mut stderr,
        &mut NoProgress,
    ));
    assert!(!outcome.success);
    assert_eq!(stderr, b"Error: disk full\n");
    assert_eq!(scanner.reported.get(), 1);
}
