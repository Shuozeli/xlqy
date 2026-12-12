//! Event-driven async waiter queues replacing `setTimeout` spin-polling on WASM.
//!
//! When dozens or hundreds of asset loads hit a concurrency gate, wait for an
//! in-flight fetch/decode, or yield to the next animation frame, registering
//! their `Waker` here wakes them once the event actually fires instead of
//! flooding the browser event loop with 2–4 ms polling timers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::task::Waker;

/// A waker's identity, the pair `Waker::will_wake` compares.
fn identity(waker: &Waker) -> (usize, usize) {
    (waker.data() as usize, std::ptr::from_ref(waker.vtable()) as usize)
}

/// FIFO queue of tasks waiting for a shared event (next frame, gate slot, startup).
///
/// A task is queued once however often it registers. The check is a set
/// lookup: thousands of actor frames waiting for the frame budget used to
/// cost a linear scan each (quadratic per frame, tens of milliseconds).
#[derive(Default)]
pub struct WaiterList {
    waiters: VecDeque<Waker>,
    queued: HashSet<(usize, usize)>,
}

impl WaiterList {
    pub fn push(&mut self, waker: Waker) {
        self.push_back(waker);
    }

    /// Queue `waker` at the back; `false` when its task was already queued.
    pub fn push_back(&mut self, waker: Waker) -> bool {
        let queued = self.queued.insert(identity(&waker));
        if queued {
            self.waiters.push_back(waker);
        }
        queued
    }

    /// Queue `waker` ahead of the others (a task that was woken but lost
    /// its turn keeps its place).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn push_front(&mut self, waker: Waker) -> bool {
        let queued = self.queued.insert(identity(&waker));
        if queued {
            self.waiters.push_front(waker);
        }
        queued
    }

    /// Wake the oldest waiting task, if any.
    pub fn wake_one(&mut self) -> bool {
        let Some(waker) = self.waiters.pop_front() else {
            return false;
        };
        self.queued.remove(&identity(&waker));
        waker.wake();
        true
    }

    /// Wake every waiting task and clear the queue.
    pub fn wake_all(&mut self) -> usize {
        let drained = std::mem::take(&mut self.waiters);
        self.queued.clear();
        let count = drained.len();
        for waker in drained {
            waker.wake();
        }
        count
    }

    /// Take `waker`'s task out of the queue if it is still there.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn remove(&mut self, waker: &Waker) {
        let key = identity(waker);
        if self.queued.remove(&key) {
            self.waiters.retain(|queued| identity(queued) != key);
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.waiters.len()
    }
}

/// Per-key waiter map for coalesced fetches and sheet decodes.
#[derive(Default)]
pub struct KeyedWaiters {
    by_key: HashMap<String, Vec<Waker>>,
}

impl KeyedWaiters {
    pub fn push(&mut self, key: &str, waker: Waker) {
        let list = self.by_key.entry(key.to_owned()).or_default();
        if !list.iter().any(|existing| existing.will_wake(&waker)) {
            list.push(waker);
        }
    }

    /// Wake every follower waiting on `key`.
    pub fn wake_key(&mut self, key: &str) -> usize {
        let Some(waiters) = self.by_key.remove(key) else {
            return 0;
        };
        let count = waiters.len();
        for waker in waiters {
            waker.wake();
        }
        count
    }

    #[cfg(test)]
    pub fn pending_keys(&self) -> usize {
        self.by_key.len()
    }
}

/// Frames rendered before the startup bar may be removed.
pub const FIRST_FRAME_UPDATES: u32 = 2;
/// Maximum frames to wait for `content-index.bin` before dismissing the
/// fullscreen startup overlay anyway (~1.5 s at 60 fps), so a slow or missing
/// asset origin never traps the user on a black loading screen.
pub const MAX_STARTUP_WAIT_FRAMES: u32 = 90;

