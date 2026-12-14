//! The page's clock for the asset work budget: what time it is, when the
//! rendered frame started, and how much of a load's polling was budgeted.

use std::cell::Cell;

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(inline_js = r#"
// When the browser started this frame: earlier than any callback of it when
// the page was busy at that moment.
export function xlqy_frame_start() {
  const now = performance.now();
  const at = document.timeline ? document.timeline.currentTime : null;
  return typeof at === "number" && at <= now && now - at < 100 ? at : now;
}
"#)]
extern "C" {
    fn xlqy_frame_start() -> f64;
}

thread_local! {
    static PERFORMANCE: Option<web_sys::Performance> = web_sys::window().and_then(|window| window.performance());
    /// The refresh the rendered frame belongs to.
    static FRAME_START: Cell<f64> = const { Cell::new(0.0) };
    /// When its own work began; `None` once `own_work_ms` reported it.
    static OWN_START: Cell<Option<f64>> = const { Cell::new(None) };
    /// Time charged to the budget so far, ever (`UnbudgetedTime`).
    static CHARGED: Cell<f64> = const { Cell::new(0.0) };
}

pub(crate) fn now_ms() -> f64 {
    PERFORMANCE.with(|performance| performance.as_ref().map_or(0.0, web_sys::Performance::now))
}

/// A rendered frame starts.
pub(super) fn begin_frame() {
    FRAME_START.set(xlqy_frame_start());
    OWN_START.set(Some(now_ms()));
}

/// The first load polled after a rendered frame's own work: how long that
/// work took.
pub(super) fn own_work_ms() -> Option<f64> {
    OWN_START.take().map(|started| now_ms() - started)
}

/// Milliseconds since the rendered frame started.
pub(super) fn elapsed_ms() -> f64 {
    now_ms() - FRAME_START.get()
}

/// `ms` were charged to the budget.
pub(super) fn charged(ms: f64) {
    CHARGED.set(CHARGED.get() + ms);
}

/// Measures the part of a stretch of work that no budgeted unit covered.
pub(super) struct UnbudgetedTime {
    started: f64,
    charged: f64,
}

impl UnbudgetedTime {
    pub(super) fn start() -> Self {
        Self { started: now_ms(), charged: CHARGED.get() }
    }

    pub(super) fn ms(&self) -> f64 {
        (now_ms() - self.started) - (CHARGED.get() - self.charged)
    }
}
