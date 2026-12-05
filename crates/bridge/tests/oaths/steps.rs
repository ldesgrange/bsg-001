//! The world of an example, the steps that set it up, and the steps that run the bridge against it.
//!
//! Varar gives each file of step definitions a world of its own, so every step that reads or changes the world is registered in this file.

use std::cell::{Cell, RefCell};
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use bsg_001_bridge::run;
use varar::{HandlerError, Steps};

use bsg_001_bridge::Retention;

use crate::fakes::{Command, FakeClock, FakeConnector, FakeDevice, FakeLog, FakePublisher, Published};

/// The last level of the state topic of each value the bridge publishes.
const TEN_MINUTE_AVERAGE: &str = "ten-minute-average";
const ONE_MINUTE_RATE: &str = "one-minute-rate";
const BATTERY: &str = "battery";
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
    /// When the bridge is asked to stop, from the start, if it is.
    stop_at: Option<Duration>,
    /// When the bridge ended, from the start, once it has.
    ended: Rc<Cell<Option<Duration>>>,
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

    /// The topic on which the bridge publishes `value` of the device, such as `bsg-001/aabbccddeeff/battery`.
    fn state_topic(&self, value: &str) -> Result<String, HandlerError> {
        let address = self.device()?.address().to_string().replace(':', "").to_lowercase();
        Ok(format!("bsg-001/{address}/{value}"))
    }

    /// The bridge, started on its first step and going on with every later one.
    fn bridge(&mut self) -> Result<Running, HandlerError> {
        let address = self.device()?.address().clone();
        let (connector, publisher, clock, log) = (self.connector(), self.publisher(), self.clock.clone(), self.log.clone());
        let (stop_at, ended) = (self.stop_at, self.ended.clone());
        let start = move || -> Running {
            Rc::new(RefCell::new(Box::pin(async move {
                let stop = async {
                    match stop_at {
                        Some(at) => clock.reach(at).await,
                        None => std::future::pending().await,
                    }
                };
                run(&address, &connector, &publisher, &clock, &clock, &log, stop).await;
                ended.set(Some(clock.elapsed()));
            })))
        };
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

/// The dose rates published from `from` on, a row for each time they were published: its time, the ten-minute average and the one-minute rate.
///
/// A value published twice at the same time takes a row of its own, so a value sent late shows.
fn published_values(world: &mut World, from: Duration) -> Result<Vec<Vec<String>>, HandlerError> {
    let columns = [world.state_topic(TEN_MINUTE_AVERAGE)?, world.state_topic(ONE_MINUTE_RATE)?];
    let mut rows: Vec<(Duration, [String; 2])> = Vec::new();
    for message in world.publisher().published().iter().filter(|message| message.elapsed >= from) {
        let Some(column) = columns.iter().position(|topic| *topic == message.topic.to_string()) else {
            continue;
        };
        if rows.last().is_none_or(|(at, values)| *at != message.elapsed || values[column] != NOT_PUBLISHED) {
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

/// When `value` was first published, from `from` on, in seconds from the start, or -1 when it was not.
fn first_published(world: &mut World, from: Duration, value: &str) -> Result<i64, HandlerError> {
    let topic = world.state_topic(value)?;
    Ok(seconds_of(
        world
            .publisher()
            .published()
            .iter()
            .find(|message| message.elapsed >= from && message.topic.to_string() == topic),
    ))
}

/// The name the device is given in Gladys, from when the bridge first published it: a row of its time and the name, and another each time it changes.
fn names_in_gladys(world: &mut World) -> Result<Vec<Vec<String>>, HandlerError> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for message in world.publisher().published() {
        if !message.topic.to_string().starts_with("homeassistant/") || message.payload.is_empty() {
            continue;
        }
        let discovery: serde_json::Value = serde_json::from_str(&message.payload).map_err(|error| HandlerError::new(error.to_string()))?;
        let name = discovery["device"]["name"]
            .as_str()
            .ok_or_else(|| HandlerError::new("a discovery message names the device"))?;
        if rows.last().is_none_or(|row| row[1] != name) {
            rows.push(vec![minutes_and_seconds(message.elapsed), name.to_owned()]);
        }
    }
    Ok(rows)
}

/// When `message` was published, in seconds from the start, or -1 when there is none.
fn seconds_of(message: Option<&Published>) -> i64 {
    message.map_or(-1, |message| i64::try_from(message.elapsed.as_secs()).unwrap_or(i64::MAX))
}

/// Each message published at `at`, in order, as a row of its topic, whether it is retained, and its payload, as code unless empty.
fn messages_at(published: &[Published], at: Duration) -> Vec<Vec<String>> {
    let code = |text: &str| if text.is_empty() { String::new() } else { format!("`{text}`") };
    published
        .iter()
        .filter(|message| message.elapsed == at)
        .map(|message| {
            let retained = if message.retention == Retention::Retained { "yes" } else { "no" };
            vec![code(&message.topic.to_string()), retained.to_owned(), code(&message.payload)]
        })
        .collect()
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
    steps.sensor("The first message reaches the broker at {time}.", |mut world: World, _at: i64| {
        Ok(seconds_of(world.publisher().published().first()))
    });
    steps.sensor("At {time}, the bridge publishes:", |mut world: World, at: i64, _expected: Vec<Vec<String>>| {
        Ok((at, messages_at(&world.publisher().published(), time(at)?)))
    });
    steps.sensor("The bridge publishes:", |mut world: World, _expected: Vec<Vec<String>>| {
        published_values(&mut world, Duration::ZERO)
    });
    steps.sensor("From {time}, the bridge publishes:", |mut world: World, from: i64, _expected: Vec<Vec<String>>| {
        Ok((from, published_values(&mut world, time(from)?)?))
    });
    for (value, topic) in [("one-minute rate", ONE_MINUTE_RATE), ("ten-minute average", TEN_MINUTE_AVERAGE), ("battery level", BATTERY)] {
        steps.sensor(&format!("The bridge publishes its first {value} at {{time}}."), move |mut world: World, _at: i64| {
            first_published(&mut world, Duration::ZERO, topic)
        });
        steps.sensor(
            &format!("From {{time}}, the bridge publishes its first {value} at {{time}}."),
            move |mut world: World, from: i64, _at: i64| Ok((from, first_published(&mut world, time(from)?, topic)?)),
        );
    }
    steps.sensor("The bridge publishes no battery level.", |mut world: World| {
        assert_eq!(first_published(&mut world, Duration::ZERO, BATTERY)?, -1, "no battery level was published");
        Ok(())
    });
    steps.sensor("The bridge names the device in Gladys:", |mut world: World, _expected: Vec<Vec<String>>| {
        names_in_gladys(&mut world)
    });
    steps.sensor("The bridge connects to the device only once.", |mut world: World| {
        assert_eq!(world.connector().attempts().len(), 1, "the bridge connected once");
        Ok(())
    });
    steps.stimulus("The bridge is asked to stop at {time}.", |mut world: World, at: i64| {
        world.stop_at = Some(time(at)?);
        Ok(world)
    });
    steps.sensor("The bridge ends at {time}.", |world: World, _at: i64| {
        Ok(world.ended.get().map_or(-1, |ended| i64::try_from(ended.as_secs()).unwrap_or(i64::MAX)))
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
    steps.stimulus("Its battery sensor reads {int}.", |world: World, sensor: i64| {
        world.device()?.read_battery_sensor(number(sensor)?);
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
    steps.stimulus("It is named {string}.", |world: World, name: String| {
        world.device()?.name(&name);
        Ok(world)
    });
    steps.stimulus("It holds no valid name.", |world: World| {
        world.device()?.name("");
        Ok(world)
    });
    steps.stimulus("It is renamed {string} at {time}.", |world: World, name: String, at: i64| {
        world.device()?.rename_at(time(at)?, &name);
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
    steps.sensor("The bridge disconnects from the device at {time}.", |world: World, _at: i64| {
        let last = world.device()?.disconnections().last().copied();
        Ok(last.map_or(-1, |at| i64::try_from(at.as_secs()).unwrap_or(i64::MAX)))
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
    steps.stimulus("It does not answer when the bridge disconnects.", |world: World| {
        world.device()?.leave_unanswered_next_disconnection();
        Ok(world)
    });
    steps.stimulus("The first query of its name gets no answer.", |world: World| {
        world.device()?.leave_unanswered_next_name_query();
        Ok(world)
    });
    steps.stimulus("It ignores the first {word} command it is sent.", |world: World, name: String| {
        world.device()?.ignore_next(command(&name)?);
        Ok(world)
    });
    steps.stimulus("The broker is out of reach from {time} to {time}.", |mut world: World, from: i64, until: i64| {
        world.publisher().stay_out_of_reach(time(from)?, time(until)?);
        Ok(world)
    });
    steps.stimulus("It answers the read at {time} with the same reading as the read before.", |world: World, at: i64| {
        world.device()?.answer_stale_at(time(at)?);
        Ok(world)
    });
    steps.stimulus(
        "It answers the reads at {time} and {time} with the same reading as the read before them.",
        |world: World, first: i64, second: i64| {
            let device = world.device()?;
            device.answer_stale_at(time(first)?);
            device.answer_stale_at(time(second)?);
            Ok(world)
        },
    );
}
