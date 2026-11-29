//! The steps that share the world of an example: those that set up its surroundings, and those that run the tool against them.
//!
//! Varar gives each file of step definitions a world of its own, so every step that reads or changes the world is registered in this file.

use bsg_001::adapters::bluetooth::device_info_from_advertisement;
use bsg_001::adapters::cli::{escape_name, write_result};
use bsg_001_domain::DeviceLabel;
use bsg_001_domain::protocol::Opcode;
use varar::{HandlerError, Steps};

use std::cell::{Cell, RefCell};
use std::io::{self, Write};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::time::Duration;

use bsg_001::adapters::cli::{Cli, DiscoveryDisplay, NoProgress, run_with_display};
use bsg_001_application::{DeviceScanner, PortError};
use bsg_001_domain::DeviceInfo;
use clap::Parser;

use crate::fakes::FakeDevice;
use crate::fakes::{FakeConnector, FakeScanner, FixedClock};
use crate::world::{Attempt, NAME_PREFIX, PROMPT, World, block_on, e2e_sensor, frames, from_control_pictures, hardware, real_device, run_tool, skip};

#[derive(Clone, Default)]
struct LiveOutput {
    bytes: Rc<RefCell<Vec<u8>>>,
    flushed: Rc<Cell<bool>>,
}

impl Write for LiveOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushed.set(true);
        Ok(())
    }
}

struct LiveScanner {
    device: DeviceInfo,
    output: LiveOutput,
}

impl DeviceScanner for LiveScanner {
    #[allow(clippy::unused_async_trait_impl, reason = "the controlled fake reports immediately")]
    async fn discover(&self, _duration: Duration, report: &mut impl FnMut(DeviceInfo) -> ControlFlow<()>) -> Result<(), PortError> {
        let _ = report(self.device.clone());
        assert_eq!(
            &*self.output.bytes.borrow(),
            b"AA:BB:CC:DD:EE:01\tBLE_Gamma:1234\t-55 dBm\n",
            "the line is available while the scan is running"
        );
        assert!(self.output.flushed.get(), "the line is flushed while the scan is running");
        let _ = report(self.device.clone());
        Ok(())
    }
}

/// A reader that stops reading after the first line, as `head -n 1` does.
#[derive(Default)]
struct ReaderOfOneLine {
    bytes: Vec<u8>,
}

impl Write for ReaderOfOneLine {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.bytes.contains(&b'\n') {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn signal_session(world: &World, display: DiscoveryDisplay) -> String {
    let scanner = FakeScanner::seeing(world.nearby.clone());
    let connector = FakeConnector { device: None, connected_at: None };
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = block_on(run_with_display(
        Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
        &scanner,
        &connector,
        &FixedClock::showing("2026-01-02 03:04:05"),
        &mut stdout,
        display,
        &mut stderr,
        &mut NoProgress,
    ));
    assert!(outcome.success, "{}", String::from_utf8_lossy(&stderr));
    String::from_utf8(stdout).unwrap()
}

/// Replay the cursor movements and line clears used by discovery.
fn screen(output: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut row = 0_usize;
    let mut column = 0_usize;
    let mut bytes = output.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\x1b' => {
                assert_eq!(bytes.next(), Some(b'['));
                let mut number = 0_usize;
                let command = loop {
                    let byte = bytes.next().expect("complete escape sequence");
                    if byte.is_ascii_digit() {
                        number = number * 10 + usize::from(byte - b'0');
                    } else {
                        break byte;
                    }
                };
                match command {
                    b'A' => row -= number,
                    b'B' => row += number,
                    b'K' => {
                        assert_eq!(number, 2);
                        lines[row].clear();
                    }
                    _ => panic!("unexpected escape command"),
                }
            }
            b'\r' => column = 0,
            b'\n' => {
                row += 1;
                column = 0;
                if row == lines.len() {
                    lines.push(String::new());
                }
            }
            byte => {
                assert!(byte.is_ascii());
                let line = &mut lines[row];
                if column == line.len() {
                    line.push(char::from(byte));
                } else {
                    line.replace_range(column..=column, &char::from(byte).to_string());
                }
                column += 1;
            }
        }
    }
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

