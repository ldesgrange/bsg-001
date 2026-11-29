//! Command-line presentation helpers for BSG-001 operations.

use std::error::Error;
use std::fmt::Write as _;
use std::io::Write as _;
use std::ops::ControlFlow;
use std::time::Duration;

use clap::{Args, Parser, Subcommand};

use bsg_001_application::logging::logging_state;
use bsg_001_application::read::read;
use bsg_001_application::records::records;
use bsg_001_application::run::{start, stop};
use bsg_001_application::set_name::set_name;
use bsg_001_application::{Clock, DeviceConnector, DeviceScanner, DiscoveryEvent, discover_each_device, on_device};
use bsg_001_domain::logging::{ClockTime, LoggingDuration, LoggingState, RecordTime, Run};
use bsg_001_domain::reading::{Pulses, Reading};
use bsg_001_domain::{DeviceAddress, DeviceInfo, DeviceLabel, DeviceValidationError};

#[derive(Parser)]
#[command(name = "bsg-001", version, about = "Tools for the FTLab Wireless Smart Geiger BSG-001.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// List nearby Bluetooth devices without connecting to them.
    Discover {
        #[arg(long = "timeout", default_value = "20.0", value_parser = parse_scan_duration)]
        scan_duration: Duration,
    },
    /// Show how the device at the given address is set up to record, and how many records it holds.
    Logging {
        #[command(flatten)]
        device: DeviceArgs,
    },
    /// Show what the device at the given address is measuring right now.
    Read {
        #[command(flatten)]
        device: DeviceArgs,
    },
    /// Download the records held by the device at the given address, leaving out the first one.
    Records {
        #[command(flatten)]
        device: DeviceArgs,
        /// How to print the records: text or csv; taken from the `BSG_001_FORMAT` environment variable when not given, else text.
        #[arg(long)]
        format: Option<String>,
    },
    /// Permanently rename the device at the given address.
    SetName {
        #[command(flatten)]
        device: DeviceArgs,
        name: String,
    },
    /// Start a run on the device, which erases the records of the previous run.
    Start {
        #[command(flatten)]
        device: DeviceArgs,
        /// How long the run records for, from 1 to 31 days.
        #[arg(long, default_value_t = 10, conflicts_with = "no_logging")]
        days: u8,
        /// Measure until stopped, without recording.
        #[arg(long)]
        no_logging: bool,
    },
    /// Stop the run in progress on the device.
    Stop {
        #[command(flatten)]
        device: DeviceArgs,
    },
}

/// Which device a command operates.
#[derive(Args)]
pub struct DeviceArgs {
    /// The address of the device; taken from the `BSG_001_ADDRESS` environment variable when not given.
    #[arg(long)]
    pub address: Option<String>,
}

pub const ADDRESS_VARIABLE: &str = "BSG_001_ADDRESS";
pub const FORMAT_VARIABLE: &str = "BSG_001_FORMAT";

impl Cli {
    /// Take from the environment what the command line left out.
    #[must_use]
    pub fn with_environment(mut self, variable: impl Fn(&str) -> Option<String>) -> Self {
        // A variable that is set but empty counts as not set.
        let variable = |name: &str| variable(name).filter(|value| !value.is_empty());
        let (device, format) = match &mut self.command {
            Command::Discover { .. } => return self,
            Command::Records { device, format } => (device, Some(format)),
            Command::Logging { device } | Command::Read { device } | Command::SetName { device, .. } | Command::Start { device, .. } | Command::Stop { device } => (device, None),
        };
        device.address = device.address.take().or_else(|| variable(ADDRESS_VARIABLE));
        if let Some(format) = format {
            *format = format.take().or_else(|| variable(FORMAT_VARIABLE));
        }
        self
    }
}

/// How the records are printed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordsFormat {
    Text,
    Csv,
}

impl RecordsFormat {
    fn chosen(format: Option<&str>) -> Result<Self, String> {
        match format {
            None | Some("text") => Ok(Self::Text),
            Some("csv") => Ok(Self::Csv),
            Some(other) => Err(format!("The format must be text or csv, not {other}.")),
        }
    }
}

fn given(device: DeviceArgs) -> Result<DeviceAddress, String> {
    let address = device
        .address
        .ok_or_else(|| format!("No device address was given: pass --address or set {ADDRESS_VARIABLE}."))?;
    DeviceAddress::new(address).map_err(|error| refusal(&error, cfg!(target_os = "macos")))
}

/// Why an address was refused, as the tool says it.
///
/// macOS hides the address of a device, so there zeros are what a user is most likely to have been shown.
#[must_use]
pub fn refusal(error: &DeviceValidationError, on_macos: bool) -> String {
    match error {
        DeviceValidationError::ZeroAddress(_) if on_macos => format!("{error} On macOS the tool cannot tell devices apart yet."),
        _ => error.to_string(),
    }
}

