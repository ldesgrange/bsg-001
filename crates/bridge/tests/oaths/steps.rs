//! The world of an example, the steps that set it up, and the steps that run the bridge against it.
//!
//! Varar gives each file of step definitions a world of its own, so every step that reads or changes the world is registered in this file.

use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use bsg_001_bridge::run;
use varar::{HandlerError, Steps};

use crate::fakes::{Command, FakeClock, FakeConnector, FakeDevice, FakeLog, FakePublisher, Published};

/// Where the bridge publishes each value, for now.
const TEN_MINUTE_AVERAGE: &str = "bsg-001/ten-minute-average";
const ONE_MINUTE_RATE: &str = "bsg-001/one-minute-rate";
/// What a table of published values shows for a value that was not published.
const NOT_PUBLISHED: &str = "—";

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

/// A time after the start of the example, written as minutes and seconds, such as `13:03`.
fn time(seconds: i64) -> Result<Duration, HandlerError> {
    Ok(Duration::from_secs(number(seconds)?))
}

fn minutes_and_seconds(time: Duration) -> String {
    format!("{}:{:02}", time.as_secs() / 60, time.as_secs() % 60)
}

/// The values published from `from` on, a row for each time something was published: its time, the ten-minute average and the one-minute rate.
fn published_values(published: &[Published], from: Duration) -> Result<Vec<Vec<String>>, HandlerError> {
    let mut rows: Vec<(Duration, [String; 2])> = Vec::new();
    for message in published.iter().filter(|message| message.elapsed >= from) {
        let column = match message.topic.to_string().as_str() {
            TEN_MINUTE_AVERAGE => 0,
            ONE_MINUTE_RATE => 1,
            topic => return Err(HandlerError::new(format!("unexpected topic {topic:?}"))),
        };
        if rows.last().is_none_or(|(at, _)| *at != message.elapsed) {
            rows.push((message.elapsed, [NOT_PUBLISHED.to_owned(), NOT_PUBLISHED.to_owned()]));
        }
        let (_, values) = rows.last_mut().expect("a row for the message");
        values[column].clone_from(&message.payload);
    }
    Ok(rows
        .into_iter()
        .map(|(at, [average, one_minute])| vec![minutes_and_seconds(at), average, one_minute])
        .collect())
}

/// When a value was first published on `topic`, from `from` on, in seconds from the start, or -1 when none was.
fn first_published(world: &mut World, from: Duration, topic: &str) -> i64 {
    world
        .publisher()
        .published()
        .iter()
        .find(|message| message.elapsed >= from && message.topic.to_string() == topic)
        .map_or(-1, |message| i64::try_from(message.elapsed.as_secs()).unwrap_or(i64::MAX))
}

