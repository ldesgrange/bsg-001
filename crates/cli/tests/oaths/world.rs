//! The world of an example, and how the tool is run against it: the fakes by default, or a real BSG-001 on hardware.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use bsg_001::adapters::bluetooth::BtleplugDeviceScanner;
use bsg_001::adapters::cli::{Cli, NoProgress, run};
use bsg_001::adapters::device_bluetooth::BluetoothConnector;
use bsg_001::adapters::system_clock::SystemClock;
use bsg_001_application::{Clock, DeviceConnector, DeviceScanner, DiscoveryEvent, discover_each_device};
use bsg_001_domain::{DeviceInfo, DeviceLabel};
use clap::Parser;
use tokio::runtime::Builder;
use varar::{HandlerError, IntoSensor, Steps};

use crate::fakes::{FakeConnector, FakeDevice, FakeScanner, FixedClock};

pub(crate) const PROMPT: &str = "$ ";
pub(crate) const COMMAND: &str = "bsg-001";
/// The time in UTC unless an example says otherwise.
pub(crate) const CLOCK: &str = "2026-01-02 03:04:05";
pub(crate) const ADDRESS: &str = "AA:BB:CC:DD:EE:FF";
pub(crate) const NAME_PREFIX: &str = "BLE_Gamma:";

pub(crate) fn hardware() -> bool {
    std::env::var("BSG001_E2E_REAL").is_ok_and(|value| value == "1")
}

pub(crate) type Row = BTreeMap<String, String>;

thread_local! {
    /// Why the example running on this thread was skipped, when it was.
    pub(crate) static SKIPPED: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The expressions of the steps that run the command, which make an example end-to-end.
    pub(crate) static E2E_STEPS: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Register a sensor that runs the command, so that the examples using it are reported as end-to-end.
#[track_caller]
pub(crate) fn e2e_sensor<Args>(steps: &mut Steps<World>, expression: &str, handler: impl IntoSensor<World, Args>) {
    E2E_STEPS.with_borrow_mut(|e2e| e2e.insert(expression.to_owned()));
    steps.sensor(expression, handler);
}

/// The fake Bluetooth surroundings an example describes.
#[derive(Clone, Default)]
pub(crate) struct World {
    pub(crate) nearby: Vec<DeviceInfo>,
    pub(crate) device: Option<FakeDevice>,
    /// The address the example gives its device, for which the real device stands in on hardware.
    pub(crate) address: Option<String>,
    /// The address, name and signal strength under which the example lists its device.
    pub(crate) listed: Option<[String; 3]>,
    /// Whether the example shows values a device reports, for which those of the real device stand in on hardware.
    pub(crate) shows_device_values: bool,
    /// Why a real device cannot reproduce the example, when it cannot.
    pub(crate) needs_fake: Option<String>,
    /// The time in UTC, when the example says so.
    pub(crate) clock: Option<String>,
    /// The time in UTC once the connection to the device is made, when the example says that connecting takes time.
    pub(crate) connected_at: Option<String>,
    /// The last terminal session of the example, shared so that a later step can look at it.
    pub(crate) last_session: Rc<RefCell<Option<Session>>>,
}

impl World {
    /// Mark an example that a real device cannot reproduce.
    pub(crate) fn needing_fake(mut self, what: &str) -> Self {
        if hardware() {
            self.needs_fake = Some(format!("{what} can only be reproduced by a fake device"));
        }
        self
    }
}

/// What running the tool produced.
#[derive(Clone)]
pub(crate) struct Session {
    pub(crate) stdout: String,
    pub(crate) stderr: String,
    pub(crate) success: bool,
}

/// The outcome of asking for the tool to be run: a session, or the reason it was not run on hardware.
pub(crate) enum Attempt {
    Ran(Session),
    NotRun(String),
}

/// Run a future to completion on the current thread: an example needs no worker threads of its own, and the examples already run in parallel.
pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
    Builder::new_current_thread().enable_all().build().expect("the test runtime starts").block_on(future)
}

/// Read a command line such as `BSG_001_ADDRESS=AA:BB:CC:DD:EE:FF bsg-001 read`, as a shell would.
fn parse(command_line: &[&str]) -> Result<Cli, HandlerError> {
    let variables = command_line.iter().take_while(|word| **word != COMMAND).count();
    let (environment, arguments) = command_line.split_at(variables);
    if arguments.is_empty() {
        return Err(HandlerError::new(format!("The session must run {COMMAND}")));
    }
    let variable = |name: &str| {
        environment
            .iter()
            .find_map(|word| word.split_once('=').filter(|(variable, _)| *variable == name).map(|(_, value)| value.to_owned()))
    };
    let cli = Cli::try_parse_from(arguments.iter().copied()).map_err(|error| HandlerError::new(error.to_string()))?;
    Ok(cli.with_environment(variable))
}

