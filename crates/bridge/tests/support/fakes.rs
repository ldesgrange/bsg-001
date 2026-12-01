//! The fake surroundings of the bridge: Bluetooth with one device, the broker, the clock of the computer, and where the bridge logs.
//!
//! They duplicate some of the command line's fakes, which the bridge cannot import.
#![allow(dead_code, reason = "the fakes stand ready for the examples to come, and each example uses only some of them")]
#![allow(clippy::unused_async_trait_impl, reason = "the fakes answer at once, but implement the ports, whose functions are async")]

use std::cell::{Cell, RefCell};
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use bsg_001_application::{Clock, DeviceConnector, DeviceTransport, PortError, Timer};
use bsg_001_bridge::{Log, Publisher, Topic};
use bsg_001_domain::DeviceAddress;
use bsg_001_domain::logging::ClockTime;
use bsg_001_domain::protocol::Opcode;

/// When every example starts: 2026-01-02 03:04:05 in UTC.
const START_UNIX_SECONDS: u64 = 1_767_323_045;

/// Stands in for the clock of the computer and for time passing: a wait ends only once the harness has moved the clock past it.
///
/// Clones share the time.
#[derive(Clone, Default)]
pub struct FakeClock {
    elapsed: Rc<Cell<Duration>>,
    /// When each wait that has not ended yet is due, from the start.
    due: Rc<RefCell<Vec<Duration>>>,
}

impl FakeClock {
    /// How much fake time has passed since the start.
    pub fn elapsed(&self) -> Duration {
        self.elapsed.get()
    }

    /// Run `task` for `duration` of fake time, moving the clock from one due wait to the next, so that the task never waits for real.
    pub fn run_for(&self, duration: Duration, mut task: Pin<&mut (impl Future + ?Sized)>) {
        let end = self.elapsed.get() + duration;
        let mut context = Context::from_waker(Waker::noop());
        loop {
            self.due.borrow_mut().clear();
            if task.as_mut().poll(&mut context).is_ready() {
                break;
            }
            let next = self.due.borrow().iter().copied().filter(|due| *due <= end).min();
            let Some(next) = next else { break };
            self.elapsed.set(next);
        }
        self.elapsed.set(end);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Option<ClockTime> {
        ClockTime::from_unix_seconds(START_UNIX_SECONDS + self.elapsed.get().as_secs())
    }
}

impl Timer for FakeClock {
    async fn wait(&self, duration: Duration) {
        let due = self.elapsed.get() + duration;
        poll_fn(|_| {
            if self.elapsed.get() >= due {
                Poll::Ready(())
            } else {
                self.due.borrow_mut().push(due);
                Poll::Pending
            }
        })
        .await;
    }
}

/// A message that reached the broker, with the time the clock showed when it was published.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Published {
    pub at: Option<ClockTime>,
    pub topic: Topic,
    pub payload: String,
}

/// Stands in for the broker: it keeps what the bridge publishes, and when, while it can be reached, and refuses it otherwise.
///
/// Clones share what was published.
#[derive(Clone)]
pub struct FakePublisher {
    clock: FakeClock,
    reachable: Rc<Cell<bool>>,
    published: Rc<RefCell<Vec<Published>>>,
}

impl FakePublisher {
    /// A broker that can be reached, which stamps each message with the time `clock` shows.
    pub fn reachable(clock: &FakeClock) -> Self {
        Self {
            clock: clock.clone(),
            reachable: Rc::new(Cell::new(true)),
            published: Rc::default(),
        }
    }

    pub fn set_reachable(&self, reachable: bool) {
        self.reachable.set(reachable);
    }

    /// Each message that reached the broker, in order.
    pub fn published(&self) -> Vec<Published> {
        self.published.borrow().clone()
    }
}

impl Publisher for FakePublisher {
    async fn publish(&self, topic: &Topic, payload: &str) -> Result<(), PortError> {
        if !self.reachable.get() {
            return Err("The broker cannot be reached.".into());
        }
        self.published.borrow_mut().push(Published {
            at: self.clock.now(),
            topic: topic.clone(),
            payload: payload.to_owned(),
        });
        Ok(())
    }
}

/// A command that changes what the device does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Stop,
    Start,
}

/// What the device does, and what the bridge did to it.
#[derive(Default)]
struct DeviceState {
    measuring: bool,
    /// The logging duration in days, zero for measuring without recording.
    days: u8,
    records: u16,
    /// How long after the start of the example the device stays out of reach.
    out_of_reach_for: Duration,
    /// Commands lost on their way to the device, each once.
    lost: Vec<Command>,
    /// Commands the device receives but does not carry out, each once.
    ignored: Vec<Command>,
    /// The commands the device carried out, in order.
    carried_out: Vec<Command>,
}

/// A device that answers the bridge's queries and carries out its commands.
///
/// Clones share the device, as connections to the same device do.
#[derive(Clone)]
pub struct FakeDevice {
    address: DeviceAddress,
    state: Rc<RefCell<DeviceState>>,
}

impl FakeDevice {
    /// A device that measures without recording and holds no records.
    pub fn at(address: &str) -> Self {
        let device = Self {
            address: DeviceAddress::new(address).expect("a valid device address"),
            state: Rc::default(),
        };
        device.set(true, 0, 0);
        device
    }

