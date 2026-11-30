//! Bin-side UI glue. The pure interaction/state/view logic lives in the
//! platform-agnostic `xlqy-core` crate (so desktop, mobile, and `cargo test`
//! all share the exact same code). Here we only add the things that need bevy /
//!   • [`UiRes`] — a Bevy `Resource` newtype wrapping the pure `UiModel`
//!
//! Everything else (`UiModel`, `reduce`, `UiEvent`, `WindowId`, `build_view`,
//! `ViewState`, `render_text`, `parse_event`, …) is re-exported from core so
//! callers keep writing `ui::UiModel`, `ui::reduce`, etc.
pub use xlqy_core::*;

use bevy::prelude::Resource;

/// Bevy `Resource` wrapper around the pure [`UiModel`]. Systems take
/// `ResMut<UiRes>` and operate on `.0`.
#[derive(Resource, Default)]
pub struct UiRes(pub UiModel);
