//! One decode per actor sheet at a time: the first load that needs a sheet
//! decodes it, the others suspend until it has landed.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use super::budget;
use crate::package_assets::stream::waiters::KeyedWaiters;

#[derive(Default)]
pub(super) struct DecodingState {
    /// Sheet path -> URL of the load that decodes it.
    active: HashMap<String, Arc<str>>,
    waiters: KeyedWaiters,
}

/// The load that decodes `relative`. Dropping it (done, or cancelled half
/// way) wakes the loads waiting for that sheet.
pub(super) struct LeadDecode<'a> {
    decoding: &'a Mutex<DecodingState>,
    relative: &'a str,
}

impl Drop for LeadDecode<'_> {
    fn drop(&mut self) {
        let mut decoding = self.decoding.lock().unwrap();
        decoding.active.remove(self.relative);
        decoding.waiters.wake_key(self.relative);
    }
}

struct DecodeWait<'a> {
    decoding: &'a Mutex<DecodingState>,
    relative: &'a str,
}

impl Future for DecodeWait<'_> {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut decoding = self.decoding.lock().unwrap();
        let Some(leader) = decoding.active.get(self.relative).cloned() else {
            return Poll::Ready(());
        };
        budget::wait_behind(&leader);
        decoding.waiters.push(self.relative, cx.waker().clone());
        Poll::Pending
    }
}

/// `Some`: the current load decodes `relative` now. `None`: another load's
/// decode of it has just ended.
pub(super) async fn lead_or_wait<'a>(
    decoding: &'a Mutex<DecodingState>,
    relative: &'a str,
) -> Option<LeadDecode<'a>> {
    {
        let mut state = decoding.lock().unwrap();
        if !state.active.contains_key(relative) {
            let leader = budget::current_url().unwrap_or_else(|| relative.into());
            state.active.insert(relative.to_owned(), leader);
            return Some(LeadDecode { decoding, relative });
        }
    }
    DecodeWait { decoding, relative }.await;
    None
}
