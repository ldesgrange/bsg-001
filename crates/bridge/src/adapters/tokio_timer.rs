//! Time passing on the computer, through Tokio.

use std::future::Future;
use std::time::Duration;

use bsg_001_application::Timer;

pub struct TokioTimer;

impl Timer for TokioTimer {
    fn wait(&self, duration: Duration) -> impl Future<Output = ()> {
        tokio::time::sleep(duration)
    }
}
