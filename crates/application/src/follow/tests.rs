use core::future::{Future, pending, ready};
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use core::time::Duration;

use bsg_001_domain::logging::ClockTime;
use bsg_001_domain::minute::DeviceMinutes;
use bsg_001_domain::reading::{DoseRate, Reading};

use crate::OperationError;
use crate::follow::{Followed, Noticed, Tracking, wait_after, within};
use crate::ports::Timer;

/// A reading in `minutes:seconds` of measuring time, with an average and a last minute of `pulses` each.
fn reading(minutes: u8, seconds: u8, average_pulses: u16, last_minute_pulses: u16) -> Reading {
    let [average_low, average_high] = (average_pulses * 5).to_le_bytes();
    let [last_low, last_high] = (last_minute_pulses * 5).to_le_bytes();
    Reading::decode(&[1, 0, 0, minutes, seconds, average_low, average_high, last_low, last_high, 198, 0]).unwrap()
}

fn minutes(count: u32) -> DeviceMinutes {
    DeviceMinutes::new(count).unwrap()
}

/// A reading of a stopped device, whose measuring time is left as it was.
fn stopped(minutes: u8, seconds: u8) -> Reading {
    Reading::decode(&[0, 0, 0, minutes, seconds, 0, 0, 0, 0, 198, 0]).unwrap()
}

/// The computer's clock, `seconds` after some start.
fn at(seconds: u64) -> Option<ClockTime> {
    ClockTime::from_unix_seconds(1_767_323_045 + seconds)
}

fn fresh(average: Option<u32>, one_minute: Option<u32>, noticed: Option<Noticed>) -> Followed {
    Followed::Fresh {
        average: average.map(DoseRate::from_hundredths),
        one_minute: one_minute.map(DoseRate::from_hundredths),
        noticed,
    }
}

/// A tracking that has followed a session since minute 30, up to minute 42 read at 12:03, so it trusts both values.
fn following() -> Tracking {
    let mut tracking = Tracking::default();
    tracking.follow(&reading(30, 0, 10, 1), at(0)).unwrap();
    tracking.follow(&reading(42, 3, 10, 1), at(12 * 60 + 3)).unwrap();
    tracking
}

#[test]
fn trusts_nothing_of_the_first_minute_read_nor_the_one_minute_value_of_the_next() {
    let mut tracking = Tracking::default();
    assert_eq!(tracking.follow(&reading(30, 0, 10, 1), at(0)).unwrap(), fresh(None, None, None));
    assert_eq!(tracking.follow(&reading(31, 3, 10, 1), at(63)).unwrap(), fresh(None, None, None));
    assert_eq!(tracking.follow(&reading(32, 3, 10, 1), at(123)).unwrap(), fresh(None, Some(50), None));
}

#[test]
fn trusts_the_average_once_ten_minutes_began_after_the_first_one_read() {
    let mut tracking = Tracking::default();
    tracking.follow(&reading(30, 0, 10, 1), at(0)).unwrap();
    let missed = Some(Noticed::Missed { minutes: minutes(9) });
    assert_eq!(tracking.follow(&reading(40, 3, 10, 1), at(603)).unwrap(), fresh(None, Some(50), missed));
    assert_eq!(tracking.follow(&reading(41, 3, 10, 1), at(663)).unwrap(), fresh(Some(50), Some(50), None));
}

#[test]
fn discards_a_minute_read_again() {
    let mut tracking = following();
    assert_eq!(tracking.follow(&reading(42, 3, 10, 1), at(13 * 60 + 3)).unwrap(), Followed::Duplicate);
    assert_eq!(
        tracking.follow(&reading(43, 3, 12, 2), at(13 * 60 + 33)).unwrap(),
        fresh(Some(60), Some(100), None),
        "the minute after the last one used follows it"
    );
}

#[test]
fn tells_how_many_minutes_were_missed() {
    let mut tracking = following();
    let followed = tracking.follow(&reading(45, 38, 10, 1), at(15 * 60 + 38)).unwrap();
    assert_eq!(followed, fresh(Some(50), Some(50), Some(Noticed::Missed { minutes: minutes(2) })));
}

