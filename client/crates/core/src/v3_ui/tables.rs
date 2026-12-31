//! The server's numbers for the workshop windows, made from `data/` when the
//! crate is built (`build_support/v3_tables.rs`).

use super::recipes::{AlchemyRecipeUi, FilterRecipeUi, Healing};

include!(concat!(env!("OUT_DIR"), "/v3_tables.rs"));
