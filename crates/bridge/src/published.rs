//! What the bridge publishes for each minute of the device, and where.
//!
//! The topics and the payloads are provisional, until the bridge is fitted to Gladys: they are decided here only, so that fitting it changes this file and the oaths' bindings.

use bsg_001_domain::reading::DoseRate;

use crate::{Publisher, Retention, Topic};

/// Where the ten-minute average dose rate and the one-minute dose rate are published.
const TEN_MINUTE_AVERAGE: &str = "bsg-001/ten-minute-average";
const ONE_MINUTE_RATE: &str = "bsg-001/one-minute-rate";

/// Publish the values of one minute that can be trusted, each in µSv/h, such as `0.50`.
pub(crate) async fn publish_minute(publisher: &impl Publisher, average: Option<DoseRate>, one_minute: Option<DoseRate>) {
    for (topic, value) in [(TEN_MINUTE_AVERAGE, average), (ONE_MINUTE_RATE, one_minute)] {
        if let Some(value) = value {
            let topic = Topic::new(topic).expect("a valid topic name");
            // Losing the broker is not handled yet: a value it does not take is dropped, never sent late.
            let _ = publisher.publish(&topic, &value.to_string(), Retention::NotRetained).await;
        }
    }
}