/// Whether the browser startup overlay should dismiss on frame `updates`.
pub fn should_dismiss_startup_overlay(updates: u32, stream_ready: bool) -> bool {
    updates >= FIRST_FRAME_UPDATES && (stream_ready || updates >= MAX_STARTUP_WAIT_FRAMES)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Wake, Waker};

    use super::*;

    struct Counter(AtomicUsize);
    impl Wake for Counter {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn counter_waker() -> (Arc<Counter>, Waker) {
        let counter = Arc::new(Counter(AtomicUsize::new(0)));
        let waker = Waker::from(Arc::clone(&counter));
        (counter, waker)
    }

    #[test]
    fn waiter_list_deduplicates_and_wakes_in_order() {
        let mut list = WaiterList::default();
        let (first, first_waker) = counter_waker();
        let (second, second_waker) = counter_waker();

        list.push(first_waker.clone());
        list.push(first_waker);
        list.push(second_waker);
        assert_eq!(list.len(), 2);

        assert!(list.wake_one());
        assert_eq!(first.0.load(Ordering::SeqCst), 1);
        assert_eq!(second.0.load(Ordering::SeqCst), 0);

        assert_eq!(list.wake_all(), 1);
        assert_eq!(second.0.load(Ordering::SeqCst), 1);
        assert_eq!(list.len(), 0);
    }

    #[test]
    fn a_woken_task_can_queue_again_and_a_front_push_goes_first() {
        // Arrange
        let mut list = WaiterList::default();
        let (first, first_waker) = counter_waker();
        let (second, second_waker) = counter_waker();
        list.push(first_waker.clone());
        list.push(second_waker);
        list.wake_one();

        // Act
        list.push_front(first_waker.clone());
        list.push_front(first_waker.clone());
        list.wake_one();
        list.push(first_waker.clone());
        list.remove(&first_waker);

        // Assert
        assert_eq!(first.0.load(Ordering::SeqCst), 2);
        assert_eq!(second.0.load(Ordering::SeqCst), 0);
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn keyed_waiters_only_wake_followers_for_the_landed_key() {
        let mut waiters = KeyedWaiters::default();
        let (a1, w_a1) = counter_waker();
        let (a2, w_a2) = counter_waker();
        let (b1, w_b1) = counter_waker();

        waiters.push("packs/a.xpk", w_a1);
        waiters.push("packs/a.xpk", w_a2);
        waiters.push("packs/b.xpk", w_b1);
        assert_eq!(waiters.pending_keys(), 2);

        assert_eq!(waiters.wake_key("packs/a.xpk"), 2);
        assert_eq!(a1.0.load(Ordering::SeqCst), 1);
        assert_eq!(a2.0.load(Ordering::SeqCst), 1);
        assert_eq!(b1.0.load(Ordering::SeqCst), 0);
        assert_eq!(waiters.pending_keys(), 1);
    }

    #[test]
    fn startup_overlay_dismisses_after_first_frames_or_timeout_even_when_stream_stalls() {
        assert!(!should_dismiss_startup_overlay(0, true));
        assert!(!should_dismiss_startup_overlay(1, true));
        assert!(should_dismiss_startup_overlay(FIRST_FRAME_UPDATES, true));

        // Unready stream waits briefly for index -> start -> done ordering,
        // then forcibly dismisses at MAX_STARTUP_WAIT_FRAMES so the UI never freezes.
        assert!(!should_dismiss_startup_overlay(FIRST_FRAME_UPDATES, false));
        assert!(!should_dismiss_startup_overlay(
            MAX_STARTUP_WAIT_FRAMES - 1,
            false
        ));
        assert!(should_dismiss_startup_overlay(
            MAX_STARTUP_WAIT_FRAMES,
            false
        ));
    }

    #[test]
    fn suspended_future_wakes_only_when_event_fires_without_polling() {
        struct ReadyFlagFuture {
            ready: Arc<AtomicBool>,
            waiters: Arc<Mutex<WaiterList>>,
        }
        impl Future for ReadyFlagFuture {
            type Output = ();
            fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
                if self.ready.load(Ordering::SeqCst) {
                    return Poll::Ready(());
                }
                self.waiters.lock().unwrap().push(cx.waker().clone());
                Poll::Pending
            }
        }

        let ready = Arc::new(AtomicBool::new(false));
        let waiters = Arc::new(Mutex::new(WaiterList::default()));
        let mut fut = ReadyFlagFuture {
            ready: Arc::clone(&ready),
            waiters: Arc::clone(&waiters),
        };
        let (wake_count, waker) = counter_waker();
        let mut cx = Context::from_waker(&waker);

        assert_eq!(Pin::new(&mut fut).poll(&mut cx), Poll::Pending);
        assert_eq!(wake_count.0.load(Ordering::SeqCst), 0);

        ready.store(true, Ordering::SeqCst);
        waiters.lock().unwrap().wake_all();
        assert_eq!(wake_count.0.load(Ordering::SeqCst), 1);
        assert_eq!(Pin::new(&mut fut).poll(&mut cx), Poll::Ready(()));
    }
}
