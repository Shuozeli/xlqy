//! Original TopTen categories, per-category cache and name-box selection.
mod event;
mod model;
mod projection;
mod reducer;
#[cfg(test)]
mod reducer_tests;
#[cfg(test)]
mod tests;
mod update;

pub use event::RankingEvent;
pub use model::{RankingCategory, RankingRow, RankingState};
pub use projection::RankingView;
pub(crate) use reducer::{opened, reduce_event};
