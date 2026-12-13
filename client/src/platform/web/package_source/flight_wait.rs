//! One read of a file, shard or pack at a time: the first load that needs it
//! leads the flight, the others wait for it to land.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use super::stream::state;

struct FlightWait<'a>(&'a str);

impl Future for FlightWait<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = state();
        if !state.flights.is_running(self.0) {
            return Poll::Ready(());
        }
        state.flight_waiters.push(self.0, cx.waker().clone());
        Poll::Pending
    }
}

/// Suspend without timers until the running flight for `key` lands.
pub(super) async fn wait_flight(key: &str) {
    FlightWait(key).await;
}

/// The load that leads the flight of a key. Dropping it lands the flight
/// (after the result was stored), also when the load was cancelled half way:
/// a follower then leads, instead of waiting for ever.
pub(super) struct LeadFlight<'a>(pub(super) &'a str);

impl Drop for LeadFlight<'_> {
    fn drop(&mut self) {
        let mut state = state();
        state.flights.land(self.0);
        state.flight_waiters.wake_key(self.0);
    }
}
