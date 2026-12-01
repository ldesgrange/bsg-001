//! The world of an example, the steps that set it up, and the steps that run the bridge against it.
//!
//! Varar gives each file of step definitions a world of its own, so every step that reads or changes the world is registered in this file.

use std::pin::pin;
use std::time::Duration;

use bsg_001_bridge::{Topic, run};
use varar::{HandlerError, Steps};

use crate::fakes::{FakeClock, FakeConnector, FakeDevice, FakePublisher};

/// The fake surroundings of the bridge that an example describes, and what reached the broker once the bridge ran.
#[derive(Clone, Default)]
pub(crate) struct World {
    device: Option<FakeDevice>,
    published: Vec<(Topic, String)>,
}

pub(crate) fn steps(steps: &mut Steps<World>) {
    steps.stimulus("A BSG-001 at address {string} is nearby.", |mut world: World, address: String| {
        world.device = Some(FakeDevice::at(&address));
        Ok(world)
    });
    steps.stimulus("The bridge runs for {int} minutes.", |mut world: World, minutes: i64| {
        let minutes = u64::try_from(minutes).map_err(|_| HandlerError::new("a number of minutes cannot be negative"))?;
        let connector = FakeConnector { device: world.device.clone() };
        let publisher = FakePublisher::reachable();
        let clock = FakeClock::default();
        let bridge = pin!(run(&connector, &publisher, &clock, &clock));
        clock.run_for(Duration::from_secs(minutes * 60), bridge);
        world.published = publisher.published();
        Ok(world)
    });
    steps.sensor("Nothing reaches the broker.", |world: World| {
        assert_eq!(world.published, [], "nothing reaches the broker");
        Ok(())
    });
}