#[test]
fn starts_over_with_a_session_whose_minutes_went_back() {
    let mut tracking = following();
    assert_eq!(
        tracking.follow(&reading(0, 33, 10, 1), at(14 * 60 + 3)).unwrap(),
        fresh(None, None, Some(Noticed::NewSession))
    );
    assert_eq!(tracking.follow(&reading(1, 3, 10, 1), at(14 * 60 + 33)).unwrap(), fresh(None, None, None));
    assert_eq!(tracking.follow(&reading(2, 3, 10, 1), at(15 * 60 + 33)).unwrap(), fresh(None, Some(50), None));
}

#[test]
fn starts_over_with_a_session_that_counted_fewer_minutes_than_the_computer() {
    let mut tracking = Tracking::default();
    tracking.follow(&reading(5, 0, 10, 1), at(0)).unwrap();
    tracking.follow(&reading(8, 3, 10, 1), at(3 * 60 + 3)).unwrap();
    let followed = tracking.follow(&reading(20, 38, 10, 1), at(24 * 60 + 18)).unwrap();
    assert_eq!(followed, fresh(None, None, Some(Noticed::NewSession)));
}

#[test]
fn a_stopped_device_is_no_duplicate_but_calls_for_putting_it_back_into_service() {
    let mut tracking = following();
    let followed = tracking.follow(&stopped(42, 3), at(13 * 60 + 3)).unwrap();
    assert_eq!(followed, Followed::Stopped);
    assert!(followed.calls_for_service());
}

#[test]
fn a_new_session_calls_for_checking_the_state_of_the_device() {
    let mut tracking = following();
    assert!(tracking.follow(&reading(0, 33, 10, 1), at(14 * 60 + 3)).unwrap().calls_for_service());
}

#[test]
fn following_minutes_calls_for_nothing() {
    let mut tracking = following();
    assert!(!tracking.follow(&reading(43, 3, 10, 1), at(13 * 60 + 3)).unwrap().calls_for_service());
    assert!(!tracking.follow(&reading(45, 3, 10, 1), at(15 * 60 + 3)).unwrap().calls_for_service());
    assert!(!tracking.follow(&reading(45, 3, 10, 1), at(15 * 60 + 33)).unwrap().calls_for_service());
}

#[test]
fn a_reading_whose_measuring_time_is_no_real_time_is_invalid() {
    let mut tracking = Tracking::default();
    let result = tracking.follow(&reading(60, 0, 10, 1), at(0));
    assert!(matches!(result, Err(OperationError::InvalidReading)), "{result:?}");
}

#[test]
fn waits_until_3_seconds_into_the_next_minute_of_the_device() {
    assert_eq!(wait_after(&reading(30, 0, 0, 0)), Duration::from_secs(63));
    assert_eq!(wait_after(&reading(45, 38, 0, 0)), Duration::from_secs(25));
}

/// A timer whose waits end at once, or never.
struct InstantTimer(bool);

impl Timer for InstantTimer {
    async fn wait(&self, _duration: Duration) {
        if !self.0 {
            pending::<()>().await;
        }
    }
}

fn poll_once<T>(future: impl Future<Output = T>) -> Poll<T> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn work_that_ends_in_time_gives_its_result() {
    let result = poll_once(within(&InstantTimer(true), Duration::from_secs(10), ready(Ok::<u8, OperationError>(7))));
    assert!(matches!(result, Poll::Ready(Ok(7))), "{result:?}");
}

#[test]
fn work_that_does_not_end_in_time_fails() {
    let result = poll_once(within(&InstantTimer(true), Duration::from_secs(10), pending::<Result<u8, OperationError>>()));
    assert!(matches!(result, Poll::Ready(Err(OperationError::NoAnswer))), "{result:?}");
}

#[test]
fn work_goes_on_while_time_remains() {
    let result = poll_once(within(&InstantTimer(false), Duration::from_secs(10), pending::<Result<u8, OperationError>>()));
    assert!(result.is_pending());
}