/// Where a long operation shows how far it has got.
pub trait Progress {
    fn show(&mut self, done: u16, total: u16);
    /// Remove what was shown, so that what is printed next starts on a clean line.
    fn clear(&mut self);
}

/// Shows nothing, for when standard error is not a terminal.
pub struct NoProgress;

impl Progress for NoProgress {
    fn show(&mut self, _done: u16, _total: u16) {}

    fn clear(&mut self) {}
}

/// Draws a progress bar on the current line of standard error.
#[derive(Default)]
pub struct TerminalProgress {
    shown: bool,
}

impl Progress for TerminalProgress {
    fn show(&mut self, done: u16, total: u16) {
        self.shown = true;
        let mut stderr = std::io::stderr();
        let _ = write!(stderr, "\r{}", format_progress(done, total));
        let _ = stderr.flush();
    }

    fn clear(&mut self) {
        if std::mem::take(&mut self.shown) {
            let mut stderr = std::io::stderr();
            // Return to the start of the line and erase it.
            let _ = write!(stderr, "\r\x1b[2K");
            let _ = stderr.flush();
        }
    }
}

const PROGRESS_WIDTH: usize = 30;

/// A progress bar such as `[###############               ] 720 of 1440 records`.
#[must_use]
pub fn format_progress(done: u16, total: u16) -> String {
    let filled = usize::from(done) * PROGRESS_WIDTH / usize::from(total.max(1));
    format!("[{:<PROGRESS_WIDTH$}] {done} of {total} records", "#".repeat(filled.min(PROGRESS_WIDTH)))
}

/// What a command has to say: a result, for standard output, or a notice that there is none, for standard error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Printed {
    Result(String),
    Notice(String),
    Streamed,
}

/// What a command printed to standard output, and whether it succeeded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub stdout: String,
    pub success: bool,
}

