//! Main-thread glue for `package_assets::build_budget` in the browser.
//!
//! Asset-reader futures run on the page's only thread. Before each unit of
//! decode/unpack work a future awaits `reserve`; when this frame's budget is
//! spent it registers its `Waker` and suspends until the next Bevy frame starts
//! (`begin_frame`), eliminating `setTimeout` polling storms.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use crate::package_assets::build_budget::{
    FrameBudget, WASM_FRAME_BUDGET_MS, WASM_INITIAL_MAP_BUDGET_MS,
};
use crate::package_assets::stream::waiters::WaiterList;

thread_local! {
    static BUDGET: RefCell<FrameBudget> = const { RefCell::new(FrameBudget::new(WASM_FRAME_BUDGET_MS)) };
    static NEXT_FRAME_WAITERS: RefCell<WaiterList> = RefCell::new(WaiterList::default());
}

pub(crate) fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}

/// Bevy `First` system: a new rendered frame restores the budget and wakes
/// tasks suspended waiting for the next frame.
pub fn begin_frame() {
    let limit = if crate::game_render::map::is_viewport_map_ready() {
        WASM_FRAME_BUDGET_MS
    } else {
        WASM_INITIAL_MAP_BUDGET_MS
    };
    BUDGET.with(|budget| {
        let mut budget = budget.borrow_mut();
        budget.set_limit_ms(limit);
        budget.begin_frame();
    });
    NEXT_FRAME_WAITERS.with(|waiters| {
        waiters.borrow_mut().wake_all();
    });
}

fn state() -> (bool, u64) {
    BUDGET.with(|budget| {
        let budget = budget.borrow();
        (budget.has_room(), budget.generation())
    })
}

/// Timer sleep used strictly for network retry backoffs (hundreds of ms),
/// never for frame or lock polling.
pub(super) async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

struct NextFrame {
    observed_generation: u64,
}

impl Future for NextFrame {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if state().1 != self.observed_generation {
            return Poll::Ready(());
        }
        NEXT_FRAME_WAITERS.with(|waiters| {
            waiters.borrow_mut().push(cx.waker().clone());
        });
        Poll::Pending
    }
}

/// Suspend until the next rendered Bevy frame begins (zero polling timers).
pub(super) async fn yield_frame() {
    let (_, generation) = state();
    NextFrame {
        observed_generation: generation,
    }
    .await;
}

/// Wait until the current frame has budget left for one unit of work.
pub(super) async fn reserve() {
    loop {
        let (room, generation) = state();
        if room {
            return;
        }
        NextFrame {
            observed_generation: generation,
        }
        .await;
    }
}

/// Run one unit of work and charge its time to the current frame.
pub(super) async fn run<T>(work: impl FnOnce() -> T) -> T {
    reserve().await;
    let started = now_ms();
    let result = work();
    let elapsed = now_ms() - started;
    BUDGET.with(|budget| budget.borrow_mut().charge(elapsed));
    result
}
