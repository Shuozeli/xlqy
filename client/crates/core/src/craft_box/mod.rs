//! The 生活技能 box worked by single taps, for clients without drag and drop.
//!
//! Desktop drags each item into the box and back. A touch client taps: an
//! item goes to the first free box slot, 开始 brings the missing materials of
//! the chosen recipe, and everything goes back where it came from when the
//! window is left. The rules of 开始 itself stay in [`crate::craft_start`].

mod model;
mod stage;
#[cfg(test)]
mod tests;
mod update;

pub use model::{CraftBoxUiEvent, WornOrigin};
pub use stage::{blocked_reason, craft_running, max_pieces, needs_item};
pub(crate) use update::dispatch_craft_box;
