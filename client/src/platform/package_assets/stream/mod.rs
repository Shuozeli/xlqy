//! Target-independent policy of the on-demand asset stream: what to keep in
//! memory (`lru`), how many requests may run and that one file is fetched
//! once at a time (`flight`), when to retry (`retry`) and on which origin
//! (`origins`), what the persistent
//! store keeps (`ledger`), what the render report shows (`stats`) and what
//! the in-game loading bar shows (`progress`), and whose decode or compose
//! work goes next on the main thread (`turns`) and whether it still fits in
//! the rendered frame (`deadline`).
//!
//! The browser adapter (`platform/web/package_source`) wires these to
//! `fetch` and IndexedDB; everything here is plain data so it is tested
//! without a browser.

pub mod deadline;
pub mod flight;
pub mod ledger;
pub mod lru;
pub mod origins;
pub mod packed;
pub mod progress;
pub mod retry;
pub mod silence;
pub mod stats;
pub mod turns;
pub mod waiters;

#[cfg(test)]
mod origins_tests;
#[cfg(test)]
mod progress_tests;
#[cfg(test)]
mod tests;