pub(crate) fn steps(steps: &mut Steps<World>) {
    // A time after the start, as minutes and seconds; a time that never came is written as `never`.
    steps.param(
        "time",
        r"(\d+):([0-5]\d)",
        |groups: &[&str]| groups[0].parse::<i64>().unwrap_or(0) * 60 + groups[1].parse::<i64>().unwrap_or(0),
        Some(Box::new(|seconds: &i64| {
            u64::try_from(*seconds).map_or_else(|_| "never".to_owned(), |seconds| minutes_and_seconds(Duration::from_secs(seconds)))
        })),
    );
    device_steps(steps);
    fault_steps(steps);
    let run = |mut world: World, minutes: i64| {
        let minutes: u64 = number(minutes)?;
        let bridge = world.bridge()?;
        world.clock.run_for(Duration::from_secs(minutes * 60), bridge.borrow_mut().as_mut());
        Ok(world)
    };
    steps.stimulus("The bridge runs for {int} minutes.", run);
    steps.stimulus("The bridge runs for {int} more minutes.", run);
    steps.sensor("Nothing reaches the broker.", |mut world: World| {
        assert_eq!(world.publisher().published(), [], "nothing reaches the broker");
        Ok(())
    });
    steps.sensor("The bridge publishes:", |mut world: World, _expected: Vec<Vec<String>>| {
        published_values(&world.publisher().published(), Duration::ZERO)
    });
    steps.sensor("From {time}, the bridge publishes:", |mut world: World, from: i64, _expected: Vec<Vec<String>>| {
        Ok((from, published_values(&world.publisher().published(), time(from)?)?))
    });
    for (value, topic) in [("one-minute rate", ONE_MINUTE_RATE), ("ten-minute average", TEN_MINUTE_AVERAGE)] {
        steps.sensor(&format!("The bridge publishes its first {value} at {{time}}."), move |mut world: World, _at: i64| {
            Ok(first_published(&mut world, Duration::ZERO, topic))
        });
        steps.sensor(
            &format!("From {{time}}, the bridge publishes its first {value} at {{time}}."),
            move |mut world: World, from: i64, _at: i64| Ok((from, first_published(&mut world, time(from)?, topic))),
        );
    }
    steps.sensor("The bridge connects to the device only once.", |mut world: World| {
        assert_eq!(world.connector().attempts().len(), 1, "the bridge connected once");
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
        world.device = Some(FakeDevice::at(&address, &world.clock));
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
    steps.stimulus("It has measured without recording for {int} minutes.", |world: World, minutes: i64| {
        world.device()?.measure_for(Duration::from_secs(number::<u64>(minutes)? * 60));
        Ok(world)
    });
    steps.stimulus("It counts {int} pulse a minute.", |world: World, pulses: i64| {
        world.device()?.count_per_minute(number(pulses)?);
        Ok(world)
    });
    steps.stimulus("It counts {int} more pulses in the minute from {time}.", |world: World, pulses: i64, at: i64| {
        world.device()?.count_more_at(time(at)?, number(pulses)?);
        Ok(world)
    });
    steps.stimulus("It is stopped, having counted {int} pulses since it stopped.", |world: World, pulses: i64| {
        let device = world.device()?;
        device.set(false, 0, 0);
        device.count_while_stopped(number(pulses)?);
        Ok(world)
    });
    steps.stimulus("It is stopped at {time}.", |world: World, at: i64| {
        world.device()?.stop_at(time(at)?);
        Ok(world)
    });
    steps.stimulus("Its session restarts at {time}.", |world: World, at: i64| {
        world.device()?.restart_at(time(at)?);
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

/// What goes wrong between the bridge and the device.
fn fault_steps(steps: &mut Steps<World>) {
    steps.stimulus("It is out of reach from {time} to {time}.", |world: World, from: i64, until: i64| {
        world.device()?.stay_out_of_reach(time(from)?, time(until)?);
        Ok(world)
    });
    steps.stimulus("It stops answering from {time} to {time}.", |world: World, from: i64, until: i64| {
        world.device()?.stay_silent(time(from)?, time(until)?);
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
    steps.stimulus("The first connection to it gets no answer.", |world: World| {
        world.device()?.leave_unanswered_connections(1);
        Ok(world)
    });
    steps.stimulus(
        "From {time} to {time}, each connection to it is lost after two answers.",
        |world: World, from: i64, until: i64| {
            world.device()?.lose_connections_after(time(from)?, time(until)?, 2);
            Ok(world)
        },
    );
    steps.stimulus("The first {word} command it is sent gets no answer.", |world: World, name: String| {
        world.device()?.leave_unanswered_next(command(&name)?);
        Ok(world)
    });
    steps.stimulus("It ignores the first {word} command it is sent.", |world: World, name: String| {
        world.device()?.ignore_next(command(&name)?);
        Ok(world)
    });
    steps.stimulus("It answers the read at {time} with the reading it gave a minute earlier.", |world: World, at: i64| {
        world.device()?.answer_stale_at(time(at)?);
        Ok(world)
    });
}
