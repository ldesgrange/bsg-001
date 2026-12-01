//! The world of an example, the steps that set it up, and the steps that run the bridge against it.
//!
//! Varar gives each file of step definitions a world of its own, so every step that reads or changes the world is registered in this file.

use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use bsg_001_bridge::run;
use varar::{HandlerError, Steps};

use crate::fakes::{Command, FakeClock, FakeConnector, FakeDevice, FakeLog, FakePublisher};

/// The bridge while it runs: it owns its fakes, so the run can go on from one step to the next.
type Running = Rc<RefCell<Pin<Box<dyn Future<Output = ()>>>>>;

/// The fake surroundings of the bridge that an example describes, and the bridge running in them.
#[derive(Clone, Default)]
pub(crate) struct World {
    device: Option<FakeDevice>,
    clock: FakeClock,
    publisher: Option<FakePublisher>,
    connector: Option<FakeConnector>,
    log: FakeLog,
    bridge: Option<Running>,
}

impl World {
    /// The broker the bridge publishes to, the same for the whole example.
    fn publisher(&mut self) -> FakePublisher {
        self.publisher.get_or_insert_with(|| FakePublisher::reachable(&self.clock)).clone()
    }

    /// Bluetooth, the same for the whole example.
    fn connector(&mut self) -> FakeConnector {
        self.connector.get_or_insert_with(|| FakeConnector::new(self.device.clone(), &self.clock)).clone()
    }

    /// The device of the example.
    fn device(&self) -> Result<&FakeDevice, HandlerError> {
        self.device.as_ref().ok_or_else(|| HandlerError::new("the example describes a device first"))
    }

    /// The bridge, started on its first step and going on with every later one.
    fn bridge(&mut self) -> Result<Running, HandlerError> {
        let address = self.device()?.address().clone();
        let (connector, publisher, clock, log) = (self.connector(), self.publisher(), self.clock.clone(), self.log.clone());
        let start = move || -> Running { Rc::new(RefCell::new(Box::pin(async move { run(&address, &connector, &publisher, &clock, &clock, &log).await }))) };
        Ok(self.bridge.get_or_insert_with(start).clone())
    }
}

/// The command a step names, such as `stop` or `start`.
fn command(name: &str) -> Result<Command, HandlerError> {
    match name {
        "stop" => Ok(Command::Stop),
        "start" => Ok(Command::Start),
        _ => Err(HandlerError::new(format!("{name:?} is neither stop nor start"))),
    }
}

fn number<T: TryFrom<i64>>(value: i64) -> Result<T, HandlerError> {
    T::try_from(value).map_err(|_| HandlerError::new(format!("{value} is out of range")))
}

pub(crate) fn steps(steps: &mut Steps<World>) {
    device_steps(steps);
    steps.stimulus("The bridge runs for {int} minutes.", |mut world: World, minutes: i64| {
        let minutes: u64 = number(minutes)?;
        let bridge = world.bridge()?;
        world.clock.run_for(Duration::from_secs(minutes * 60), bridge.borrow_mut().as_mut());
        Ok(world)
    });
    steps.sensor("Nothing reaches the broker.", |mut world: World| {
        assert_eq!(world.publisher().published(), [], "nothing reaches the broker");
        Ok(())
    });
    steps.sensor("The bridge logs:", |world: World, _expected: String| {
        // A block of text ends with a line break.
        Ok(world.log.lines().iter().map(|line| line.clone() + "\n").collect::<String>())
    });
}

/// The device of an example, and what the bridge does to it.
fn device_steps(steps: &mut Steps<World>) {
    steps.stimulus("A BSG-001 at address {string} is nearby.", |mut world: World, address: String| {
        world.device = Some(FakeDevice::at(&address));
        Ok(world)
    });
    steps.stimulus("It measures without recording.", |world: World| {
        world.device()?.set(true, 0, 0);
        Ok(world)
    });
    steps.stimulus("It is stopped.", |world: World| {
        world.device()?.set(false, 0, 0);
        Ok(world)
    });
    steps.stimulus("It is stopped, holding {int} records.", |world: World, records: i64| {
        world.device()?.set(false, 0, number(records)?);
        Ok(world)
    });
    steps.stimulus("It is recording a run of {int} days, holding {int} records.", |world: World, days: i64, records: i64| {
        world.device()?.set(true, number(days)?, number(records)?);
        Ok(world)
    });
    steps.stimulus("It is out of reach for the first {int} seconds.", |world: World, seconds: i64| {
        world.device()?.stay_out_of_reach_for(Duration::from_secs(number(seconds)?));
        Ok(world)
    });
    steps.stimulus("The first {word} command it is sent does not reach it.", |world: World, name: String| {
        world.device()?.lose_next(command(&name)?);
        Ok(world)
    });
    steps.stimulus("It ignores the first {word} command it is sent.", |world: World, name: String| {
        world.device()?.ignore_next(command(&name)?);
        Ok(world)
    });
    steps.sensor("The bridge neither stops nor starts the device.", |world: World| {
        assert_eq!(world.device()?.carried_out(), [], "the device carried out no command");
        Ok(())
    });
    steps.sensor("The bridge starts the device.", |world: World| {
        assert_eq!(world.device()?.carried_out(), [Command::Start], "the device was started only");
        Ok(())
    });
    steps.sensor("The bridge stops the device, then starts it.", |world: World| {
        assert_eq!(world.device()?.carried_out(), [Command::Stop, Command::Start], "the device was stopped, then started");
        Ok(())
    });
    steps.sensor("The device measures without recording, and holds no records.", |world: World| {
        assert!(
            world.device()?.measures_without_recording_and_holds_nothing(),
            "the device measures without recording and holds no records"
        );
        Ok(())
    });
    steps.sensor(
        "The bridge tries to reach the device at these times after it starts:",
        |mut world: World, _expected: Vec<Vec<String>>| {
            // The rows to compare, without the header.
            Ok(world
                .connector()
                .attempts()
                .into_iter()
                .map(|attempt| vec![attempt.as_secs().to_string()])
                .collect::<Vec<_>>())
        },
    );
}
