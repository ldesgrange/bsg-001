//! What a BSG-001 reports when asked for its current reading.

use core::fmt::{self, Display, Formatter};
use core::time::Duration;

use crate::protocol::{ProtocolError, decode_number};

/// How long the device has been measuring.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeasuringTime {
    days: u8,
    hours: u8,
    minutes: u8,
    seconds: u8,
}

impl MeasuringTime {
    /// How long until the next minute of measuring time begins.
    #[must_use]
    pub fn until_next_minute(self) -> Duration {
        Duration::from_secs(60_u64.saturating_sub(u64::from(self.seconds)))
    }

    /// The whole measuring time in seconds, unless its hours, minutes or seconds are out of range.
    pub(crate) fn seconds(self) -> Option<u32> {
        let [days, hours, minutes, seconds] = [self.days, self.hours, self.minutes, self.seconds].map(u32::from);
        (hours < 24 && minutes < 60 && seconds < 60).then_some(((days * 24 + hours) * 60 + minutes) * 60 + seconds)
    }
}

impl Display for MeasuringTime {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let [days, hours, minutes, seconds] = [self.days, self.hours, self.minutes, self.seconds].map(u32::from);
        write_elapsed(formatter, days, hours, minutes, seconds)
    }
}

/// Write a time that has elapsed as days, then hours, minutes and seconds, such as `1 d 02:03:04`.
pub(crate) fn write_elapsed(formatter: &mut Formatter<'_>, days: u32, hours: u32, minutes: u32, seconds: u32) -> fmt::Result {
    write!(formatter, "{days} d {hours:02}:{minutes:02}:{seconds:02}")
}

/// A dose rate, in hundredths of a microsievert per hour.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DoseRate {
    hundredths: u32,
}

impl DoseRate {
    #[must_use]
    pub fn from_hundredths(hundredths: u32) -> Self {
        Self { hundredths }
    }

    #[must_use]
    pub fn hundredths(self) -> u32 {
        self.hundredths
    }
}

impl Display for DoseRate {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{:02}", self.hundredths / 100, self.hundredths % 100)
    }
}

/// The battery of a device: one of the seven percentages the vendor application shows, or USB power when no cells are fitted.
///
/// It can only be built from a battery sensor value, so no other percentage exists.
/// The levels are built for `NiMH` cells; USB power with cells fitted is untested and unsupported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryLevel(Charge);

/// What the sensor value says; private, so a level can only come from `BatteryLevel::from_sensor`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Charge {
    UsbPowered,
    Percentage(u8),
}

/// Below this sensor value no cells are fitted: a device on USB power alone reads about 99.
const FIRST_SENSOR_WITH_CELLS: u16 = 150;

impl BatteryLevel {
    /// The level for a battery sensor value; the lowest percentage is 1%, never 0%.
    #[must_use]
    pub fn from_sensor(sensor: u16) -> Self {
        if sensor < FIRST_SENSOR_WITH_CELLS {
            return Self(Charge::UsbPowered);
        }
        let percentage = match sensor {
            211.. => 100,
            205..=210 => 80,
            200..=204 => 60,
            196..=199 => 40,
            194..=195 => 20,
            191..=193 => 10,
            ..=190 => 1,
        };
        Self(Charge::Percentage(percentage))
    }

    /// The charge as a percentage, or none on USB power, which has no charge level.
    #[must_use]
    pub fn percentage(self) -> Option<u8> {
        match self.0 {
            Charge::UsbPowered => None,
            Charge::Percentage(percentage) => Some(percentage),
        }
    }
}

impl Display for BatteryLevel {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self.0 {
            Charge::UsbPowered => formatter.write_str("USB powered"),
            Charge::Percentage(percentage) => write!(formatter, "{percentage}%"),
        }
    }
}

/// Whether the device is measuring.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasuringStatus {
    Measuring,
    Stopped,
}

impl Display for MeasuringStatus {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Measuring => "measuring",
            Self::Stopped => "stopped",
        })
    }
}

/// The pulses the sensor counted in a minute.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pulses(u16);

impl Pulses {
    /// The pulses in a last-minute value, rounded to the nearest: the device sends five units per pulse, and now and then one unit less.
    fn from_units(units: u16) -> Self {
        Self(units / 5 + u16::from(units % 5 >= 3))
    }

    #[must_use]
    pub fn count(self) -> u16 {
        self.0
    }

    /// The dose rate these pulses amount to over a minute, where one pulse amounts to 0.50 µSv/h.
    #[must_use]
    pub fn dose_rate(self) -> DoseRate {
        DoseRate::from_hundredths(u32::from(self.0) * 50)
    }
}

impl Display for Pulses {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.0, if self.0 == 1 { "pulse" } else { "pulses" })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reading {
    pub status: MeasuringStatus,
    pub measuring_time: MeasuringTime,
    pub average: DoseRate,
    /// The pulses the sensor counted in the last completed minute.
    pub last_minute: Pulses,
    /// The raw value of the battery sensor, not a percentage.
    pub battery_sensor: u16,
}

impl Reading {
    /// Read a reading from the start of the content of a reply, ignoring what follows.
    pub fn decode(content: &[u8]) -> Result<Self, ProtocolError> {
        let [status, days, hours, minutes, seconds, numbers @ ..] = content else {
            return Err(ProtocolError::TruncatedReading);
        };
        let number = |offset: usize| numbers.get(offset..).and_then(|rest| decode_number(rest).ok()).ok_or(ProtocolError::TruncatedReading);
        Ok(Self {
            status: match status {
                0 => MeasuringStatus::Stopped,
                1 => MeasuringStatus::Measuring,
                _ => return Err(ProtocolError::UnknownStatus),
            },
            measuring_time: MeasuringTime {
                days: *days,
                hours: *hours,
                minutes: *minutes,
                seconds: *seconds,
            },
            average: DoseRate::from_hundredths(u32::from(number(0)?)),
            last_minute: Pulses::from_units(number(2)?),
            battery_sensor: number(4)?,
        })
    }

    #[must_use]
    pub fn is_measuring(&self) -> bool {
        self.status == MeasuringStatus::Measuring
    }

    /// The dose rate over the last completed minute.
    #[must_use]
    pub fn one_minute(&self) -> DoseRate {
        self.last_minute.dose_rate()
    }

    #[must_use]
    pub fn battery_level(&self) -> BatteryLevel {
        BatteryLevel::from_sensor(self.battery_sensor)
    }
}

#[cfg(test)]
mod tests;