    pub fn address(&self) -> &DeviceAddress {
        &self.address
    }

    /// Measure or stand stopped, set up for a run of `days`, or for measuring without recording with zero days, holding `records`.
    pub fn set(&self, measuring: bool, days: u8, records: u16) {
        let mut state = self.state.borrow_mut();
        (state.measuring, state.days, state.records) = (measuring, days, records);
    }

    pub fn stay_out_of_reach_for(&self, duration: Duration) {
        self.state.borrow_mut().out_of_reach_for = duration;
    }

    pub fn lose_next(&self, command: Command) {
        self.state.borrow_mut().lost.push(command);
    }

    pub fn ignore_next(&self, command: Command) {
        self.state.borrow_mut().ignored.push(command);
    }

    /// Whether the device measures without recording and holds no records.
    pub fn measures_without_recording_and_holds_nothing(&self) -> bool {
        let state = self.state.borrow();
        state.measuring && state.days == 0 && state.records == 0
    }

    /// The commands the device carried out, in order.
    pub fn carried_out(&self) -> Vec<Command> {
        self.state.borrow().carried_out.clone()
    }

    fn carry_out(&self, command: Command, days: u8) -> Result<(), PortError> {
        let mut state = self.state.borrow_mut();
        if let Some(index) = state.lost.iter().position(|lost| *lost == command) {
            state.lost.remove(index);
            return Err("The command did not reach the device.".into());
        }
        if let Some(index) = state.ignored.iter().position(|ignored| *ignored == command) {
            state.ignored.remove(index);
            return Ok(());
        }
        // Starting erases the records of the previous run, and stopping keeps them.
        state.measuring = command == Command::Start;
        state.days = days;
        if command == Command::Start {
            state.records = 0;
        }
        state.carried_out.push(command);
        Ok(())
    }
}

const START_STOP: u8 = Opcode::StartStop.byte();
const REPLY_LENGTH: usize = 20;

impl DeviceTransport for FakeDevice {
    async fn write(&mut self, message: &[u8]) -> Result<(), PortError> {
        match message {
            [START_STOP, 2, run, days] => self.carry_out(if *run == 1 { Command::Start } else { Command::Stop }, *days),
            // Queries are answered when their reply is awaited, and the clock the device stamps a run with does not matter here.
            _ => Ok(()),
        }
    }

    async fn receive(&mut self, query: Opcode) -> Result<Vec<u8>, PortError> {
        let state = self.state.borrow();
        let [low, high] = state.records.to_le_bytes();
        let content = match query {
            Opcode::QueryReading => vec![u8::from(state.measuring), 0, 0, 12, 18, 5, 0, 5, 0, 198, 0],
            Opcode::QueryLoggingState => vec![state.days, 0, 0, 0, 0, 0, 0, 10, low, high, 0],
            _ => return Err(format!("The fake device does not answer {query:?}.").into()),
        };
        // A reply as the device sends it: the opcode, its usual length byte, the content, and padding.
        let mut reply = vec![query.byte(), 0x0b];
        reply.extend_from_slice(&content);
        reply.resize(REPLY_LENGTH, 0);
        Ok(reply)
    }

    async fn receive_records_packet(&mut self, _more_expected: bool) -> Result<Option<Vec<u8>>, PortError> {
        Err("The fake device does not send records.".into())
    }

    async fn disconnect(&mut self) -> Result<(), PortError> {
        Ok(())
    }
}

/// Stands in for Bluetooth: it connects to the device of the example, if there is one at the address and it is within reach.
///
/// Clones share the attempts to connect.
#[derive(Clone)]
pub struct FakeConnector {
    device: Option<FakeDevice>,
    clock: FakeClock,
    /// When each attempt to connect was made, from the start.
    attempts: Rc<RefCell<Vec<Duration>>>,
}

impl FakeConnector {
    pub fn new(device: Option<FakeDevice>, clock: &FakeClock) -> Self {
        Self {
            device,
            clock: clock.clone(),
            attempts: Rc::default(),
        }
    }

    /// When each attempt to connect was made, from the start.
    pub fn attempts(&self) -> Vec<Duration> {
        self.attempts.borrow().clone()
    }
}

impl DeviceConnector for FakeConnector {
    type Transport = FakeDevice;

    async fn connect(&self, address: &DeviceAddress) -> Result<FakeDevice, PortError> {
        let now = self.clock.elapsed();
        self.attempts.borrow_mut().push(now);
        self.device
            .iter()
            .find(|device| device.address == *address && now >= device.state.borrow().out_of_reach_for)
            .cloned()
            .ok_or_else(|| format!("Device {address} was not found.").into())
    }
}

/// Stands in for where the bridge logs: it keeps every line.
///
/// Clones share the lines.
#[derive(Clone, Default)]
pub struct FakeLog {
    lines: Rc<RefCell<Vec<String>>>,
}

impl FakeLog {
    pub fn lines(&self) -> Vec<String> {
        self.lines.borrow().clone()
    }
}

impl Log for FakeLog {
    fn log(&self, line: &str) {
        self.lines.borrow_mut().push(line.to_owned());
    }
}