fn session(cli: Cli, scanner: &impl DeviceScanner, connector: &impl DeviceConnector, clock: &impl Clock) -> Session {
    let mut stderr = Vec::new();
    let outcome = block_on(run(cli, scanner, connector, clock, &mut stderr, &mut NoProgress));
    Session {
        stdout: outcome.stdout,
        stderr: String::from_utf8(stderr).expect("standard error is UTF-8"),
        success: outcome.success,
    }
}

/// The address and advertised name of the real BSG-001 the examples run against.
///
/// Only a successful scan is remembered, so one missed scan does not fail every later example.
pub(crate) fn real_device() -> Result<&'static (String, String), HandlerError> {
    static DEVICE: OnceLock<(String, String)> = OnceLock::new();
    if let Some(device) = DEVICE.get() {
        return Ok(device);
    }
    let mut devices = Vec::new();
    block_on(discover_each_device(&BtleplugDeviceScanner, Duration::from_secs(20), &mut |event| {
        if let DiscoveryEvent::Found(device) = event {
            devices.push(device);
        }
        ControlFlow::Continue(())
    }))
    .map_err(|error| HandlerError::new(error.to_string()))?;
    let device = devices.first().ok_or_else(|| HandlerError::new("No BSG-001 was discovered nearby."))?;
    Ok(DEVICE.get_or_init(|| (device.address.to_string(), device.name.as_ref().map_or_else(String::new, ToString::to_string))))
}

/// Run the tool against the real device, which stands in for the device of the example.
fn run_on_hardware(world: &World, arguments: &[&str]) -> Result<Attempt, HandlerError> {
    let (address, advertised) = real_device()?;
    // The real address stands in for the address of the example, in an argument or in an environment variable.
    let arguments: Vec<String> = arguments
        .iter()
        .map(|argument| {
            world
                .address
                .as_deref()
                .map_or_else(|| (*argument).to_owned(), |example| argument.replace(example, address))
        })
        .collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let renames = matches!(arguments.as_slice(), [COMMAND, "set-name", "--address", _, name] if DeviceLabel::new(*name).is_ok());
    if !renames {
        return Ok(Attempt::Ran(session(parse(&arguments)?, &BtleplugDeviceScanner, &BluetoothConnector, &SystemClock)));
    }
    // The advertised label is the name the device had when it was switched on, which is what is put back.
    let original = advertised.strip_prefix(NAME_PREFIX).unwrap_or_default();
    if DeviceLabel::new(original).is_err() {
        return Err(HandlerError::new(
            "The advertised label of the real device is not a valid name, so it could not be put back.",
        ));
    }
    let ran = session(parse(&arguments)?, &BtleplugDeviceScanner, &BluetoothConnector, &SystemClock);
    let restored = session(
        parse(&[COMMAND, "set-name", "--address", address, original])?,
        &BtleplugDeviceScanner,
        &BluetoothConnector,
        &SystemClock,
    );
    assert!(restored.success, "THE REAL DEVICE WAS LEFT RENAMED: putting its name back failed with {}", restored.stderr);
    Ok(Attempt::Ran(ran))
}

/// Run the tool against the Bluetooth surroundings of the example.
pub(crate) fn run_tool(world: &World, arguments: &[&str]) -> Result<Attempt, HandlerError> {
    if let Some(reason) = &world.needs_fake {
        return Ok(Attempt::NotRun(reason.clone()));
    }
    if hardware() {
        return run_on_hardware(world, arguments);
    }
    let scanner = FakeScanner::seeing(world.nearby.clone());
    let clock = FixedClock::showing(world.clock.as_deref().unwrap_or(CLOCK));
    let connector = FakeConnector {
        device: world.device.clone(),
        connected_at: world.connected_at.as_deref().map(|time| (clock.clone(), FixedClock::showing(time).time())),
    };
    Ok(Attempt::Ran(session(parse(arguments)?, &scanner, &connector, &clock)))
}

/// Stop an example that a real device cannot reproduce, so that it is reported as ignored.
pub(crate) fn skip(reason: String) -> HandlerError {
    let error = HandlerError::new(format!("Skipped: {reason}"));
    SKIPPED.set(Some(reason));
    error
}

/// Turn Unicode control pictures such as ␊ into the characters they depict.
pub(crate) fn from_control_pictures(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\u{2400}'..='\u{2420}' => char::from_u32(character as u32 - 0x2400).expect("a control character"),
            '\u{2421}' => '\u{7f}',
            other => other,
        })
        .collect()
}

/// The frames written to a device, in order.
pub(crate) fn frames(device: &FakeDevice) -> String {
    device.writes().iter().map(|frame| to_hex(frame)).collect::<Vec<_>>().join(", ")
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ")
}

pub(crate) fn row_with(column: &str, value: impl Into<String>) -> Row {
    BTreeMap::from([(column.to_owned(), value.into())])
}