/// Write a result to standard output.
///
/// A program that stopped reading early, as `head` does, has closed the pipe: what is left is dropped, which is not an error.
pub fn write_result(stdout: &mut impl std::io::Write, result: &str) -> std::io::Result<()> {
    match stdout.write_all(result.as_bytes()).and_then(|()| stdout.flush()) {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

/// Run a parsed command against the supplied ports.
///
/// Warnings and errors are written to `stderr` as they arise, so a warning is visible before the device is contacted.
pub async fn run(
    cli: Cli,
    scanner: &impl DeviceScanner,
    connector: &impl DeviceConnector,
    clock: &impl Clock,
    stderr: &mut impl std::io::Write,
    progress: &mut impl Progress,
) -> Outcome {
    let mut output = Vec::new();
    let mut outcome = run_with_display(cli, scanner, connector, clock, &mut output, DiscoveryDisplay::Redirected, stderr, progress).await;
    if !output.is_empty() {
        outcome.stdout = String::from_utf8(output).expect("discovery output is UTF-8");
    }
    outcome
}

/// How discovery presents changes to previously printed devices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoveryDisplay {
    Terminal,
    Redirected,
}

impl DiscoveryDisplay {
    /// Rewrite lines in place only on a terminal whose `TERM` says it can move the cursor.
    #[must_use]
    pub fn for_output(is_terminal: bool, term: Option<&str>) -> Self {
        match term {
            Some(term) if is_terminal && term != "dumb" => Self::Terminal,
            _ => Self::Redirected,
        }
    }
}

/// The smallest common terminal: a line within these bounds is still on the screen, on a single row.
const SCREEN_COLUMNS: usize = 80;
const SCREEN_ROWS: usize = 24;

/// The discovered devices as listed on a terminal, and the row of each one.
#[derive(Debug, Default)]
pub struct TerminalListing {
    rows_of_devices: Vec<usize>,
    rows: usize,
    any_line_may_wrap: bool,
}

impl TerminalListing {
    /// The text that shows a newly found device, below the others.
    pub fn found(&mut self, line: &str) -> String {
        self.rows_of_devices.push(self.rows);
        self.append(line)
    }

    /// The text that shows the new line of a device already listed.
    ///
    /// The line is rewritten in place while the cursor can reach it; otherwise it is printed again below the others.
    pub fn changed(&mut self, index: usize, line: &str) -> String {
        let up = self.rows - self.rows_of_devices[index];
        if self.any_line_may_wrap || !fits(line) || up >= SCREEN_ROWS {
            self.rows_of_devices[index] = self.rows;
            return self.append(line);
        }
        format!("\x1b[{up}A\r\x1b[2K{line}\x1b[{up}B\r")
    }

    fn append(&mut self, line: &str) -> String {
        self.rows += 1;
        self.any_line_may_wrap |= !fits(line);
        format!("{line}\n")
    }
}

/// Whether a line takes a single row on the smallest common terminal.
fn fits(line: &str) -> bool {
    let mut column = 0;
    for character in line.chars() {
        column = match character {
            // A tab moves to the next multiple of eight columns.
            '\t' => (column / 8 + 1) * 8,
            // A character outside ASCII may take two columns.
            character if !character.is_ascii() => column + 2,
            _ => column + 1,
        };
    }
    column <= SCREEN_COLUMNS
}

/// Run a command, writing discovery results as they arrive.
#[allow(clippy::too_many_arguments, reason = "the display mode belongs with the injected command ports")]
pub async fn run_with_display(
    cli: Cli,
    scanner: &impl DeviceScanner,
    connector: &impl DeviceConnector,
    clock: &impl Clock,
    stdout: &mut impl std::io::Write,
    display: DiscoveryDisplay,
    stderr: &mut impl std::io::Write,
    progress: &mut impl Progress,
) -> Outcome {
    let mut warn = |warning: String| {
        let _ = writeln!(stderr, "Warning: {warning}");
    };
    let result = execute(cli.command, scanner, connector, clock, (stdout, display), &mut warn, progress).await;
    match result {
        Ok(Printed::Streamed) => Outcome {
            stdout: String::new(),
            success: true,
        },
        Ok(Printed::Result(output)) => Outcome {
            stdout: format!("{output}\n"),
            success: true,
        },
        Ok(Printed::Notice(notice)) => {
            let _ = writeln!(stderr, "{notice}");
            Outcome {
                stdout: String::new(),
                success: true,
            }
        }
        Err(error) => {
            let _ = writeln!(stderr, "Error: {}", error.to_string().trim_end());
            Outcome {
                stdout: String::new(),
                success: false,
            }
        }
    }
}

/// Carry out a command, checking what was given before the device is contacted.
async fn execute(
    command: Command,
    scanner: &impl DeviceScanner,
    connector: &impl DeviceConnector,
    clock: &impl Clock,
    output: (&mut impl std::io::Write, DiscoveryDisplay),
    warn: &mut impl FnMut(String),
    progress: &mut impl Progress,
) -> Result<Printed, Box<dyn Error>> {
    Ok(match command {
        Command::Discover { scan_duration } => {
            let (stdout, display) = output;
            let mut listing = TerminalListing::default();
            let mut found = false;
            let mut write_error = None;
            let result = discover_each_device(scanner, scan_duration, &mut |event| {
                let text = match event {
                    DiscoveryEvent::Found(device) => {
                        found = true;
                        listing.found(&format_device(&device))
                    }
                    DiscoveryEvent::Changed { index, device } if display == DiscoveryDisplay::Terminal => listing.changed(index, &format_device(&device)),
                    DiscoveryEvent::Changed { .. } => return ControlFlow::Continue(()),
                };
                match stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()) {
                    Ok(()) => ControlFlow::Continue(()),
                    // The reader stopped reading, as `head` does: there is no one left to show devices to.
                    Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ControlFlow::Break(()),
                    Err(error) => {
                        write_error = Some(error);
                        ControlFlow::Break(())
                    }
                }
            })
            .await;
            if let Some(error) = write_error {
                return Err(error.into());
            }
            result?;
            if found {
                Printed::Streamed
            } else {
                Printed::Notice("No BSG-001 devices found.".to_owned())
            }
        }
        Command::Logging { device } => {
            let state = on_device(connector, &given(device)?, async |device| logging_state(device).await).await?;
            Printed::Result(format_logging_state(&state))
        }
        Command::Read { device } => {
            let reading = on_device(connector, &given(device)?, async |device| read(device).await).await?;
            Printed::Result(format_reading(&reading))
        }
        Command::Records { device, format } => {
            let address = given(device)?;
            let format = RecordsFormat::chosen(format.as_deref())?;
            let run = on_device(connector, &address, async |device| {
                let result = records(device, &mut |done, total| progress.show(done, total)).await;
                progress.clear();
                result
            })
            .await?;
            format_records(&run, format)
        }
        Command::SetName { device, name } => {
            let address = given(device)?;
            let label = DeviceLabel::new(name)?;
            let confirmed = on_device(connector, &address, async |device| set_name(device, &label, warn).await).await?;
            Printed::Result(format!("Confirmed name: {confirmed}. Power-cycle the device to update its advertised name."))
        }
        Command::Start { device, days, no_logging } => {
            let address = given(device)?;
            let duration = if no_logging { Some(LoggingDuration::OFF) } else { LoggingDuration::of_run(days) };
            let duration = duration.ok_or("A run lasts from 1 to 31 days.")?;
            let state = on_device(connector, &address, async |device| start(device, duration, clock, warn).await).await?;
            Printed::Result(format_started(&state))
        }
        Command::Stop { device } => {
            on_device(connector, &given(device)?, async |device| stop(device).await).await?;
            Printed::Result("Stopped measuring.".to_owned())
        }
    })
}

