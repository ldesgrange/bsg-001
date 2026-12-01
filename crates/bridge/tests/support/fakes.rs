//! The fake surroundings of the bridge: Bluetooth with one device, the broker, and the clock of the computer.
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
use bsg_001_bridge::{Publisher, Topic};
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

/// A device that records every frame written to it, and answers no query yet.
///
/// Clones share the recorded frames, so what one clone was sent can be read from another.
#[derive(Clone)]
pub struct FakeDevice {
    address: DeviceAddress,
    writes: Rc<RefCell<Vec<Vec<u8>>>>,
}

impl FakeDevice {
    pub fn at(address: &str) -> Self {
        Self {
            address: DeviceAddress::new(address).expect("a valid device address"),
            writes: Rc::default(),
        }
    }

    pub fn writes(&self) -> Vec<Vec<u8>> {
        self.writes.borrow().clone()
    }
}

impl DeviceTransport for FakeDevice {
    async fn write(&mut self, message: &[u8]) -> Result<(), PortError> {
        self.writes.borrow_mut().push(message.to_vec());
        Ok(())
    }

    async fn receive(&mut self, query: Opcode) -> Result<Vec<u8>, PortError> {
        Err(format!("The fake device does not answer {query:?} yet.").into())
    }

    async fn receive_records_packet(&mut self, _more_expected: bool) -> Result<Option<Vec<u8>>, PortError> {
        Err("The fake device does not send records yet.".into())
    }

    async fn disconnect(&mut self) -> Result<(), PortError> {
        Ok(())
    }
}

/// Stands in for Bluetooth: it connects to the device of the example, if there is one at the address.
#[derive(Clone)]
pub struct FakeConnector {
    pub device: Option<FakeDevice>,
}

impl DeviceConnector for FakeConnector {
    type Transport = FakeDevice;

    async fn connect(&self, address: &DeviceAddress) -> Result<FakeDevice, PortError> {
        self.device
            .iter()
            .find(|device| device.address == *address)
            .cloned()
            .ok_or_else(|| format!("Device {address} was not found.").into())
    }
}
