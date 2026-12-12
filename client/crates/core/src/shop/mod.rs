//! Original `Shop.cpp` projection.
//!
//! The server owns catalogue, authorization, inventory, and currency. This
//! module joins that typed state with the local source cursor/service mode so
//! egui remains a pure renderer and input adapter.

mod presentation;
mod projection;
mod purchase;

pub use presentation::catalogue_windows;
pub use projection::*;
pub use purchase::{
    buy_quantity_limit, entry_buy_quantity_limit, quantity_digits, shop_buy_quantity_limit,
    ITEM_STACK_LIMIT, QUANTITY_MAX_DIGITS,
};
pub(crate) use purchase::{
    cancel_prompt, drop_prompt_of_closed_window, request_buy, submit_quantity,
};
