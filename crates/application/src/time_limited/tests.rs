use alloc::string::ToString;
use alloc::vec::Vec;
use core::future::{Future, pending};
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use core::time::Duration;

use bsg_001_domain::protocol::Opcode;

use bsg_001_domain::DeviceAddress;

use crate::ports::{DeviceConnector, DeviceTransport, PortError, Timer};
use crate::time_limited::{TimeLimited, connect_in_time};

/// A timer whose waits end at once, or never.
struct InstantTimer(bool);

impl Timer for InstantTimer {
    async fn wait(&self, _duration: Duration) {
        if !self.0 {
            pending::<()>().await;
        }
    }
}

/// A device that answers every exchange at once, or never.
struct Device(bool);

impl Device {
    async fn answer<T>(&self, answer: T) -> Result<T, PortError> {
        if !self.0 {
            pending::<()>().await;
        }
        Ok(answer)
    }
}

impl DeviceTransport for Device {
    async fn write(&mut self, _message: &[u8]) -> Result<(), PortError> {
        self.answer(()).await
    }

    async fn receive(&mut self, _query: Opcode) -> Result<Vec<u8>, PortError> {
        self.answer(Vec::from([7])).await
    }

    async fn receive_records_packet(&mut self, _more_expected: bool) -> Result<Option<Vec<u8>>, PortError> {
        self.answer(None).await
    }

    async fn disconnect(&mut self) -> Result<(), PortError> {
        self.answer(()).await
    }
}

fn poll_once<T>(future: impl Future<Output = T>) -> Poll<T> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn an_exchange_that_ends_in_time_gives_its_result() {
    let mut device = TimeLimited::new(Device(true), &InstantTimer(true));
    let result = poll_once(device.receive(Opcode::QueryReading));
    assert!(matches!(result, Poll::Ready(Ok(ref reply)) if reply == &[7]), "{result:?}");
}

#[test]
fn every_exchange_that_does_not_end_in_time_fails() {
    let mut device = TimeLimited::new(Device(false), &InstantTimer(true));
    let failures = [
        poll_once(device.write(&[1])).map(Result::err),
        poll_once(device.receive(Opcode::QueryReading)).map(Result::err),
        poll_once(device.receive_records_packet(true)).map(Result::err),
        poll_once(device.disconnect()).map(Result::err),
    ];
    for failure in failures {
        let Poll::Ready(Some(error)) = failure else { panic!("the exchange failed at once") };
        assert_eq!(error.to_string(), "The device did not answer in time.");
    }
}

#[test]
fn an_exchange_goes_on_while_time_remains() {
    let mut device = TimeLimited::new(Device(false), &InstantTimer(false));
    assert!(poll_once(device.receive(Opcode::QueryReading)).is_pending());
}

/// Bluetooth that connects to the device at once, or never.
struct Connector(bool);

impl DeviceConnector for Connector {
    type Transport = Device;

    async fn connect(&self, _address: &DeviceAddress) -> Result<Device, PortError> {
        Device(self.0).answer(Device(true)).await
    }
}

fn address() -> DeviceAddress {
    DeviceAddress::new("AA:BB:CC:DD:EE:FF").unwrap()
}

#[test]
fn a_connection_made_in_time_is_time_limited() {
    let timer = InstantTimer(true);
    let Poll::Ready(Ok(mut device)) = poll_once(connect_in_time(&Connector(true), &address(), &timer)) else {
        panic!("connected at once")
    };
    assert!(matches!(poll_once(device.receive(Opcode::QueryReading)), Poll::Ready(Ok(_))));
}

#[test]
fn connecting_that_does_not_end_in_time_fails() {
    let result = poll_once(connect_in_time(&Connector(false), &address(), &InstantTimer(true)));
    let Poll::Ready(Err(error)) = result else { panic!("connecting failed at once") };
    assert_eq!(error.to_string(), "The device did not answer in time.");
}
