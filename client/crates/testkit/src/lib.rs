//! Typed plans for XLQY semantic and temporal tests.
//!
//! Phase 1 deliberately stops at plan construction and validation. It does not
//! connect to a browser, server, renderer, or production runtime.

pub mod command;
pub mod diff;
pub mod field;
pub mod matcher;
pub mod plan;
pub mod report;
pub mod selector;
pub mod source_geometry;
pub mod temporal;
pub mod time;
pub mod trace;
pub mod ui_placement;
pub mod ui_trace;

pub use command::*;
pub use diff::*;
pub use field::*;
pub use matcher::*;
pub use plan::*;
pub use report::*;
pub use selector::*;
pub use source_geometry::*;
pub use temporal::*;
pub use time::*;
pub use trace::*;
pub use ui_placement::*;
pub use ui_trace::*;
pub use xlqy_core::WindowId;
