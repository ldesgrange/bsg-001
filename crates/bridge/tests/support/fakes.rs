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
use bsg_001_bridge::{Log, Publisher, Retention, Topic};
use bsg_001_domain::DeviceAddress;
use bsg_001_domain::logging::ClockTime;
use bsg_001_domain::protocol::{Opcode, encode_text};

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

impl FakeClock {
    /// End once the clock has reached `at` from the start.
    pub async fn reach(&self, at: Duration) {
        poll_fn(|_| {
            if self.elapsed.get() >= at {
                Poll::Ready(())
            } else {
                self.due.borrow_mut().push(at);
                Poll::Pending
            }
        })
        .await;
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

/// A message that reached the broker, with the time the clock showed when it was published, and how long after the start that was.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Published {
    pub at: Option<ClockTime>,
    pub elapsed: Duration,
    pub topic: Topic,
    pub payload: String,
    pub retention: Retention,
}

/// Stands in for the broker: it keeps what the bridge publishes, and when, while it can be reached, and refuses it otherwise.
///
/// Clones share what was published.
#[derive(Clone)]
pub struct FakePublisher {
    clock: FakeClock,
    /// When the broker cannot be reached.
    out_of_reach: Rc<RefCell<Vec<Stretch>>>,
    published: Rc<RefCell<Vec<Published>>>,
}

impl FakePublisher {
    /// A broker that can be reached, which stamps each message with the time `clock` shows.
    pub fn reachable(clock: &FakeClock) -> Self {
        Self {
            clock: clock.clone(),
            out_of_reach: Rc::default(),
            published: Rc::default(),
        }
    }

    pub fn stay_out_of_reach(&self, from: Duration, until: Duration) {
        self.out_of_reach.borrow_mut().push((from, until));
    }

