//! The bridge's entry point: it reads its configuration from the environment, then runs until it is stopped, and disconnects from the broker last.

use std::process::ExitCode;

use bsg_001_bluetooth::transport::BluetoothConnector;
use bsg_001_bridge::adapters::configuration::Configuration;
use bsg_001_bridge::adapters::mqtt::MqttPublisher;
use bsg_001_bridge::adapters::standard_error::StandardError;
use bsg_001_bridge::adapters::system_clock::SystemClock;
use bsg_001_bridge::adapters::tokio_timer::TokioTimer;
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> ExitCode {
    exit_on_panic();
    // Only a configuration error stops the bridge: anything else it recovers from.
    let configuration = match Configuration::from_environment(|variable| std::env::var(variable).ok()) {
        Ok(configuration) => configuration,
        Err(error) => {
            eprintln!("Error: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(warning) = configuration.warning() {
        eprintln!("{warning}");
    }
    let publisher = MqttPublisher::connect(&configuration.broker, &configuration.address);
    bsg_001_bridge::run(
        &configuration.address,
        &BluetoothConnector,
        &publisher,
        &SystemClock,
        &TokioTimer,
        &StandardError,
        stopped(),
    )
    .await;
    publisher.disconnect().await;
    ExitCode::SUCCESS
}

/// Return once the bridge is asked to stop, with Ctrl-C or by its service manager.
async fn stopped() {
    let mut terminate = signal(SignalKind::terminate()).expect("the bridge listens for SIGTERM");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

/// End the bridge when any of its tasks panics, even one the Bluetooth or MQTT libraries spawned.
///
/// A task that panics stops without the rest of the bridge noticing, and the bridge could then wait forever on what it no longer does.
/// Ending the bridge instead lets its service manager start it again.
fn exit_on_panic() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        std::process::exit(101);
    }));
}