/// What a run that has just started is doing, from the logging state the device reports.
#[must_use]
pub fn format_started(state: &LoggingState) -> String {
    if state.duration == LoggingDuration::OFF {
        return "Started measuring without recording.".to_owned();
    }
    format!(
        "Started a run of {} at {}, recording every {} minutes.",
        state.duration,
        utc(state.started),
        state.interval_minutes
    )
}

/// A time on the device's clock, which the tool sets to UTC, or `unknown` when the clock was not set.
fn utc(time: Option<ClockTime>) -> String {
    time.map_or_else(|| "unknown".to_owned(), |time| format!("{time} UTC"))
}

#[must_use]
pub fn format_logging_state(state: &LoggingState) -> String {
    format!(
        "Logging duration: {}\nRun started: {}\nRecord interval: {} minutes\nRecords: {}",
        state.duration,
        utc(state.started),
        state.interval_minutes,
        state.records
    )
}

/// The records of a run, in the format asked for.
#[must_use]
pub fn format_records(run: &Run, format: RecordsFormat) -> Printed {
    match format {
        RecordsFormat::Text => {
            let lines: Vec<String> = run
                .records()
                .map(|record| match record.recorded_at {
                    RecordTime::Clock(time) => format!("{time} UTC\t{} µSv/h", record.dose_rate),
                    since_start @ RecordTime::SinceStart { .. } => format!("{since_start}\t{} µSv/h", record.dose_rate),
                })
                .collect();
            if lines.is_empty() {
                Printed::Notice("No records.".to_owned())
            } else {
                Printed::Result(lines.join("\n"))
            }
        }
        RecordsFormat::Csv => {
            let lines = run.records().map(|record| {
                let recorded_at = match record.recorded_at {
                    RecordTime::Clock(time) => format!("{}Z", time.iso()),
                    RecordTime::SinceStart { .. } => String::new(),
                };
                format!("{recorded_at},{},{}", record.minutes_from_start, record.dose_rate)
            });
            let header = "recorded_at,minutes_from_start,dose_rate_usv_h".to_owned();
            Printed::Result(std::iter::once(header).chain(lines).collect::<Vec<_>>().join("\n"))
        }
    }
}

#[must_use]
pub fn format_reading(reading: &Reading) -> String {
    // A stopped device reports the dose rates it held when it stopped; they are not shown, so they cannot pass for current ones.
    if !reading.is_measuring() {
        return format!("Status: {}\nLast run: {}\nBattery: {}", reading.status, reading.measuring_time, reading.battery_level());
    }
    format!(
        "Status: {}\nMeasuring time: {}\nAverage dose rate: {} µSv/h\nOne-minute dose rate: {} µSv/h {}\nBattery: {}",
        reading.status,
        reading.measuring_time,
        reading.average,
        reading.one_minute(),
        format_pulses(reading.last_minute),
        reading.battery_level()
    )
}

/// A number of pulses in brackets, such as `(1 pulse)`.
#[must_use]
pub fn format_pulses(pulses: Pulses) -> String {
    format!("({pulses})")
}

/// Show control characters as backslash escapes so a name stays on one line.
#[must_use]
pub fn escape_name(name: &str) -> String {
    let mut escaped = String::with_capacity(name.len());
    for character in name.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(escaped, "\\x{:02x}", u32::from(control));
            }
            other => escaped.push(other),
        }
    }
    escaped
}

#[must_use]
pub fn format_device(device: &DeviceInfo) -> String {
    let name = device.name.as_ref().map_or_else(|| "<unnamed>".to_owned(), |name| escape_name(&name.to_string()));
    let rssi = device.rssi.map_or_else(|| "RSSI unavailable".to_owned(), |value| format!("{value} dBm"));
    format!("{}\t{name}\t{rssi}", device.address)
}

fn parse_scan_duration(value: &str) -> Result<Duration, String> {
    let seconds = value.parse::<f64>().map_err(|_| "timeout must be a number of seconds".to_owned())?;
    if !seconds.is_finite() || seconds < 0.1 {
        return Err("timeout must be at least 0.1 seconds".to_owned());
    }
    Duration::try_from_secs_f64(seconds).map_err(|_| "timeout is too large".to_owned())
}