    /// Each message that reached the broker, in order.
    pub fn published(&self) -> Vec<Published> {
        self.published.borrow().clone()
    }
}

impl Publisher for FakePublisher {
    async fn publish(&self, topic: &Topic, payload: &str, retention: Retention) -> Result<(), PortError> {
        if within(&self.out_of_reach.borrow(), self.clock.elapsed()) {
            return Err("The broker cannot be reached.".into());
        }
        self.published.borrow_mut().push(Published {
            at: self.clock.now(),
            elapsed: self.clock.elapsed(),
            topic: topic.clone(),
            payload: payload.to_owned(),
            retention,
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

/// Something that happens to the device at a given time, without the bridge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    /// The device is stopped and started again at once, so its measuring time restarts.
    Restart,
    Stop,
}

/// A stretch of time, from the start of the example.
type Stretch = (Duration, Duration);

/// What the device does, and what the bridge did to it.
#[derive(Default)]
struct DeviceState {
    measuring: bool,
    /// The logging duration in days, zero for measuring without recording.
    days: u8,
    records: u16,
    /// When the measuring time of the session was zero, in seconds from the start of the example.
    session_began: i64,
    /// The pulses the sensor counts in each minute.
    pulses_per_minute: u32,
    /// The raw value of the battery sensor.
    battery_sensor: u16,
    /// The pulses counted while stopped, which the first minute of the next session holds.
    counted_while_stopped: u32,
    /// The pulses counted while stopped that the first minute of this session holds.
    first_minute_extra: u32,
    /// Pulses counted on top of the usual ones, by minute of the session.
    extra: Vec<(i64, u32)>,
    /// When the device cannot be reached: connecting fails, and so does reading over a connection made before.
    out_of_reach: Vec<Stretch>,
    /// When the device does not answer: connecting fails, and a read over a connection made before never ends.
    silent: Vec<Stretch>,
    /// What happens to the device, and when, oldest first.
    events: Vec<(Duration, Event)>,
    /// When the device answers a read with the same reading as the read before.
    stale_reads: Vec<Duration>,
    /// The content of the last reading the device gave.
    last_reading: Vec<u8>,
    /// Commands lost on their way to the device, each once.
    lost: Vec<Command>,
    /// Commands the device receives but does not carry out, each once.
    ignored: Vec<Command>,
    /// Commands the device receives without ever answering, each once.
    unanswered: Vec<Command>,
    /// How many of the next connections the device never answers.
    unanswered_connections: u32,
    /// When each connection is lost after a number of answers.
    lost_after: Vec<(Stretch, u32)>,
    /// The commands the device carried out, in order.
    carried_out: Vec<Command>,
    /// The name the device holds, as counted text, as it answers a query of its name.
    name: Vec<u8>,
    /// The names the device is given, and when, without the bridge.
    renames: Vec<(Duration, Vec<u8>)>,
    /// How many of the next queries of its name the device never answers.
    unanswered_name_queries: u32,
    /// How many of the next disconnections the device never answers.
    unanswered_disconnections: u32,
    /// When the bridge disconnected from the device, from the start.
    disconnections: Vec<Duration>,
}

impl DeviceState {
    /// The pulses counted in this minute of the session.
    fn pulses_in(&self, minute: i64) -> u32 {
        if minute < 0 {
            return 0;
        }
        let first = if minute == 0 { self.first_minute_extra } else { 0 };
        let extra: u32 = self.extra.iter().filter(|(at, _)| *at == minute).map(|(_, pulses)| pulses).sum();
        self.pulses_per_minute + first + extra
    }

    /// The content of the reply to a reading query, at `seconds` from the start of the example.
    fn reading(&self, seconds: i64) -> Vec<u8> {
        let measuring_time = if self.measuring {
            u32::try_from(seconds - self.session_began).expect("a measuring time")
        } else {
            0
        };
        let minute = i64::from(measuring_time / 60);
        // Both values count five hundredths of a µSv/h per pulse: the last minute's pulses, and those of the last ten minutes.
        let one_minute = self.pulses_in(minute - 1) * 5;
        let average: u32 = (minute - 10..minute).map(|minute| self.pulses_in(minute)).sum::<u32>() * 5;
        let part = |value: u32| u8::try_from(value).expect("a part of the measuring time");
        let mut content = vec![
            u8::from(self.measuring),
            part(measuring_time / 86_400),
            part(measuring_time % 86_400 / 3600),
            part(measuring_time % 3600 / 60),
            part(measuring_time % 60),
        ];
        for value in [average, one_minute, u32::from(self.battery_sensor)] {
            content.extend_from_slice(&u16::try_from(value).expect("a value the device can send").to_le_bytes());
        }
        content
    }

    fn start(&mut self, seconds: i64) {
        self.session_began = seconds;
        self.first_minute_extra = std::mem::take(&mut self.counted_while_stopped);
    }
}

/// A device that measures in minutes of its own measuring time, answers the bridge's queries and carries out its commands.
///
/// Clones share the device, as connections to the same device do.
#[derive(Clone)]
pub struct FakeDevice {
    address: DeviceAddress,
    clock: FakeClock,
    state: Rc<RefCell<DeviceState>>,
    /// The answers given over this connection.
    answers: Rc<Cell<u32>>,
}

fn within(stretches: &[Stretch], now: Duration) -> bool {
    stretches.iter().any(|(from, until)| (*from..*until).contains(&now))
}

impl FakeDevice {
    /// A device named `ABCD`, on its cells, at 40%, that has just started measuring without recording, and holds no records.
    pub fn at(address: &str, clock: &FakeClock) -> Self {
        let device = Self {
            address: DeviceAddress::new(address).expect("a valid device address"),
            clock: clock.clone(),
            state: Rc::default(),
            answers: Rc::default(),
        };
        device.set(true, 0, 0);
        device.read_battery_sensor(198);
        device.name("ABCD");
        device
    }

    /// Hold `name`, which may not be a valid name.
    pub fn name(&self, name: &str) {
        self.state.borrow_mut().name = encode_text(name).expect("a name made of ASCII characters");
    }

    pub fn rename_at(&self, at: Duration, name: &str) {
        self.state.borrow_mut().renames.push((at, encode_text(name).expect("a name made of ASCII characters")));
    }

    pub fn leave_unanswered_next_disconnection(&self) {
        self.state.borrow_mut().unanswered_disconnections += 1;
    }

    /// When the bridge disconnected from the device, from the start.
    pub fn disconnections(&self) -> Vec<Duration> {
        self.state.borrow().disconnections.clone()
    }

    pub fn leave_unanswered_next_name_query(&self) {
        self.state.borrow_mut().unanswered_name_queries += 1;
    }

    pub fn address(&self) -> &DeviceAddress {
        &self.address
    }

    /// Measure or stand stopped, set up for a run of `days`, or for measuring without recording with zero days, holding `records`.
    pub fn set(&self, measuring: bool, days: u8, records: u16) {
        let mut state = self.state.borrow_mut();
        (state.measuring, state.days, state.records) = (measuring, days, records);
    }

    /// Measure without recording, having started `duration` ago.
    pub fn measure_for(&self, duration: Duration) {
        self.set(true, 0, 0);
        self.state.borrow_mut().session_began = self.seconds() - i64::try_from(duration.as_secs()).expect("a duration");
    }

    pub fn count_per_minute(&self, pulses: u32) {
        self.state.borrow_mut().pulses_per_minute = pulses;
    }

    pub fn read_battery_sensor(&self, sensor: u16) {
        self.state.borrow_mut().battery_sensor = sensor;
    }

    pub fn count_while_stopped(&self, pulses: u32) {
        self.state.borrow_mut().counted_while_stopped = pulses;
    }

    /// Count `pulses` more in the minute of the session in progress `at` that time.
    pub fn count_more_at(&self, at: Duration, pulses: u32) {
        let mut state = self.state.borrow_mut();
        let minute = (Self::seconds_at(at) - state.session_began).div_euclid(60);
        state.extra.push((minute, pulses));
    }

    pub fn stay_out_of_reach_for(&self, duration: Duration) {
        self.stay_out_of_reach(Duration::ZERO, duration);
    }

    pub fn stay_out_of_reach(&self, from: Duration, until: Duration) {
        self.state.borrow_mut().out_of_reach.push((from, until));
    }

    pub fn stay_silent(&self, from: Duration, until: Duration) {
        self.state.borrow_mut().silent.push((from, until));
    }

    pub fn restart_at(&self, at: Duration) {
        self.happen(at, Event::Restart);
    }

    pub fn stop_at(&self, at: Duration) {
        self.happen(at, Event::Stop);
    }

    pub fn answer_stale_at(&self, at: Duration) {
        self.state.borrow_mut().stale_reads.push(at);
    }

    pub fn lose_next(&self, command: Command) {
        self.state.borrow_mut().lost.push(command);
    }

    pub fn leave_unanswered_connections(&self, count: u32) {
        self.state.borrow_mut().unanswered_connections = count;
    }

    pub fn lose_connections_after(&self, from: Duration, until: Duration, answers: u32) {
        self.state.borrow_mut().lost_after.push(((from, until), answers));
    }

    /// A new connection to the device, which has given no answer yet.
    fn connection(&self) -> Self {
        Self {
            answers: Rc::default(),
            ..self.clone()
        }
    }

    pub fn leave_unanswered_next(&self, command: Command) {
        self.state.borrow_mut().unanswered.push(command);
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

    /// Whether the device can be connected to now.
    fn reachable(&self) -> bool {
        let now = self.clock.elapsed();
        let state = self.state.borrow();
        !within(&state.out_of_reach, now) && !within(&state.silent, now)
    }

    fn happen(&self, at: Duration, event: Event) {
        let mut state = self.state.borrow_mut();
        state.events.push((at, event));
        state.events.sort_by_key(|(at, _)| *at);
    }

    fn seconds_at(at: Duration) -> i64 {
        i64::try_from(at.as_secs()).expect("a time within the example")
    }

    fn seconds(&self) -> i64 {
        Self::seconds_at(self.clock.elapsed())
    }

    /// Bring the device up to now: what happened to it since it was last used, and whether the connection still works.
    async fn catch_up(&self) -> Result<(), PortError> {
        let now = self.clock.elapsed();
        {
            let mut state = self.state.borrow_mut();
            while let Some((at, event)) = state.events.first().copied().filter(|(at, _)| *at <= now) {
                state.events.remove(0);
                match event {
                    Event::Restart => state.start(Self::seconds_at(at)),
                    Event::Stop => state.measuring = false,
                }
            }
            let renamed: Vec<_> = state.renames.extract_if(.., |(at, _)| *at <= now).collect();
            if let Some((_, name)) = renamed.into_iter().last() {
                state.name = name;
            }
            let lost_after = state.lost_after.iter().find(|(stretch, _)| within(&[*stretch], now)).map(|(_, answers)| *answers);
            if within(&state.out_of_reach, now) || lost_after.is_some_and(|answers| self.answers.get() >= answers) {
                return Err("The connection to the device was lost.".into());
            }
        }
        if within(&self.state.borrow().silent, now) {
            std::future::pending::<()>().await;
        }
        Ok(())
    }

    fn carry_out(&self, command: Command, days: u8) -> Result<(), PortError> {
        let seconds = self.seconds();
        let mut state = self.state.borrow_mut();
        if let Some(index) = state.lost.iter().position(|lost| *lost == command) {
            state.lost.remove(index);
            return Err("The command did not reach the device.".into());
        }
        if let Some(index) = state.ignored.iter().position(|ignored| *ignored == command) {
            state.ignored.remove(index);
            return Ok(());
        }
        // Starting erases the records of the previous run and restarts the measuring time, and stopping keeps the records.
        state.measuring = command == Command::Start;
        state.days = days;
        if command == Command::Start {
            state.records = 0;
            state.start(seconds);
        }
        state.carried_out.push(command);
        Ok(())
    }
}

const START_STOP: u8 = Opcode::StartStop.byte();
const REPLY_LENGTH: usize = 20;

impl DeviceTransport for FakeDevice {
    async fn write(&mut self, message: &[u8]) -> Result<(), PortError> {
        self.catch_up().await?;
        match message {
            [START_STOP, 2, run, days] => {
                let command = if *run == 1 { Command::Start } else { Command::Stop };
                let unanswered = self.state.borrow().unanswered.iter().position(|unanswered| *unanswered == command);
                if let Some(index) = unanswered {
                    self.state.borrow_mut().unanswered.remove(index);
                    std::future::pending::<()>().await;
                }
                self.carry_out(command, *days)
            }
            // Queries are answered when their reply is awaited, and the clock the device stamps a run with does not matter here.
            _ => Ok(()),
        }
    }

    async fn receive(&mut self, query: Opcode) -> Result<Vec<u8>, PortError> {
        self.catch_up().await?;
        if query == Opcode::QueryName && self.state.borrow().unanswered_name_queries > 0 {
            self.state.borrow_mut().unanswered_name_queries -= 1;
            std::future::pending::<()>().await;
        }
        self.answers.set(self.answers.get() + 1);
        let now = self.clock.elapsed();
        let mut state = self.state.borrow_mut();
        let [low, high] = state.records.to_le_bytes();
        let content = match query {
            Opcode::QueryReading if state.stale_reads.contains(&now) => state.last_reading.clone(),
            Opcode::QueryReading => {
                state.last_reading = state.reading(self.seconds());
                state.last_reading.clone()
            }
            Opcode::QueryLoggingState => vec![state.days, 0, 0, 0, 0, 0, 0, 10, low, high, 0],
            Opcode::QueryName => state.name.clone(),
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
        let unanswered = {
            let mut state = self.state.borrow_mut();
            state.disconnections.push(self.clock.elapsed());
            let unanswered = state.unanswered_disconnections > 0;
            if unanswered {
                state.unanswered_disconnections -= 1;
            }
            unanswered
        };
        if unanswered {
            std::future::pending::<()>().await;
        }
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
        let device = self.device.iter().find(|device| device.address == *address && device.reachable());
        let Some(device) = device else {
            return Err(format!("Device {address} was not found.").into());
        };
        let unanswered = device.state.borrow().unanswered_connections > 0;
        if unanswered {
            device.state.borrow_mut().unanswered_connections -= 1;
            std::future::pending::<()>().await;
        }
        Ok(device.connection())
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
