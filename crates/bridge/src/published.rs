//! What the bridge publishes for each minute of the device, and where.
//!
//! The bridge publishes for Gladys, through the Home Assistant discovery its MQTT integration reads: a retained discovery message per value, then each value as a plain number.

use std::cell::Cell;

use bsg_001_domain::reading::{BatteryLevel, DoseRate};
use bsg_001_domain::{DeviceAddress, DeviceLabel};

use crate::{Log, Publisher, Retention, Topic};

/// A value the bridge publishes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Value {
    TenMinuteAverage,
    OneMinuteRate,
    Battery,
}

impl Value {
    /// The last level of its topics, and of its identifier.
    fn key(self) -> &'static str {
        match self {
            Self::TenMinuteAverage => "ten-minute-average",
            Self::OneMinuteRate => "one-minute-rate",
            Self::Battery => "battery",
        }
    }

    /// The name Gladys shows.
    fn name(self) -> &'static str {
        match self {
            Self::TenMinuteAverage => "Ten-minute average dose rate",
            Self::OneMinuteRate => "One-minute dose rate",
            Self::Battery => "Battery",
        }
    }

    /// The members of its discovery message that tell what kind of value it is.
    ///
    /// Home Assistant has no device class for a dose rate, so the dose rates have none.
    fn kind(self) -> &'static str {
        match self {
            Self::TenMinuteAverage | Self::OneMinuteRate => r#""unit_of_measurement":"µSv/h","state_class":"measurement""#,
            Self::Battery => r#""device_class":"battery","unit_of_measurement":"%""#,
        }
    }
}

/// A message for the broker.
#[derive(Debug, Eq, PartialEq)]
struct Message {
    topic: Topic,
    payload: String,
    retention: Retention,
}

/// The messages that describe one device and carry its values.
struct Messages {
    /// The device's address in lower case without its separators, such as `aabbccddeeff`.
    address: String,
    /// The name Gladys shows for the device, such as `BSG-001 NAME`.
    name: String,
}

impl Messages {
    /// The messages of the device at `address`, named after `label`, or after the end of its address when it holds no valid name.
    fn of(address: &DeviceAddress, label: Option<&DeviceLabel>) -> Self {
        let address = compact(address);
        let name = label.map_or_else(|| format!("BSG-001 {}", last_two_bytes(&address)), |label| format!("BSG-001 {label}"));
        Self { address, name }
    }

    /// The messages of a minute: the discovery of each value, then the values that can be trusted.
    ///
    /// The battery is described and published only on cells; on USB power, an empty retained message removes its discovery.
    fn minute(&self, average: Option<DoseRate>, one_minute: Option<DoseRate>, battery: BatteryLevel) -> Vec<Message> {
        let percentage = battery.percentage();
        let mut messages = vec![self.discovery(Value::TenMinuteAverage), self.discovery(Value::OneMinuteRate)];
        messages.push(match percentage {
            Some(_) => self.discovery(Value::Battery),
            None => self.retained(Value::Battery, String::new()),
        });
        let values = [
            (Value::TenMinuteAverage, average.map(|rate| rate.to_string())),
            (Value::OneMinuteRate, one_minute.map(|rate| rate.to_string())),
            (Value::Battery, percentage.map(|percentage| percentage.to_string())),
        ];
        messages.extend(values.into_iter().filter_map(|(value, payload)| Some(self.state(value, payload?))));
        messages
    }

    fn identifier(&self) -> String {
        format!("bsg001_{}", self.address)
    }

    fn state_topic(&self, value: Value) -> String {
        format!("bsg-001/{}/{}", self.address, value.key())
    }

    fn state(&self, value: Value, payload: String) -> Message {
        Message {
            topic: topic(self.state_topic(value)),
            payload,
            retention: Retention::NotRetained,
        }
    }

    fn discovery(&self, value: Value) -> Message {
        let (identifier, key) = (self.identifier(), value.key());
        let payload = format!(
            r#"{{"name":"{name}","unique_id":"{identifier}_{key}","state_topic":"{state_topic}",{kind},"device":{{"identifiers":["{identifier}"],"name":"{device}","model":"BSG-001"}}}}"#,
            name = value.name(),
            device = self.name,
            state_topic = self.state_topic(value),
            kind = value.kind(),
        );
        self.retained(value, payload)
    }

    /// A retained message on the discovery topic of `value`.
    fn retained(&self, value: Value, payload: String) -> Message {
        Message {
            topic: topic(format!("homeassistant/sensor/{}/{}/config", self.identifier(), value.key())),
            payload,
            retention: Retention::Retained,
        }
    }
}

/// The device's address in lower case without its separators, such as `aabbccddeeff`.
pub(crate) fn compact(address: &DeviceAddress) -> String {
    address.to_string().chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}

/// The last two bytes of a compact address in upper case, with a colon between them, such as `EE:FF` for `aabbccddeeff`.
fn last_two_bytes(address: &str) -> String {
    let end = address[address.len().saturating_sub(4)..].to_uppercase();
    let (first, last) = end.split_at(end.len().saturating_sub(2));
    format!("{first}:{last}")
}

fn topic(name: String) -> Topic {
    Topic::new(name).expect("a topic name made of an address and fixed levels")
}

