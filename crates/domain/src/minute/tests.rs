use core::time::Duration;

use alloc::string::ToString;

use crate::minute::{DeviceMinute, DeviceMinutes, Session, Succession};
use crate::reading::{MeasuringTime, Reading};

fn time(days: u8, hours: u8, minutes: u8, seconds: u8) -> MeasuringTime {
    Reading::decode(&[1, days, hours, minutes, seconds, 0, 0, 0, 0, 0, 0]).unwrap().measuring_time
}

fn minute(minutes: u8) -> DeviceMinute {
    DeviceMinute::of(time(0, 0, minutes, 0)).unwrap()
}

#[test]
fn a_device_minute_counts_whole_minutes_of_measuring_time_days_included() {
    assert_eq!(DeviceMinute::of(time(0, 0, 0, 59)), DeviceMinute::of(time(0, 0, 0, 0)));
    assert_eq!(DeviceMinute::of(time(1, 2, 3, 4)), Some(DeviceMinute(1440 + 120 + 3)));
}

#[test]
fn a_measuring_time_that_is_no_real_time_has_no_device_minute() {
    for (hours, minutes, seconds) in [(24, 0, 0), (0, 60, 0), (0, 0, 60)] {
        assert_eq!(DeviceMinute::of(time(0, hours, minutes, seconds)), None, "{hours}:{minutes}:{seconds}");
    }
}

#[test]
fn the_next_minute_begins_when_the_seconds_come_back_to_zero() {
    assert_eq!(time(0, 0, 12, 0).until_next_minute(), Duration::from_secs(60));
    assert_eq!(time(0, 0, 12, 33).until_next_minute(), Duration::from_secs(27));
    assert_eq!(time(0, 0, 12, 59).until_next_minute(), Duration::from_secs(1));
}

fn skipped(count: u32) -> DeviceMinutes {
    DeviceMinutes::new(count).unwrap()
}

const A_MINUTE_LATER: Option<Duration> = Some(Duration::from_secs(63));

#[test]
fn the_same_minute_read_again_is_a_duplicate() {
    assert_eq!(minute(12).after(minute(12), A_MINUTE_LATER), Succession::Same);
    assert_eq!(minute(12).after(minute(12), Some(Duration::from_secs(5))), Succession::Same);
}

#[test]
fn the_minute_after_follows_the_last_one() {
    assert_eq!(minute(13).after(minute(12), A_MINUTE_LATER), Succession::Next);
}

#[test]
fn a_later_minute_skips_those_in_between() {
    assert_eq!(
        minute(15).after(minute(12), Some(Duration::from_secs(3 * 60 + 35))),
        Succession::Later { skipped: skipped(2) }
    );
}

#[test]
fn an_earlier_minute_belongs_to_a_new_session() {
    assert_eq!(minute(0).after(minute(12), A_MINUTE_LATER), Succession::NewSession);
}

#[test]
fn a_device_that_counted_two_minutes_fewer_than_the_computer_started_a_new_session() {
    assert_eq!(minute(20).after(minute(8), Some(Duration::from_secs(21 * 60 + 15))), Succession::NewSession);
    assert_eq!(minute(12).after(minute(12), Some(Duration::from_mins(2))), Succession::NewSession);
}

#[test]
fn clocks_that_differ_by_less_than_two_minutes_are_still_in_step() {
    assert_eq!(
        minute(20).after(minute(8), Some(Duration::from_secs(13 * 60 + 59))),
        Succession::Later { skipped: skipped(11) }
    );
}

#[test]
fn without_the_computer_s_time_only_the_device_minutes_count() {
    assert_eq!(minute(20).after(minute(8), None), Succession::Later { skipped: skipped(11) });
}

#[test]
fn a_session_trusts_a_one_minute_value_from_the_second_minute_after_the_first_one_read() {
    let session = Session::first_read_in(minute(30));
    let trusted: [bool; 3] = [30, 31, 32].map(|read_in| session.trusts_one_minute(minute(read_in)));
    assert_eq!(trusted, [false, false, true]);
}

#[test]
fn a_session_trusts_the_average_once_its_ten_minutes_began_after_the_first_one_read() {
    let session = Session::first_read_in(minute(30));
    let trusted: [bool; 3] = [32, 40, 41].map(|read_in| session.trusts_average(minute(read_in)));
    assert_eq!(trusted, [false, false, true]);
}

#[test]
fn a_session_first_read_in_its_first_minutes_trusts_nothing_before_them() {
    let session = Session::first_read_in(minute(0));
    assert!(!session.trusts_one_minute(minute(0)));
    assert!(!session.trusts_average(minute(5)));
}

#[test]
fn a_number_of_device_minutes_is_never_zero() {
    assert_eq!(DeviceMinutes::new(0), None);
}

#[test]
fn a_number_of_device_minutes_reads_in_the_singular_or_the_plural() {
    assert_eq!(skipped(1).to_string(), "1 device minute");
    assert_eq!(skipped(2).to_string(), "2 device minutes");
}
