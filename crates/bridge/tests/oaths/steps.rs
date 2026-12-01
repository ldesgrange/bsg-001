//! The world of an example, the steps that set it up, and the steps that run the bridge against it.
//!
//! Varar gives each file of step definitions a world of its own, so every step that reads or changes the world is registered in this file.

use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use bsg_001_bridge::run;
use varar::{HandlerError, Steps};

use crate::fakes::{FakeClock, FakeConnector, FakeDevice, FakePublisher};

/// The bridge while it runs: it owns its fakes, so the run can go on from one step to the next.
type Running = Rc<RefCell<Pin<Box<dyn Future<Output = ()>>>>>;

/// The fake surroundings of the bridge that an example describes, and the bridge running in them.
#[derive(Clone, Default)]
pub(crate) struct World {
    device: Option<FakeDevice>,
    clock: FakeClock,
    publisher: Option<FakePublisher>,
    bridge: Option<Running>,
}

impl World {
    /// The broker the bridge publishes to, the same for the whole example.
    fn publisher(&mut self) -> FakePublisher {
        self.publisher.get_or_insert_with(|| FakePublisher::reachable(&self.clock)).clone()
    }

    /// The bridge, started on its first step and going on with every later one.
    fn bridge(&mut self) -> Running {
        let connector = FakeConnector { device: self.device.clone() };
        let (publisher, clock) = (self.publisher(), self.clock.clone());
        let start = move || -> Running { Rc::new(RefCell::new(Box::pin(async move { run(&connector, &publisher, &clock, &clock).await }))) };
        self.bridge.get_or_insert_with(start).clone()
    }
}

pub(crate) fn steps(steps: &mut Steps<World>) {
    steps.stimulus("A BSG-001 at address {string} is nearby.", |mut world: World, address: String| {
        world.device = Some(FakeDevice::at(&address));
        Ok(world)
    });
    steps.stimulus("The bridge runs for {int} minutes.", |mut world: World, minutes: i64| {
        let minutes = u64::try_from(minutes).map_err(|_| HandlerError::new("a number of minutes cannot be negative"))?;
        let bridge = world.bridge();
        world.clock.run_for(Duration::from_secs(minutes * 60), bridge.borrow_mut().as_mut());
        Ok(world)
    });
    steps.sensor("Nothing reaches the broker.", |mut world: World| {
        assert_eq!(world.publisher().published(), [], "nothing reaches the broker");
        Ok(())
    });
}