pub(crate) fn steps(steps: &mut Steps<World>) {
    nearby_steps(steps);
    device_steps(steps);
    time_steps(steps);
    records_steps(steps);
    discovery_output_steps(steps);
    session_steps(steps);
}

fn is_ordinary_name(name: &str) -> bool {
    name.strip_prefix(NAME_PREFIX).is_some_and(|label| DeviceLabel::new(label).is_ok())
}

/// What is advertising nearby.
fn nearby_steps(steps: &mut Steps<World>) {
    steps.stimulus("One device advertises at -70 dBm, then at -55 dBm, then without a signal strength.", |mut world: World| {
        world.nearby = [-70, -55]
            .into_iter()
            .map(|rssi| device_info_from_advertisement("AA:BB:CC:DD:EE:01", Some("BLE_Gamma:1234".to_owned()), Some(rssi)).unwrap())
            .collect();
        world
            .nearby
            .push(device_info_from_advertisement("AA:BB:CC:DD:EE:01", Some("BLE_Gamma:1234".to_owned()), None).unwrap());
        Ok(world.needing_fake("Controlled advertisements"))
    });
    steps.stimulus("These Bluetooth devices are advertising nearby:", |mut world: World, table: Vec<Vec<String>>| {
        if hardware() {
            // A real device can stand in for the example only when a lone, ordinary BSG-001 is advertising.
            return Ok(match &table[1..] {
                [row] if is_ordinary_name(&row[1]) && row[2].parse::<i16>().is_ok() => World {
                    address: Some(row[0].clone()),
                    listed: Some([row[0].clone(), row[1].clone(), row[2].clone()]),
                    ..world
                },
                _ => world.needing_fake("These surroundings"),
            });
        }
        world.nearby = table
            .iter()
            .skip(1)
            .filter_map(|row| {
                let name = (!row[1].is_empty()).then(|| from_control_pictures(&row[1]));
                let rssi = (!row[2].is_empty()).then(|| row[2].parse().expect("the oath RSSI is a number"));
                // As the real scanner does, leave out a device whose address cannot select it.
                device_info_from_advertisement(&row[0], name, rssi).ok()
            })
            .collect();
        Ok(world)
    });
    steps.stimulus("No Bluetooth device is advertising nearby.", |mut world: World| {
        world.nearby = Vec::new();
        Ok(world.needing_fake("Empty surroundings"))
    });
}

/// The device of the example, and how it answers.
fn device_steps(steps: &mut Steps<World>) {
    steps.stimulus("A device at address {string} stores the name it is sent.", |mut world: World, address: String| {
        world.device = Some(FakeDevice::storing(&address));
        world.address = Some(address);
        // The device answers a query with readings of its own, which a real device cannot match.
        world.shows_device_values = true;
        Ok(world)
    });
    steps.stimulus(
        "A device at address {string} keeps the name {string} whatever it is sent.",
        |mut world: World, address: String, name: String| {
            world.device = Some(FakeDevice::keeping(&address, &name));
            world.address = Some(address);
            Ok(world.needing_fake("A device that keeps its name"))
        },
    );
    steps.stimulus(
        "A device at address {string} reports this reading:",
        |mut world: World, address: String, table: Vec<Vec<String>>| {
            let device = FakeDevice::storing(&address).reporting_reading(&table[1]);
            world.device = Some(device);
            world.address = Some(address);
            world.shows_device_values = true;
            Ok(world)
        },
    );
    steps.stimulus(
        "A device at address {string} reports this logging state:",
        |mut world: World, address: String, table: Vec<Vec<String>>| {
            let device = FakeDevice::storing(&address).reporting_logging_state(&table[1]);
            world.device = Some(device);
            world.address = Some(address);
            world.shows_device_values = true;
            let cell = |column: &str| table[0].iter().position(|header| header == column).map(|index| table[1][index].as_str());
            // A real device knows when its run started as soon as it holds a record.
            if cell("run started") == Some("unknown") && cell("records").is_some_and(|records| records != "0") {
                return Ok(world.needing_fake("Records without a start time"));
            }
            Ok(world)
        },
    );
    steps.stimulus(
        "A device at address {string} answers the logging state query with a reply that is too short.",
        |mut world: World, address: String| {
            let device = FakeDevice::storing(&address).answering(Opcode::QueryLoggingState, vec![0x21, 0x0b, 0x0a, 0x1a]);
            world.device = Some(device);
            world.address = Some(address);
            Ok(world.needing_fake("A reply that is too short"))
        },
    );
    steps.stimulus(
        "A device at address {string} answers the reading query with a reply that is too short.",
        |mut world: World, address: String| {
            let device = FakeDevice::storing(&address).answering(Opcode::QueryReading, vec![0xa0, 0x0b, 0x01, 0x00]);
            world.device = Some(device);
            world.address = Some(address);
            Ok(world.needing_fake("A reply that is too short"))
        },
    );
    steps.stimulus("A device at address {string} is stopped.", |mut world: World, address: String| {
        world.device = Some(FakeDevice::stopped(&address));
        world.address = Some(address);
        Ok(world.needing_fake("A run that is started or stopped"))
    });
    steps.stimulus("A device at address {string} is measuring.", |mut world: World, address: String| {
        world.device = Some(FakeDevice::storing(&address));
        world.address = Some(address);
        Ok(world.needing_fake("A run that is started or stopped"))
    });
    steps.stimulus("The device does not start or stop when told to.", |mut world: World| {
        world.device = world.device.map(FakeDevice::ignoring_start_and_stop);
        Ok(world)
    });
}

