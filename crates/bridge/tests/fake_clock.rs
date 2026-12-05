//! The fake clock the bridge's oaths rely on: it moves from one wait to the next instead of waiting.

use std::pin::pin;
use std::time::Duration;

use bsg_001_application::{Clock, Timer};
use bsg_001_bridge::{Publisher, Retention, Topic};

#[path = "support/fakes.rs"]
mod fakes;

use fakes::{FakeClock, FakePublisher};

const MINUTE: Duration = Duration::from_secs(60);

fn time(clock: &FakeClock) -> String {
    clock.now().expect("a time the clock can show").to_string()
}

/// Publish the time every 59 seconds, for ever.
async fn tick(clock: &FakeClock, publisher: &FakePublisher) {
    let topic = Topic::new("tick").unwrap();
    loop {
        clock.wait(Duration::from_secs(59)).await;
        let _ = publisher.publish(&topic, &time(clock), Retention::NotRetained).await;
    }
}

#[test]
fn ends_each_wait_that_falls_within_the_run_and_stamps_what_is_published() {
    let clock = FakeClock::default();
    let publisher = FakePublisher::reachable(&clock);
    let mut task = pin!(tick(&clock, &publisher));

    clock.run_for(2 * MINUTE, task.as_mut());

    let messages = publisher.published();
    let times: Vec<String> = messages.iter().map(|message| message.at.unwrap().to_string()).collect();
    assert_eq!(times, ["2026-01-02 03:05:04", "2026-01-02 03:06:03"]);
    assert_eq!(messages.iter().map(|message| message.payload.as_str()).collect::<Vec<_>>(), times);
    assert_eq!(time(&clock), "2026-01-02 03:06:05", "the clock ends at the end of the run");
}

#[test]
fn goes_on_with_the_same_task_on_the_next_run() {
    let clock = FakeClock::default();
    let publisher = FakePublisher::reachable(&clock);
    let mut task = pin!(tick(&clock, &publisher));

    clock.run_for(MINUTE, task.as_mut());
    clock.run_for(MINUTE, task.as_mut());

    let times: Vec<String> = publisher.published().iter().map(|message| message.at.unwrap().to_string()).collect();
    assert_eq!(times, ["2026-01-02 03:05:04", "2026-01-02 03:06:03"]);
}

#[test]
fn a_task_that_never_waits_leaves_the_clock_at_the_end_of_the_run() {
    let clock = FakeClock::default();
    clock.run_for(10 * MINUTE, pin!(std::future::pending::<()>()));
    assert_eq!(time(&clock), "2026-01-02 03:14:05");
}
