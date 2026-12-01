//! A connection to a device on which every exchange has a time limit, since Bluetooth can drop a link without telling.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::error::Error;
use core::fmt::{self, Display, Formatter};
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;
use core::time::Duration;

use bsg_001_domain::protocol::Opcode;

use bsg_001_domain::DeviceAddress;

use crate::ports::{DeviceConnector, DeviceTransport, PortError, Timer};

/// How long one exchange with the device may take before the connection is taken as lost.
const TIME_LIMIT: Duration = Duration::from_secs(10);

/// How long connecting may take: Bluetooth may first scan for the device for up to 15 seconds.
const CONNECT_TIME_LIMIT: Duration = Duration::from_secs(30);

/// A connection on which every exchange fails when it does not end within 10 seconds.
pub struct TimeLimited<'timer, T, W> {
    transport: T,
    timer: &'timer W,
}

impl<'timer, T: DeviceTransport, W: Timer> TimeLimited<'timer, T, W> {
    pub fn new(transport: T, timer: &'timer W) -> Self {
        Self { transport, timer }
    }
}

/// Connect to the device at `address`, failing when that does not end within 30 seconds, and give a connection on which every exchange is time-limited.
pub async fn connect_in_time<'timer, C: DeviceConnector, W: Timer>(
    connector: &C,
    address: &DeviceAddress,
    timer: &'timer W,
) -> Result<TimeLimited<'timer, C::Transport, W>, PortError> {
    let transport = within(timer, CONNECT_TIME_LIMIT, connector.connect(address)).await?;
    Ok(TimeLimited::new(transport, timer))
}

/// The device did not answer within the time limit.
#[derive(Debug)]
struct NoAnswer;

impl Display for NoAnswer {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("The device did not answer in time.")
    }
}

impl Error for NoAnswer {}

/// Run `exchange`, failing when it does not end within `limit`.
async fn within<T>(timer: &impl Timer, limit: Duration, exchange: impl Future<Output = Result<T, PortError>>) -> Result<T, PortError> {
    let mut exchange = pin!(exchange);
    let mut timeout = pin!(timer.wait(limit));
    poll_fn(|context| {
        if let Poll::Ready(result) = exchange.as_mut().poll(context) {
            Poll::Ready(result)
        } else if timeout.as_mut().poll(context).is_ready() {
            Poll::Ready(Err(Box::new(NoAnswer) as PortError))
        } else {
            Poll::Pending
        }
    })
    .await
}

impl<T: DeviceTransport, W: Timer> DeviceTransport for TimeLimited<'_, T, W> {
    async fn write(&mut self, message: &[u8]) -> Result<(), PortError> {
        within(self.timer, TIME_LIMIT, self.transport.write(message)).await
    }

    async fn receive(&mut self, query: Opcode) -> Result<Vec<u8>, PortError> {
        within(self.timer, TIME_LIMIT, self.transport.receive(query)).await
    }

    async fn receive_records_packet(&mut self, more_expected: bool) -> Result<Option<Vec<u8>>, PortError> {
        within(self.timer, TIME_LIMIT, self.transport.receive_records_packet(more_expected)).await
    }

    async fn disconnect(&mut self) -> Result<(), PortError> {
        within(self.timer, TIME_LIMIT, self.transport.disconnect()).await
    }
}

#[cfg(test)]
mod tests;