/// The time in UTC, and when the connection is made.
fn time_steps(steps: &mut Steps<World>) {
    steps.stimulus("It is {string} in UTC.", |mut world: World, time: String| {
        world.clock = Some(time);
        Ok(world)
    });
    steps.stimulus("The connection to the device is made at {string} in UTC.", |mut world: World, time: String| {
        world.connected_at = Some(time);
        Ok(world.needing_fake("A connection that takes a known time"))
    });
}

/// The records the device holds, and what happens while they are downloaded.
fn records_steps(steps: &mut Steps<World>) {
    steps.stimulus("The device holds these records:", |mut world: World, table: Vec<Vec<String>>| {
        let dose_rates: Vec<String> = table.iter().skip(1).map(|row| row[0].clone()).collect();
        world.device = world.device.map(|device| device.holding_records(&dose_rates));
        Ok(world)
    });
    steps.stimulus(
        "While the tool downloads the records for the first time, the device writes a record of {string}.",
        |mut world: World, dose_rate: String| {
            world.device = world.device.map(|device| device.writing_a_record_during_the_download(&dose_rate));
            Ok(world.needing_fake("A record written during the download"))
        },
    );
    steps.stimulus("The device sends records that never match its checksum.", |mut world: World| {
        world.device = world.device.map(FakeDevice::sending_wrong_records);
        Ok(world.needing_fake("Records that do not match the checksum"))
    });
    steps.stimulus("While the tool downloads the records for the first time, the last packet is lost.", |mut world: World| {
        world.device = world.device.map(|device| device.losing_the_last_packet_of(1));
        Ok(world.needing_fake("A packet lost during the download"))
    });
    steps.stimulus("The last packet of every download is lost.", |mut world: World| {
        world.device = world.device.map(|device| device.losing_the_last_packet_of(usize::MAX));
        Ok(world.needing_fake("A packet lost during the download"))
    });
}

/// Stands in for standard output once the program reading it has stopped.
struct ClosedPipe;

