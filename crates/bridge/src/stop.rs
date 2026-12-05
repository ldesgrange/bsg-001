//! Racing what the bridge does against a request to stop it.

use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::Poll;

/// Do `work` unless the bridge is asked to stop first, and give none then, dropping the work where it stood.
pub(crate) async fn unless_stopped<T>(mut stop: Pin<&mut impl Future<Output = ()>>, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    poll_fn(|context| {
        if stop.as_mut().poll(context).is_ready() {
            Poll::Ready(None)
        } else if let Poll::Ready(value) = work.as_mut().poll(context) {
            Poll::Ready(Some(value))
        } else {
            Poll::Pending
        }
    })
    .await
}