/// Publishes the minutes of one device through the broker, and drops what the broker does not take.
pub(crate) struct Publication<'a, P, L> {
    address: &'a DeviceAddress,
    messages: Messages,
    publisher: &'a P,
    log: &'a L,
    /// Whether the broker refused the last message.
    failing: Cell<bool>,
}

impl<'a, P: Publisher, L: Log> Publication<'a, P, L> {
    pub(crate) fn new(address: &'a DeviceAddress, publisher: &'a P, log: &'a L) -> Self {
        Self {
            address,
            messages: Messages::of(address, None),
            publisher,
            log,
            failing: Cell::new(false),
        }
    }

    /// Name the device after `label` from now on, or after the end of its address when it holds no valid name.
    pub(crate) fn name_after(&mut self, label: Option<&DeviceLabel>) {
        self.messages = Messages::of(self.address, label);
    }

    /// Describe the device again, then publish the values of one minute that can be trusted, and the battery level.
    ///
    /// A message the broker does not take is dropped, never sent late; the failure is logged when it begins, and again when it ends.
    pub(crate) async fn publish_minute(&self, average: Option<DoseRate>, one_minute: Option<DoseRate>, battery: BatteryLevel) {
        for message in self.messages.minute(average, one_minute, battery) {
            let published = self.publisher.publish(&message.topic, &message.payload, message.retention).await;
            let was_failing = self.failing.replace(published.is_err());
            match published {
                Ok(()) if was_failing => self.log.log("Publishing to the broker again."),
                Err(error) if !was_failing => self.log.log(&format!("Error: {error} Dropping the readings until the broker takes them again.")),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages() -> Messages {
        Messages::of(&DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap(), Some(&DeviceLabel::new("NAME").unwrap()))
    }

    fn shown(messages: &[Message]) -> Vec<(String, &str, Retention)> {
        messages
            .iter()
            .map(|message| (message.topic.to_string(), message.payload.as_str(), message.retention))
            .collect()
    }

    #[test]
    fn describes_a_dose_rate_for_home_assistant_discovery() {
        let discovery = messages().discovery(Value::OneMinuteRate);
        assert_eq!(discovery.topic.to_string(), "homeassistant/sensor/bsg001_aabbccddeeff/one-minute-rate/config");
        assert_eq!(discovery.retention, Retention::Retained);
        let payload: serde_json::Value = serde_json::from_str(&discovery.payload).expect("valid JSON");
        assert_eq!(
            payload,
            serde_json::json!({
                "name": "One-minute dose rate",
                "unique_id": "bsg001_aabbccddeeff_one-minute-rate",
                "state_topic": "bsg-001/aabbccddeeff/one-minute-rate",
                "unit_of_measurement": "µSv/h",
                "state_class": "measurement",
                "device": {"identifiers": ["bsg001_aabbccddeeff"], "name": "BSG-001 NAME", "model": "BSG-001"},
            })
        );
    }

    #[test]
    fn names_a_device_without_a_valid_name_after_the_end_of_its_address() {
        let messages = Messages::of(&DeviceAddress::new("aa:bb:cc:dd:ee:ff").unwrap(), None);
        let payload: serde_json::Value = serde_json::from_str(&messages.discovery(Value::Battery).payload).expect("valid JSON");
        assert_eq!(payload["device"]["name"], "BSG-001 EE:FF");
        assert_eq!(payload["device"]["identifiers"], serde_json::json!(["bsg001_aabbccddeeff"]));
    }

    #[test]
    fn describes_the_battery_with_its_device_class() {
        let payload: serde_json::Value = serde_json::from_str(&messages().discovery(Value::Battery).payload).expect("valid JSON");
        assert_eq!(payload["device_class"], "battery");
        assert_eq!(payload["unit_of_measurement"], "%");
        assert_eq!(payload["state_topic"], "bsg-001/aabbccddeeff/battery");
    }

    #[test]
    fn publishes_only_the_values_that_can_be_trusted_after_the_discovery() {
        let minute = messages().minute(None, Some(DoseRate::from_hundredths(50)), BatteryLevel::from_sensor(198));
        let shown = shown(&minute);
        let topics: Vec<&str> = shown.iter().map(|(topic, _, _)| topic.as_str()).collect();
        assert_eq!(
            topics,
            [
                "homeassistant/sensor/bsg001_aabbccddeeff/ten-minute-average/config",
                "homeassistant/sensor/bsg001_aabbccddeeff/one-minute-rate/config",
                "homeassistant/sensor/bsg001_aabbccddeeff/battery/config",
                "bsg-001/aabbccddeeff/one-minute-rate",
                "bsg-001/aabbccddeeff/battery",
            ]
        );
        assert_eq!(
            &shown[3..],
            [
                ("bsg-001/aabbccddeeff/one-minute-rate".to_owned(), "0.50", Retention::NotRetained),
                ("bsg-001/aabbccddeeff/battery".to_owned(), "40", Retention::NotRetained),
            ]
        );
    }

    #[test]
    fn removes_the_battery_on_usb_power() {
        let minute = messages().minute(None, None, BatteryLevel::from_sensor(99));
        assert_eq!(
            shown(&minute)[2..],
            [("homeassistant/sensor/bsg001_aabbccddeeff/battery/config".to_owned(), "", Retention::Retained)]
        );
    }
}