impl std::io::Write for ClosedPipe {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

/// Show the real device under the address, name and signal strength the example gives its device.
fn as_in_the_example(world: &World, output: &str) -> Result<String, HandlerError> {
    let Some([address, name, rssi]) = world.listed.as_ref().filter(|_| hardware()) else {
        return Ok(output.to_owned());
    };
    let (real_address, real_name) = real_device()?;
    Ok(output
        .replace(real_address, address)
        .replace(&escape_name(real_name), name)
        .split_inclusive('\n')
        .map(|line| match line.trim_end_matches('\n').rsplit_once('\t') {
            Some((start, _signal)) => format!("{start}\t{rssi} dBm\n"),
            None => line.to_owned(),
        })
        .collect())
}

/// The status a session shows, when it shows one.
fn status_shown(session: &str) -> Option<&str> {
    session.lines().find_map(|line| line.strip_prefix("Status: "))
}

/// Whether a session shows that the device holds records, when it shows either.
fn records_shown(session: &str) -> Option<bool> {
    let mut lines = session.lines().skip(1);
    let first = lines.next()?;
    if first.starts_with("recorded_at,") {
        return Some(lines.next().is_some());
    }
    if first == "No records." {
        return Some(false);
    }
    if first.contains('\t') && first.ends_with(" µSv/h") {
        return Some(true);
    }
    session.lines().find_map(|line| line.strip_prefix("Records: ")).map(|records| records != "0")
}

/// Why the real device cannot show an example, when the state it is in differs from the state of the example's device.
fn other_state(shown: &str, expected: &str) -> Option<String> {
    if let (Some(real), Some(example)) = (status_shown(shown), status_shown(expected))
        && real != example
    {
        return Some(format!("The real device is {real}, so it cannot show an example of a device that is {example}"));
    }
    match (records_shown(shown), records_shown(expected)) {
        (Some(true), Some(false)) => Some("The real device holds records, so it cannot show an example of a device that shows none".to_owned()),
        (Some(false), Some(true)) => Some("The real device shows no records, so it cannot show an example of a device that holds some".to_owned()),
        _ => None,
    }
}

/// What a session looks like once the values a device reports are set aside: every number, and every word that stands for one.
fn shape(session: &str) -> String {
    let words = session
        .replace("Run started: unknown", "Run started: 0-0-0 0:0:0")
        .replace("Logging duration: off", "Logging duration: 0 days");
    let mut shape = String::new();
    for character in words.chars() {
        match (character.is_ascii_digit(), shape.ends_with('#')) {
            (true, true) => {}
            (true, false) => shape.push('#'),
            (false, _) => shape.push(character),
        }
    }
    let shape = shape
        .replace("# day\n", "# days\n")
        .replace("(# pulse)", "(# pulses)")
        .replace("# d #:#:#\t", "#-#-# #:#:#\t");
    // A device holds any number of records, so the lines of a run of records count as one.
    let mut lines: Vec<&str> = shape.lines().collect();
    lines.dedup();
    lines.join("\n")
}

/// What discovery shows while the scan runs, and how it ends when no one reads it any more.
fn discovery_output_steps(steps: &mut Steps<World>) {
    e2e_sensor(steps, "On a terminal, the screen ends up showing these lines:", |world: World, _expected: String| {
        if hardware() {
            return Err(skip("Controlled advertisements require fake Bluetooth surroundings".to_owned()));
        }
        let mut shown = screen(&signal_session(&world, DiscoveryDisplay::Terminal)).join("\n");
        shown.push('\n');
        Ok(shown)
    });
    e2e_sensor(
        steps,
        "If the reader stops after the first line, the scan ends at the next device it hears.",
        |world: World| {
            if hardware() {
                return Err(skip("A reader that stops requires fake Bluetooth surroundings".to_owned()));
            }
            let scanner = FakeScanner::seeing(world.nearby.clone());
            let mut stdout = ReaderOfOneLine::default();
            let mut stderr = Vec::new();
            let outcome = block_on(run_with_display(
                Cli::try_parse_from(["bsg-001", "discover"]).unwrap(),
                &scanner,
                &FakeConnector { device: None, connected_at: None },
                &FixedClock::showing("2026-01-02 03:04:05"),
                &mut stdout,
                DiscoveryDisplay::Redirected,
                &mut stderr,
                &mut NoProgress,
            ));
            assert!(outcome.success, "{}", String::from_utf8_lossy(&stderr));
            assert_eq!(stdout.bytes, b"AA:BB:CC:DD:EE:01\tBLE_Gamma:1234\t-55 dBm\n");
            assert_eq!(scanner.reported.get(), 2, "the scan ends at the second device");
            Ok(())
        },
    );
    e2e_sensor(steps, "On a terminal, its line ends up showing -55 dBm.", |world: World| {
        if hardware() {
            return Err(skip("Controlled signal changes require fake Bluetooth surroundings".to_owned()));
        }
        let output = signal_session(&world, DiscoveryDisplay::Terminal);
        assert_eq!(screen(&output), vec!["AA:BB:CC:DD:EE:01\tBLE_Gamma:1234\t-55 dBm"]);
        Ok(())
    });
    e2e_sensor(steps, "When output is redirected, the device is listed once with -70 dBm.", |world: World| {
        if hardware() {
            return Err(skip("Controlled signal changes require fake Bluetooth surroundings".to_owned()));
        }
        assert_eq!(signal_session(&world, DiscoveryDisplay::Redirected), "AA:BB:CC:DD:EE:01\tBLE_Gamma:1234\t-70 dBm\n");
        Ok(())
    });
    e2e_sensor(
        steps,
        "The device is printed and flushed before the scan ends, and a repeated advertisement does not print it again.",
        |world: World| {
            if hardware() {
                return Err(skip("The timing and repeated advertisements require fake Bluetooth surroundings".to_owned()));
            }
            let mut output = LiveOutput::default();
            let scanner = LiveScanner {
                device: world.nearby[0].clone(),
                output: output.clone(),
            };
            let cli = Cli::try_parse_from(["bsg-001", "discover"]).unwrap();
            let mut stderr = Vec::new();
            let connector = FakeConnector { device: None, connected_at: None };
            let outcome = block_on(run_with_display(
                cli,
                &scanner,
                &connector,
                &FixedClock::showing("2026-01-02 03:04:05"),
                &mut output,
                DiscoveryDisplay::Redirected,
                &mut stderr,
                &mut NoProgress,
            ));
            assert!(outcome.success);
            assert_eq!(&*output.bytes.borrow(), b"AA:BB:CC:DD:EE:01\tBLE_Gamma:1234\t-55 dBm\n");
            Ok(())
        },
    );
}

/// What the tool shows in a terminal, and what it writes to the device.
fn session_steps(steps: &mut Steps<World>) {
    e2e_sensor(steps, "Here is the terminal session:", |world: World, expected: String| {
        let command = expected.lines().next().unwrap_or_default();
        let arguments = command
            .strip_prefix(PROMPT)
            .ok_or_else(|| HandlerError::new(format!("The session must start with {PROMPT}")))?;
        let session = match run_tool(&world, &arguments.split_whitespace().collect::<Vec<_>>())? {
            Attempt::Ran(session) => session,
            Attempt::NotRun(reason) => return Err(skip(reason)),
        };
        world.last_session.replace(Some(session.clone()));
        let failed = session.stderr.lines().next_back().is_some_and(|line| line.starts_with("Error:"));
        assert_eq!(
            !session.success, failed,
            "a command fails exactly when it ends with an Error: line, but it printed {:?}",
            session.stderr
        );
        assert!(!failed || session.stdout.is_empty(), "a failed command prints no result");
        let shown = format!("{command}\n{}", as_in_the_example(&world, &format!("{}{}", session.stderr, session.stdout))?);
        if hardware() && world.shows_device_values {
            // A real device is in one state at a time, measuring or stopped, with records or without, and only the examples for that state can be reproduced.
            if let Some(reason) = other_state(&shown, &expected) {
                return Err(skip(reason));
            }
            // A real device reports its own values, so only the shape of what is shown is compared.
            if shape(&shown) == shape(&expected) {
                return Ok(expected);
            }
        }
        Ok(shown)
    });
    steps.sensor("Nothing is written to the device.", |world: World| {
        if hardware() {
            return Ok(()); // What a real device receives cannot be observed.
        }
        let device = world.device.expect("the example describes a device");
        assert!(device.writes().is_empty(), "the device received {}", frames(&device));
        Ok(())
    });
    steps.sensor("Nothing is printed on standard output.", |world: World| {
        let session = world.last_session.borrow().clone().expect("the example shows a terminal session first");
        assert_eq!(session.stdout, "", "standard output is empty");
        Ok(())
    });
    steps.sensor("A result written to a program that has stopped reading is dropped without an error.", |_world: World| {
        write_result(&mut ClosedPipe, "a result\n").map_err(|error| HandlerError::new(error.to_string()))
    });
    steps.sensor("Nothing but queries is written to the device.", |world: World| {
        if hardware() {
            return Ok(()); // What a real device receives cannot be observed.
        }
        let device = world.device.expect("the example describes a device");
        assert!(device.writes().iter().all(|frame| frame.len() == 1), "the device received {}", frames(&device));
        Ok(())
    });
}
