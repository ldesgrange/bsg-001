//! The port through which the bridge publishes to the broker.
//!
//! The bridge decides the topics and the payloads; the adapter that implements the port only sends them.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::future::Future;

use bsg_001_application::PortError;

/// Sends messages to the broker.
pub trait Publisher {
    /// Publish `payload` on `topic`, kept by the broker for later subscribers or not, failing when the broker cannot be reached.
    fn publish(&self, topic: &Topic, payload: &str, retention: Retention) -> impl Future<Output = Result<(), PortError>>;
}

/// Whether the broker keeps a message, to hand it to whoever subscribes to its topic later.
///
/// A retained message replaces the one retained before on its topic, and an empty one removes it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Retention {
    Retained,
    NotRetained,
}

/// The name of a topic the bridge publishes on.
///
/// It is not empty, holds no null character, fits in the 65,535 bytes MQTT allows, and contains neither of the wildcards `+` and `#`, which only subscriptions may use.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Topic(String);

/// MQTT gives the length of a topic name in two bytes.
const LONGEST_TOPIC: usize = 65_535;

impl Topic {
    pub fn new(name: impl Into<String>) -> Result<Self, InvalidTopic> {
        let name = name.into();
        let valid = !name.is_empty() && name.len() <= LONGEST_TOPIC && !name.contains(['+', '#', '\0']);
        if valid { Ok(Self(name)) } else { Err(InvalidTopic) }
    }
}

impl Display for Topic {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct InvalidTopic;

impl Display for InvalidTopic {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("A topic name must not be empty or longer than 65,535 bytes, and must not contain `+`, `#` or a null character.")
    }
}

impl Error for InvalidTopic {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_topic_name_made_of_levels() {
        assert_eq!(Topic::new("bsg-001/dose-rate").unwrap().to_string(), "bsg-001/dose-rate");
    }

    #[test]
    fn refuses_an_empty_topic_name() {
        assert_eq!(Topic::new(""), Err(InvalidTopic));
    }

    #[test]
    fn refuses_the_wildcards_of_subscriptions_and_the_null_character() {
        for name in ["bsg-001/+", "bsg-001/#", "bsg-001\0"] {
            assert_eq!(Topic::new(name), Err(InvalidTopic), "{name:?}");
        }
    }

    #[test]
    fn refuses_a_topic_name_longer_than_mqtt_allows() {
        assert!(Topic::new("a".repeat(LONGEST_TOPIC)).is_ok());
        assert_eq!(Topic::new("a".repeat(LONGEST_TOPIC + 1)), Err(InvalidTopic));
    }
}
